# Validation & Testing Standard Operating Procedure (`VALIDATION_SOP.en.md`)

[简体中文](VALIDATION_SOP.md) · **English**

> Updated: 2026-12-23. Covers the three validation chains: **GNSS-SDR** (offline file-level), **Xiaomi Mi 10** (`phone_validate.py` / `phone_sidecar.py`), and **Unicore UB482** (`receiver_probe.py` / `obs_quality.py`), plus automated calibration and regression suites.

---

## 1. GNSS-SDR File-Level Verification (`scripts/validate_iq.sh`)

Reads IQ files only—never opens a USRP or transmits RF. Templates live under [`../../presets/gnss-sdr/`](../../presets/gnss-sdr/).

```bash
# Galileo E1 static check (auto-loads truth.csv from same directory)
./scripts/validate_iq.sh /tmp/val/gal_e1/rf.iq GAL_E1 5000000 \
  --lat 39.9042 --lon 116.4074 --alt 50

# High-rate signals (L5 / B3I): specify PRNs to speed up acquisition
./scripts/validate_iq.sh /tmp/val/b3i/rf.iq BDS_B3I 20460000 \
  --prns 14,19,21,22,31,34,35,42 --truth /tmp/val/b3i/truth.csv
```

- **PASS gate**: exit 0, ≥1 PVT fix, final and latest-TOW 3D error within `--tolerance-m` (default `100 m`).
- **Sub-10 m A/B caveat**: GNSS-SDR INFO logs truncate longitude to 3 decimals (causing a fixed ~`−34 m` east quantization artifact at 39.9°N). Use 6-decimal PVT output or `PVT.dump` when comparing atmosphere/impairment shifts below 10 m.
- **Self-check-only signals** (`GPS_L1C`, `BDS_B1C`, `BDS_B2A`, `BDS_B2B`, `QZSS_L1CA`): return `SELF-CHECK ONLY` because GNSS-SDR 0.0.19 lacks receiver chains; validate via `cargo test -p gnss-core`.

### Dynamic Batch (`scripts/validate_dynamic_batch.sh`)

```bash
./scripts/validate_dynamic_batch.sh \
  --signals BDS_B1I,GPS_L5,GAL_E5A,BDS_B3I,GPS_L2C \
  --work /tmp/val_dyn --out out/gnss_sdr_dyn
```

Synthesizes 120 s static + smooth acceleration / 90° turn / deceleration trajectories; requires tracked displacement ≥`1000 m` and final 3D error ≤`100 m`.

---

## 2. Xiaomi Mi 10 Verification (`phone_validate.py` / `phone_sidecar.py` / `ttff_bench.py`)

### Preparation

1. Shielded box or `≥40 dB` conducted attenuation (no open-air emission).
2. Enable airplane mode + location (`location_mode=3`).
3. Clear aiding data (`--clear-aiding` on GNSScope 1.3.x) or run `adb reboot` before switching constellations.

### Common Commands

```bash
# Full-session capture + truth comparison
python3 python/phone_validate.py --serial <adb-serial> --seconds 600 --screen-off \
  --tag demo_b1i --truth /path/to/truth.csv \
  --truth-tolerance-m 50 --truth-speed-tolerance-mps 2 --json-out logs/demo_b1i.json

# Lightweight sidecar RF probe (<1 s targeted single-file adb pull)
python3 python/phone_sidecar.py --tag m16_3_wb --clear-aiding --raw-meas \
  --seconds 180 --full-fix-timeout 180 --json-out out/sidecar.json

# Cold-start TTFF / hAcc statistics
python3 python/ttff_bench.py --log /path/to/pulled/logs --tag gps_l1_01 \
  --stable-s 30 --max-ttff-s 120 --json-out out/ttff.json --csv-out out/ttff.csv
```

---

## 3. Unicore UB482 Verification (`receiver_probe.py` & `obs_quality.py`)

- Connect via serial (`COM5 @ 115200`) or TCP port `5001`.
- Connect conducted RF via DC Block to **`ANT1`**.
- **Never** send `freset`, unreviewed `saveconfig`, or `CONFIG SIGNALGROUP`.

```bash
# Static / dynamic truth scoring (with #BESTVELA)
python3 python/receiver_probe.py ub482 --serial COM5 --baud 115200 --seconds 120 \
  --bestvel --truth /path/to/truth.csv --min-displacement-m 800 --min-matched 200 \
  --expect-outage 210:230 --save out/ub482.nmea --json-out out/ub482.json

# Offline replay (zero RF)
python3 python/receiver_probe.py ub482 --replay out/ub482.nmea --truth out/truth.csv \
  --json-out out/ub482_replay.json

# Raw #OBSVMA & #BESTVELA residual evaluation
python3 python/obs_quality.py --replay out/ub482.nmea --truth out/truth.csv \
  --rinex /path/to/nav.rnx --json-out out/obs_quality.json
```

**Dynamic gates**: `matched ≥ 200`, `displacement_m ≥ 800/1000 m`, `P95 horizontal ≤ 15 m`, `P95 3D ≤ 30 m`, `speed RMSE ≤ 1.5 m/s`, `outage reacq_s ≤ 15 s` (`≤ 60 s` for Galileo-only due to 30 s I/NAV page period).

**Height datum**: `receiver_probe.py` automatically converts GGA MSL altitude `H` to WGS84 ellipsoidal height via `h = H + N` (GGA field 12).

**Residual gates (`obs_quality.py`)**: With truth-geometry or time-aligned RINEX 3.05 (satellite clock + TGD + per-constellation ISB removed; derived `GPS L2P` suppressed), target `psr_rms_m < 1.0 m` and `doppler_rms_mps < 0.1 m/s`. *(Known Wave 20 caveat: `_wrap_tk` currently wraps only one GPS week when RINEX epochs are >1 week older than retimed sim dates; prefer `--truth` geometry in that case.)*

---

## 4. Preflight, Online Gain Calibration & Automated Suite

```bash
# Pre-TX bench check (FPGA MD5, UHD, usb3_5000m, NO_TX, /dev/shm, COM5, TCP:5001, ADB)
python3 python/bench_preflight.py --json-out out/preflight.json

# Single-session online gain sweep (dry-run by default)
python3 python/box_link_cal.py --bands gps_l1,bds_b1i,gal_e1,glo_g1 \
  --gains 85,80,75,70,65,60,55,50

# Dual-RX comparison report
python3 python/dual_rx_report.py --phone out/phone.json --ub482 out/ub482.json \
  --out-json out/dual_rx.json --out-md out/dual_rx.md

# Unattended regression suite (strict --dry-run by default)
python3 python/bench_suite.py --dry-run --profile full --out-dir out/bench_suite_dry
```

Real RF execution of `box_link_cal.py` or `bench_suite.py` requires `--execute --confirm-shielded-bench`, enforces `bench_preflight` before every case, guarantees `POST /api/v1/quick/stop` in `finally`, and halts after 2 consecutive failures.

---

## 5. Full-Stack Gate

```bash
./scripts/check_all.sh
```

Runs Rust `fmt`/`clippy`/`test`, CTest, backend `pytest`, python `pytest` (including `test_repo_consistency.py`), `render_progress.py --check`, and Web `vitest` + `vite build`.
