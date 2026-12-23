# Changelog

[简体中文](CHANGELOG.md) · **English**

Major milestones for **GNSS-B210** are recorded by development and verification wave. For raw quantitative measurements, see [`docs/testing/EVIDENCE_LOG.md`](docs/testing/EVIDENCE_LOG.md); for the live signal matrix, see [`docs/tracking/PROGRESS_TABLE.md`](docs/tracking/PROGRESS_TABLE.md).

## 2026-12-23 · Open-Source Release & Bilingual Documentation

- **Separate Bilingual Documentation (`*.md` & `*.en.md`)**: Rewrote `README.md` + `README.en.md`, added `docs/USAGE.md` + `docs/USAGE.en.md` and `docs/INDEX.md` + `docs/INDEX.en.md`, and provided full English counterparts with bidirectional language switchers for `ARCHITECTURE`, `SIGNAL_ENGINE_GUIDE`, `SDR_ABSTRACTION`, `HARDWARE_AND_SAFETY`, `OPS_STORAGE_API`, and `VALIDATION_SOP`.
- **Open-Source Repository Scaffolding**: Added MIT `LICENSE`, `CONTRIBUTING.{md,en.md}`, `SECURITY.{md,en.md}`, `CHANGELOG.{md,en.md}`, `.github/ISSUE_TEMPLATE/`, `.github/PULL_REQUEST_TEMPLATE.md`, and `.github/workflows/ci.yml`.
- **Wave 20 Evidence Sync**: Recorded `M15-3A/B/C` and `W20-4 --spoof-ramp` shielded-box results into `EVIDENCE_LOG.md`, `BACKLOG.md`, `status.json`, and regenerated `PROGRESS_TABLE.{html,md}`.

## 2026-12-18 · Waves 18–20 (Modular Slimming, Wave 19 Features & RF Bench)

- **Wave 20 (`M15-3A/B/C` + `W20-4`, PARTIAL)**: All 4 authorized shielded-box RF runs completed with `uf=0 / stalls=0 / NO_TX`. UB482 produced complete quantitative PASS datasets (Atmo A/B psr `0.236 → 0.154 m`; canyon roll-off `-2.66 dB`; two-stage jammer `+12/+22 dB` held 192/192 fixes; `C² --spoof-ramp 75:45:120:0:0` tracked smoothly to `+121.98 m` east at `4.999 m/s`, `#BESTVELA 0.010 m/s`). Mi 10 (`GNSScope 1.3.1`) confirmed `0.066 s` single-file `adb pull`, but reported 0 fixes / 0 `measurement` epochs across all 4 runs (open blocker).
- **Wave 19 (Feature Expansion)**:
  - Rust engine added `--multipath-sv` (per-SV/elevation multipath), `--horizon-profile` (360° wrapping skyline mask), and `--spoof-ramp` (quintic `C²` smooth pull-in; GNSS-SDR `+100.95 m` continuous lock);
  - Python/Backend added `track_io.py`, `scenario_dsl.py`, `POST /api/v1/tracks/import` (GPX/KML/NMEA), and `GET /api/v1/tracks/dual-rx.kml`;
  - Web Console added offline track import, one-click impairment presets, Dual-RX comparison table, and KML export;
  - Companion `gnsscope 1.3.1` extracted `GnssSessionLogger`, `GnssMeasurementFormatter`, and `GnssIntentController`.
- **Wave 18 (Slimming & `M16-3` Re-Evaluation)**: Removed `echarts` in favor of native interactive SVG `SpeedChart` (`-38%` bundle size); split `plan.rs`/`lib.rs` (bit-identical SHA-256, `293.4 Msps` benchmark), `quick.py` (5 modules, ruff clean), `api.ts`, and `Jobs.tsx`; fixed `obs_quality.py` RINEX 3.05 fixed columns, satellite clock/ISB removal, and derived `L2P` suppression (`M16-3A` psr `0.310 m`, `M16-3B` `0.284 m`); lit up `/bench/dual-rx` with live `dual_rx_latest.json`; upgraded `phone_sidecar.py` to single-file `adb pull` (`<1 s`).

## 2026-12-04 · Waves 14–17 (2.5× Engine Speedup, Impairments & Workbench UI)

- **Wave 17 (`M17-1 / M17-2`)**: Exposed `M15-2` impairments through backend APIs (with 422 validation) and added `GET /api/v1/bench/dual-rx`; shipped collapsible `ImpairmentsPanel`, 3-curve `TruthSpark`, and Storage Dual-RX cards; added unattended regression runner `python/bench_suite.py`.
- **Wave 16 (`M16-1 / M16-2 / M16-3`)**: Companion `GNSScope 1.3.0` added `CLEAR_AIDING` and gated `GnssMeasurementsEvent`/AGC capture (`M16-3A` wideband Mi 10 cold-start 3D fix in `36.3 s`, `131` measurement epochs, `agc=-15.77 dB`); added `python/obs_quality.py` and `receiver_probe.py --bestvel`.
- **Wave 15 (`M15-1 / M15-2`)**: Added `atmo.rs` (Klobuchar + Saastamoinen; GNSS-SDR final-10% 3D converged to `1.57 m` / `0.63 m`) and `impairments.rs` (elevation roll-off, sector masking, 2-ray multipath, timed CW/band jammers; bit-identical when off).
- **Wave 14 (`M14-1 / M14-2 / M14-3`)**: Accelerated `gnss-synth` by **2.3–2.7×** via `ZIGNOR` RNG, `f32` NCO/LUT, parallel geometry, and `pwrite` (`25 Msps / MCR 50 MHz` `333.6 s uf=0` milestone); separated `startup_timeouts` from steady-state `send_timeouts` in `gnss-tx`, made `--realtime` opt-in after empirical RT regression analysis, added `usb3_5000m` hard preflight check, and redesigned Web UI with dark/light themes, hardware safety bar, `SkyplotCard`, and route code-splitting (`index.js` `2.62 MB → ~118 kB`).

## 2026-12-03 · Waves 12–13 (Online Gain, Wideband Dynamic & Full-Stack Gate)

- **Wave 13 (`M13-1 ~ M13-4`)**: Aligned wideband defaults to `20.46 Msps / 89.75 dB`; added `python/tests/test_repo_consistency.py` locking SSOT/presets/INDEX links; ran `E1-C π` offline A/B and locked `GNAV` strings 6–15 placeholder regression tests.
- **Wave 12 (`M12-1 ~ M12-4`)**: Added hitless online TX gain (`SdrSink::set_tx_gain()`, `--control-file`, `POST /api/v1/quick/gain`; 4-band `85→50 dB` sweep at `uf=0`); achieved wideband `20.46 Msps` dynamic and `Galileo E1` `900 s` high-speed `uf=0` PASS; shipped `/bench/preflight`, `/bench/truth`, and `./scripts/check_all.sh`.

## 2026-11-26 – 2026-12-02 · Waves 1–11 (16-Signal Engine, Zero-Underflow Streaming & UB482 4/4)

- **Waves 9–11 (`M9 / M10 / M11`)**: Fixed `send_frame_size` bytes bug (`8192 B`) + `FollowDir` 3 s ring buffer + tmpfs `fallocate` reuse + CPU pinning to reach `uf=0` at `5` and `20.46 Msps`; completed Tokyo `Multi L1 (GPS+GAL+QZSS)` static/dynamic PASS and Beijing `Galileo E1` dynamic (**UB482 4/4 primary constellations static + dynamic**); added console presets, link modes, 409 session lock, `bench_preflight.py`, and `box_link_cal.py`.
- **Waves 1–8 (`M1 ~ M8`)**: Built clean-room 16-signal engine with self-checks, Storage v2, SSOT `status.json` progress renderer, GPS LNAV almanac `δi` fix, Mi 10 3×10 TTFF batch (`29/30 = 96.7%`), conditional `HackrfSink`, co-channel `Multi L1`, `--outage` tunnel reacquisition, and `dual_rx_report.py`.
