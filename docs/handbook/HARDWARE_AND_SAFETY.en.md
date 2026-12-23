# Hardware Profiles, Lab Setup & RF Safety (`HARDWARE_AND_SAFETY.en.md`)

[简体中文](HARDWARE_AND_SAFETY.md) · **English**

> Updated: 2026-12-23 (covers Waves 12–20 bench findings, USB3 `5000M` enforcement, online gain sweep calibration, and `GNSScope 1.3.1`).

---

## 1. Mandatory Safety Redlines

### 1.1 BlackSDR USRP B210 mini Clone FPGA Protection

BlackSDR B210 mini clone hardware requires a custom FPGA image; overwriting it with the upstream UHD image breaks operation or risks hardware damage:

- Expected path: `/usr/share/uhd/images/usrp_b210_fpga.bin`
- **Only valid MD5 (for the reference bench board)**: `f8a3511c7a2a5d13ed07a494b49c874e`
- **Never run** `uhd_images_downloader`, `apt upgrade uhd-host`, `apt install --reinstall uhd-host`, or mount `/usr/share/uhd/images` read-write in Docker.
- Consider locking packages: `sudo apt-mark hold uhd-host libuhd4.6.0`.

### 1.2 RF Emission & Hardware Compliance

1. **Default `--dry-run`**: Real RF transmission requires explicit `--tx` (CLI) or `confirm=true` (API), plus `GNSS_ALLOW_TX=1`.
2. **Zero open-air radiation**: Always route `B210 TX → ≥40 dB fixed attenuator → shielded box / conducted receiver (+ DC Block) / 50 Ω load`. `tx_mode=antenna` is rejected by the control plane.
3. **Serial whitelist & device string**: Use `type=b200,serial=<your-serial>` (passing `type=b210` fails to discover the board).
4. **No unattenuated TX→RX loopback**: B210 TX output reaches ~`+20 dBm`; always insert ≥30–40 dB attenuation before connecting to RX.
5. **Stop when done**: Always call `POST /api/v1/quick/stop` and confirm `pgrep -a gnss-tx` is empty (`NO_TX`). Live sessions enforce a `LIVE_TX_CAP_S = 1800 s` (30 min) safety cap.

---

## 2. Reference Bench SDR: USRP B210 mini

| Parameter | Empirical Value / Rule |
|---|---|
| Device args | `type=b200,serial=<your-serial>` (rev 4, FW 8.0, FPGA 16.0) |
| USB link | **USB 3.0 `5000M`** on direct motherboard xHCI (enforced by `bench_preflight.py` `usb3_5000m`) |
| Clock / GPSDO | Internal TCXO (`ref_locked=false`); attach external 10 MHz + 1 PPS for metrology |
| Gain / Inst. BW | TX `0–89.75 dB` (`0.25 dB` step); `56 MHz` max BW; **shared TX LO** |
| MCR rule | `2.5 / 5 / 10 Msps → 40 MHz`; `2.046 / 4.092 / 20.46 Msps → 40.92 MHz`; `25 Msps → 50 MHz` |

### Empirical Streaming & Performance Rules (Waves 10–14)

- **UHD `send_frame_size` is in bytes**: Use `8192` bytes (not `2040`), plus `num_send_frames=4096` for high-rate live streams.
- **CPU pinning is required**: Pin `gnss-tx`/UHD to cores `0–3` and `gnss-sim` to `4–23` (`GNSS_TX_CPUS` / `GNSS_SYNTH_CPUS`).
- **tmpfs page pre-allocation**: Use `posix_fallocate` + `gnss-sim --reuse-out` in `/dev/shm` (`≥13 GB` free) to avoid periodic allocation stalls.
- **RT priority lesson (`M14-3` R2)**: Elevating only the synchronous TX loop to `SCHED_FIFO(99)` on shared cores starves UHD's libusb threads (`uf 2 → 24`). Leave `--realtime` off by default.
- **Verified streaming baselines**: `5 Msps` `uf=0`, `20.46 Msps` wideband `uf=0` (`gain=89.75 dB`, `used=23`), and `25 Msps / MCR 50 MHz` `333.6 s uf=0` (`M14-3C`).

---

## 3. Reference Handset: Xiaomi Mi 10 (`Android 13` · `GNSScope`)

| Field | Notes |
|---|---|
| Companion app | [GNSScope 1.3.1](https://github.com/addxemmm/gnsscope) (`CLEAR_AIDING`, gated `GnssMeasurement`/AGC, modularized logger) |
| Primary role | Historical 600 s / 900 s / TTFF acceptance (`29/30 = 96.7%`) + lightweight RF sidecar (`python/phone_sidecar.py`, `<1 s` single-file `adb pull`) |
| Supported standalone (4/16) | **GPS L1 C/A**, **Galileo E1**, **BeiDou B1I**, **GLONASS G1** |
| Unsupported / limited | G2, B2I, L2C, E5b, B3I, L1C, B1C, B2b unsupported; QZSS standalone `eph=0`; L5/E5a/B2a need dual-LO primary-band aiding |
| Operating rules | Enable airplane mode (`airplane_mode_on=1`) + location (`location_mode=3`); clear aiding or `adb reboot` when switching constellations |
| Known Wave 20 note | On `GNSScope 1.3.1` in Wave 20, `phone_sidecar.py` pulled single files in `0.066 s` and saw phase-aligned jammer C/N0 drops (`−2.6 / −8.1 dB`), but reported 0 fixes / 0 measurement epochs (under investigation vs `1.3.0`'s `M16-3A` 131 epochs / `agc=-15.77 dB`). |

---

## 4. Reference High-Precision Board: Unicore UB482

| Field | Empirical Fact |
|---|---|
| Firmware / license | `UB482 R3.00Build20655` (2019/Aug/27), `B123G12R12E15bS1Z12` |
| Supported bands | BDS `B1I/B2I/B3I`, GPS `L1/L2`, GLO `G1/G2`, GAL `E1/E5b`, SBAS `S1`, QZSS `L1/L2` |
| Unsupported bands | GPS `L5/L1C`, GAL `E5a`, BDS `B1C/B2a/B2b` (`B2I ≠ B2b`) |
| RF input | Connect single-antenna / conducted input to **`ANT1`** (not `ANT2`). `#ANTENNAA` showing `OFF` is normal with a passive attenuator chain. |
| Prohibited commands | **Never** send `freset`, unreviewed `saveconfig`, or **`CONFIG SIGNALGROUP`** (Nebulas-IV command that auto-saves and cannot be rolled back). Use only non-destructive `reset` + `55–70 s` warmup. |
| Primary constellations (4/4) | GPS L1 (`5.2 m`), BeiDou B1I (`4.2 m`), GLONASS G1 (`3.54 m`), Galileo E1 (`3.3 m`, requires `5.0 Msps / gal_max_sat=12 / route_hold_s=120 s` for ≥5 pre-2019 PRNs). |
| Link gain sweep (`M12-1`) | Single-session `85 → 50 dB` sweep at `uf=0`: lock threshold **`60 dB`** (drops at `55 dB`), linear C/N0 slope `0.55–1.00 dB/dB`; nominal bench gain **`85 dB`** (wideband / B1I 900 s: **`89.75 dB`**). |
| QZSS reading rule | UB482 reports QZSS PRN `34/35/36` inside `#OBSVMA` and `#GPSEPHEMA`, **not** inside `$GPGSV`. |
| Height datum rule | `$G*GGA` reports MSL orthometric height `H`; apply `h = H + N` (GGA field 12 `geoid_sep`, e.g., Tokyo `36.83 m`) before scoring against WGS84 `truth.csv`. |
| Serial recovery | If `COM5` goes completely silent and ignores `reset`, power-cycle UB482 and check for stray clients holding TCP `5001`. |
