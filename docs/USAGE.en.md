# Installation, CLI & Console Usage Guide

[简体中文](USAGE.md) · **English**

This guide covers building **GNSS-B210**, synthesizing offline IQ files, authoring tracks and scenarios, injecting physical impairments, safely transmitting on an SDR, using the Web Console, and running automated receiver validation.

> [!WARNING]
> Before connecting any SDR for RF transmission, read [`../SECURITY.en.md`](../SECURITY.en.md) and [`handbook/HARDWARE_AND_SAFETY.en.md`](handbook/HARDWARE_AND_SAFETY.en.md). All TX tools default to `--dry-run` and are strictly limited to shielded enclosures or conducted setups with ≥40 dB fixed attenuation + DC Block.

---

## 1. Prerequisites & Build

### 1.1 Dependencies

- **Rust**: stable toolchain (2021 edition) with `rustfmt` and `clippy`
- **C++17 & SDR**: `g++` / `clang++`, `cmake >= 3.20`, `libuhd-dev` (optional `libhackrf-dev`)
- **Python**: `>= 3.12` (control plane uses `backend/.venv`)
- **Node.js**: `>= 20` and `npm`
- **Optional validation tools**: `gnss-sdr` (offline IQ PVT), `adb` (Android GNSScope probe), `pyserial` (UB482 serial)

### 1.2 Build Each Component

```bash
# 1. Rust signal engine
cargo build --release

# 2. C++17 SDR transmitter (UHD default; pass -DGNSS_TX_ENABLE_HACKRF=ON for optional HackRF)
cmake -S cpp/gnss-tx -B cpp/build
cmake --build cpp/build -j$(nproc)
ctest --test-dir cpp/build --output-on-failure

# 3. Python FastAPI control plane
python3 -m venv backend/.venv
backend/.venv/bin/pip install -e "backend[dev]"

# 4. React web console
npm --prefix web ci
npm --prefix web run build
```

---

## 2. Offline IQ Synthesis With `gnss-sim` (Zero RF)

`gnss-sim` reads RINEX 2/3 broadcast ephemerides and outputs little-endian interleaved `sc16` IQ (`rf.iq`), reference trajectory (`truth.csv`), SigMF metadata (`rf.sigmf-meta`), and a run summary (`manifest.json`).

### 2.1 Single-Constellation & Multi-Constellation Recipes

```bash
# GPS L1 C/A static (1575.42 MHz, 2.5 Msps)
./target/release/gnss-sim \
  --rinex /path/to/brdc.rnx \
  --start 2026-12-01T09:00:00Z --duration 120 \
  --fs 2500000 --freq 1575420000 \
  --lat 39.9042 --lon 116.4074 --alt 50 \
  --retime --out /tmp/out_gps

# Galileo E1 (5.0 Msps recommended to retain full BOC(1,1) ±2.046 MHz lobes)
./target/release/gnss-sim \
  --rinex /path/to/brdc.rnx \
  --start 2026-12-01T09:00:00Z --duration 120 \
  --fs 5000000 --freq 1575420000 \
  --galileo --gal-max-sat 12 \
  --lat 39.9042 --lon 116.4074 --alt 50 \
  --retime --out /tmp/out_gal

# Co-channel Multi L1 (GPS L1 + Galileo E1 + QZSS L1, Tokyo)
./target/release/gnss-sim \
  --rinex /path/to/brdc.rnx \
  --start 2026-12-01T09:00:00Z --duration 120 \
  --fs 5000000 --freq 1575420000 \
  --galileo --qzss --with-gps \
  --lat 35.6762 --lon 139.6503 --alt 40 \
  --retime --out /tmp/out_multi_l1

# Single-B210 Wideband Triple-Constellation (BDS B1I + GPS L1 + GAL E1 @ 1568.259 MHz)
./target/release/gnss-sim \
  --rinex /path/to/brdc.rnx \
  --start 2026-12-01T09:00:00Z --duration 60 \
  --fs 20460000 --freq 1568259000 \
  --beidou --galileo --with-gps --wideband-b1i-l1 \
  --bds-max-sat 8 --gal-max-sat 6 --max-sat 8 \
  --retime --out /tmp/out_wb
```

> Note: `--retime` aligns each constellation independently to its native broadcast LSB grid (GPS/QZSS 16 s, Galileo 60 s, BeiDou D1 8 s @ BDT, GLONASS 900 s).

### 2.2 Atmosphere, Physical Impairments & `C²` Smooth Pull-In

All propagation and impairment switches default to `off`, guaranteeing bit-identical `rf.iq` SHA-256 against the baseline:

```bash
./target/release/gnss-sim \
  --rinex /path/to/brdc.rnx \
  --start 2026-12-01T09:00:00Z --duration 180 \
  --fs 5000000 --freq 1575420000 \
  --galileo --with-gps \
  --lat 39.9042 --lon 116.4074 --alt 50 \
  --iono klobuchar --tropo saastamoinen \
  --elev-cn0-model hemisphere \
  --mask-sector 330:30:40 \
  --horizon-profile 0:30,90:15,180:40,270:20 \
  --multipath 0.35:6:0.2 --multipath-sv elev<35 \
  --jammer band:0:18:60:85 \
  --outage 110:125 \
  --spoof-ramp 130:30:100:0:0 \
  --retime --out /tmp/out_impair
```

Key flags:

| Flag | Format / Example | Purpose |
|---|---|---|
| `--iono` / `--tropo` | `off\|klobuchar` / `off\|saastamoinen` | Dispersive iono (code delay / carrier advance) & tropo delay |
| `--elev-cn0-model` | `off\|hemisphere` | Smooth elevation roll-off (0 dB zenith, ~−8 dB at 5°) |
| `--mask-sector` | `AZ1:AZ2:MIN_ELEV` (repeatable) | Azimuth sector masking (supports wrap-around e.g. `330:30:40`) |
| `--horizon-profile` | `AZ:EL,...` or `@file` | 360° piecewise-linear skyline elevation mask |
| `--multipath` | `DELAY_CHIPS:ATTEN_DB:DOPP_HZ` | 2-ray specular echo |
| `--multipath-sv` | `G02,G07` or `elev<35` | Selective multipath gated by SV list or elevation |
| `--jammer` | `cw\|band:OFFSET_HZ:JSR_DB:START_S:END_S` | Timed CW tone or band-limited Gaussian jammer (repeatable) |
| `--outage` | `START_S:END_S` (repeatable) | Signal outage window with continuous noise floor for reacquisition |
| `--spoof-ramp` | `HOLD_S:RAMP_S:DE_M:DN_M:DU_M` | Quintic `C²` smooth ENU position pull-in |

---

## 3. Dynamic Trajectories & Scenario DSL

### 3.1 Built-In Smooth Dynamic Trajectory

```bash
python3 python/dynamic_trajectory.py \
  --lat 39.9042 --lon 116.4074 --alt 50 \
  --duration 420 --static-s 60 --speed 25 --climb-m 200 \
  --out /tmp/climb.csv
```

Pass `--traj /tmp/climb.csv` to `gnss-sim` to generate a 10 Hz 3D dynamic scenario.

### 3.2 Importing GPX / KML / NMEA Tracks & Exporting Dual-RX KML

`python/track_io.py` has zero third-party dependencies and auto-detects GPX 1.1, KML 2.2, and NMEA (`$G*GGA` / `$G*RMC`):

- Upload tracks directly in the Web Console or via `POST /api/v1/tracks/import` (≤2 MB) for map preview;
- Fetch `GET /api/v1/tracks/dual-rx.kml` to download a styled Google Earth `.kml` containing Truth (green), UB482 (blue), and Mi 10 (amber) paths.

### 3.3 Scenario DSL (`python/scenario_dsl.py`)

`scenario_dsl.py` validates and compiles structured multi-stage JSON/YAML scenario timelines instead of manually assembling long CLI invocations.

---

## 4. Safe SDR Transmission With `gnss-tx` (Authorized Shielded Bench Only)

### 4.1 Default `--dry-run` Preview

```bash
./cpp/build/gnss-tx \
  --file /tmp/out_gps/rf.iq \
  --driver uhd \
  --args "type=b200,serial=<your-serial>" \
  --rate 2500000 --freq 1575420000 --gain 45 --mcr 40000000
```

### 4.2 Authorized Shielded-Box TX & Continuous Streaming

> Verify first: **B210 FPGA checksum OK**, **shielded box or ≥40 dB attenuator + DC Block**, and **`GNSS_ALLOW_TX=1`**.

```bash
# Single-file timed TX with live gain control file
GNSS_ALLOW_TX=1 ./cpp/build/gnss-tx \
  --file /tmp/out_gal/rf.iq \
  --driver uhd \
  --args "type=b200,serial=<your-serial>" \
  --rate 5000000 --freq 1575420000 --gain 85 \
  --bandwidth 5000000 --mcr 40000000 \
  --start-delay 2 --control-file /tmp/control.txt --tx

# Continuous chunked streaming from /dev/shm with CPU isolation
GNSS_ALLOW_TX=1 taskset -c 0-3 ./cpp/build/gnss-tx \
  --follow-dir /dev/shm/gnss_live_demo \
  --send-frame-size 8192 --num-send-frames 4096 \
  --rate 20460000 --freq 1568259000 --gain 89.75 --mcr 40920000 --tx
```

- **Hitless online gain**: Atomically write `gain=70.0` to `--control-file` (or call `POST /api/v1/quick/gain`). The `GainControl` thread polls every 100 ms and applies updates between `send()` calls.
- **Thread priority**: `gnss-tx` runs at normal priority by default so a single `SCHED_FIFO(99)` loop cannot starve UHD's libusb threads; pass `--realtime` only when testing dedicated kernel-isolated cores.

---

## 5. Web Console Quick Guide

Start the control plane:

```bash
cd backend
GNSS_ROOT=/path/to/gnss_storage .venv/bin/uvicorn app.main:app --host 0.0.0.0 --port 8080
```

Open `http://<host>:8080` to use:

1. **Top Hardware Safety Bar**: Live FPGA status, USB 3.0 `5000M` indicator, `/dev/shm` headroom, **Bench Preflight dialog**, and global E-stop hotkey **`Ctrl+Shift+X`**.
2. **One-Click Console**:
   - 10 built-in scenario presets (Nairobi/Beijing/Tokyo/Moscow, 900 s highway, tunnel outage, 200 m climb, wideband triple-constellation);
   - Strictly linked constellation tiles & signal selector with persisted link modes (near-field `45 dB` ↔ shielded box `85 / 89.75 dB`);
   - **Skyplot & RF Band Bar** and collapsible impairments panel (one-click canyon, two-stage jammer, and 2-ray multipath presets);
   - GPX/KML/NMEA track import button;
   - Live online gain slider during TX, 1.5 s polling log drawer, and animated route cursor.
3. **Jobs & Storage Review**: Inspect both batch jobs and `runs/live_*` streaming sessions, compare **Truth / UB482 / Mi 10** curves in the Dual-RX card, and export `.kml`.

---

## 6. Receiver Validation, Residuals & Automated Regression

```bash
# 1. Pre-TX bench preflight check (zero RF)
python3 python/bench_preflight.py

# 2. Offline GNSS-SDR single check & dynamic batch
./scripts/validate_iq.sh /tmp/out_gps/rf.iq GPS_L1CA 2500000 --lat 39.9042 --lon 116.4074 --alt 50
./scripts/validate_dynamic_batch.sh --signals BDS_B1I,GPS_L5,GAL_E5A,BDS_B3I,GPS_L2C

# 3. UB482 serial/TCP static & dynamic truth scoring (with #BESTVELA)
python3 python/receiver_probe.py ub482 --serial COM5 --baud 115200 --seconds 120 \
  --bestvel --truth /path/to/truth.csv --json-out out/ub482.json

# 4. UB482 #OBSVMA / #BESTVELA residual evaluation
python3 python/obs_quality.py --replay out/ub482.nmea --truth /path/to/truth.csv --json-out out/obs.json

# 5. Xiaomi Mi 10 lightweight sidecar probe (GNSScope 1.3.x <1 s single-file pull)
python3 python/phone_sidecar.py --tag demo_run --clear-aiding --raw-meas --seconds 180

# 6. Single-session online gain sweep calibration (dry-run by default)
python3 python/box_link_cal.py --bands gps_l1,bds_b1i,gal_e1,glo_g1

# 7. Unattended shielded-box regression suite (dry-run by default)
python3 python/bench_suite.py --dry-run --profile full --out-dir out/bench_suite_dry
```

For full pass/fail gates and procedures, see [`testing/VALIDATION_SOP.en.md`](testing/VALIDATION_SOP.en.md).

---

## 7. Troubleshooting FAQ

- **`LookupError: No devices found` on USRP B210**: Pass `type=b200,serial=<your-serial>` (not `type=b210`) and verify the board enumerates at USB 3.0 `5000M` on a direct xHCI port.
- **Underflows during high-rate streaming**: Check that `/dev/shm` has `≥13 GB` free (otherwise backend falls back to `tmp/`), keep `send_frame_size=8192` bytes, pin CPUs with `taskset`, and leave `--realtime` off unless cores are kernel-isolated.
- **UB482 reports 0 observations after switching constellations**: Run a non-destructive `reset` followed by `55–70 s` warmup; if `COM5` is completely silent, power-cycle UB482 and check for stray clients holding TCP `5001`.
- **3D error inflated by ~37 m across regions**: UB482 `$G*GGA` outputs MSL orthometric height while `truth.csv` uses WGS84 ellipsoidal height. Ensure you use current `receiver_probe.py`, which applies `h = H + N` using GGA field 12 (`geoid_sep`).
