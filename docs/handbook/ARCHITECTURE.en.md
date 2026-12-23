# System Architecture (`ARCHITECTURE.en.md`)

[简体中文](ARCHITECTURE.md) · **English**

> Updated: 2026-12-23 (covers Waves 14–20: 2.5× engine speedup, atmosphere & physical impairments, Wave 18 modular slimming, Wave 19 selective multipath / 360° horizon / C² spoof-ramp / GPX-KML import, and `GNSScope 1.3.1`). See [`../../README.en.md`](../../README.en.md) and [`../INDEX.en.md`](../INDEX.en.md).

## 1. System Scope & End-to-End Pipeline

GNSS-B210 is a clean-room multi-constellation GNSS scenario simulator and hardware verification testbench:

```mermaid
flowchart LR
    MAP["Map / GPX / KML / NMEA<br/>or Route Planner"] --> TRAJ["10 Hz ECEF<br/>Motion Trajectory"]
    TRAJ --> SYNTH["Rust Signal Engine<br/>(gnss-core + gnss-synth)"]
    SYNTH -->|"sc16 IQ chunks (/dev/shm)<br/>truth.csv · SigMF"| TX["C++17 SdrSink<br/>(gnss-tx / UHD)"]
    TX -->|"Attenuated / Shielded RF"| RX["Receivers<br/>(GNSS-SDR / UB482 / Mi 10)"]
```

Core design invariants:

- **Clean-room implementation**: Derived strictly from official GNSS ICDs and public protocol specs without copying third-party GPL/proprietary source code.
- **Database-free Storage v2**: All configs, ephemeris libraries, run directories, and TX audit logs are stored as files (`JSON` / `NDJSON` / `CSV` / `SigMF`).
- **Coordinate & time conventions**: Internally everything uses **WGS84 / ECEF** and continuous **GPS time (`GpsTime`)**. GCJ-02/BD-09 conversion happens only at the map UI boundary; BDT/GST/GLOT conversion happens only at each constellation's navigation-message encoding boundary.
- **Default single-system + co-channel / wideband mux**: Co-channel `1575.42 MHz` supports `Multi L1 (GPS+GAL)` and `Multi L1 (GPS+GAL+QZSS)`. Wideband `1568.259 MHz` supports `Multi Wideband (BDS+GPS+GAL)` (`20.46 Msps`, `gain=89.75 dB`, `uf=0`). Combinations exceeding the single-B210 56 MHz shared TX LO window (such as L1+L5) remain prohibited.

---

## 2. Five-Layer Architecture

| Layer | Tech Stack | Directory | Responsibilities |
|---|---|---|---|
| **L5 Web Console** | React 18 + TS + Vite + Ant Design 5 + Leaflet | `web/src/` | One-click console, dark/light themes, hardware safety bar, Skyplot + RF Band Bar, GPX/KML/NMEA import, impairment presets, Dual-RX 3-curve overlay & KML export, Storage & Settings |
| **L4 Control Plane** | Python 3.12 + FastAPI + uvicorn + Pydantic | `backend/app/` | REST/WS API, Storage v2 resolver, route/ephemeris CRUD, chunked streaming scheduler, TX safety gates, 409 session lock, online gain control, cleanup |
| **L3 Signal Engine** | Rust Workspace (2021) | `crates/gnss-core`, `gnss-synth`, `gnss-cli` | RINEX 2/3 parsing, per-system `--retime`, 16-signal nav & spreading codes, ZIGNOR fast RNG, multi-threaded `sc16` synthesis, impairments, truth/SigMF/manifest |
| **L2 SDR Transmitter** | C++17 + UHD 4.6.0 (`SdrSink`) | `cpp/gnss-tx/src/` | `--driver uhd` (`UhdB210Sink`) timed TX, MCR/serial checks, EOB draining, `--follow-dir` 3 s prefetch ring buffer & chunk reuse, `GainControl` thread, optional `HackrfSink` |
| **L1 Validation Suite** | Bash + Python + GNSS-SDR + ADB + Serial | `scripts/`, `python/` | `validate_iq.sh`, `receiver_probe.py`, `obs_quality.py`, `phone_sidecar.py`, `bench_preflight.py`, `box_link_cal.py`, `bench_suite.py`, `track_io.py`, `scenario_dsl.py`, `render_progress.py` |

---

## 3. Core Module Inventory

### 3.1 Rust Signal Engine (`crates/`)

- **`crates/gnss-core`** (pure math & protocol core, zero UHD/OS dependencies):
  - Time, frames & propagation: `time.rs`, `coords.rs`, `orbit.rs`, `rinex.rs`, `atmo.rs` (optional Klobuchar iono + Saastamoinen tropo)
  - GPS: `ca.rs`, `lnav.rs`, `gps_l2c_codes.rs`, `gps_l5_codes.rs`, `cnav.rs`, `l1c_codes.rs`, `l1c_tables.rs`, `cnav2.rs`, `cnav2_tables.rs`
  - Galileo: `galileo.rs`, `galileo_codes.rs`, `fnav.rs`
  - BeiDou: `beidou.rs`, `beidou_codes.rs`, `b1c_codes.rs`, `b2a_codes.rs`, `b2b_codes.rs`, `bcnav1*.rs`, `bcnav2*.rs`, `bcnav3*.rs`
  - GLONASS & QZSS: `glonass.rs`, `glonass_codes.rs`, `gnav.rs` (QZSS reuses `ca.rs`/LNAV with QZS codes and SF4/5 pages)
- **`crates/gnss-synth`**:
  - Channel planning split cleanly into `plan/{mod,common,gps,galileo,beidou,glonass,qzss,tests}.rs`
  - `config.rs`, `manifest.rs`, `tests.rs`
  - `rng.rs` (Doornik ZIGNOR deterministic Ziggurat normal sampler)
  - `synth.rs` (1 ms `f32` NCO + 12× subcarrier LUTs, persistent thread pool, Unix `pwrite`, `OutageWindow` suppression, `AtmoConfig`)
  - `impairments.rs` (`hemisphere` elevation roll-off, wrapping sector masks, 360° `--horizon-profile`, 2-ray & `--multipath-sv`, timed CW/band jammers, quintic `C² --spoof-ramp`)
- **`crates/gnss-cli`**: `gnss-sim` binary exposing static/trajectory modes, all 16 signals, `Multi L1`, `--wideband-b1i-l1`, atmosphere, impairments, outages, `--spoof-ramp`, `--retime`/`--retime-to`, `--reuse-out`, and `--warmup`.

### 3.2 C++ Transmitter (`cpp/gnss-tx/src/`)

- `options.{hpp,cpp}`: CLI parsing & active vs planned driver validation.
- `sdr_sink.{hpp,cpp}`: Pure virtual `SdrSink`, `SdrDriverCapabilities`, and `create_sdr_sink()` factory.
- `tx_engine.{hpp,cpp}`: `UhdB210Sink` (post-open `mboard_serial` re-check, guaranteed `end_of_burst`, 50 ms async event draining, opt-in `--realtime`, `startup_timeouts` vs `send_timeouts` separation) and `GainControl` polling thread.
- `iq_file.{hpp,cpp}`: `FollowDir` dedicated prefetch thread, 3 s bounded ring buffer, next-chunk pre-open, and single recycler thread moving consumed chunks into `free/`.
- `hackrf_sink.{hpp,cpp}` & `hackrf_convert.hpp`: Optional HackRF One backend compiled with `-DGNSS_TX_ENABLE_HACKRF=ON` when `libhackrf` is installed.
- `safety.{hpp,cpp}`: `GNSS_ALLOW_TX=1` and serial-number whitelist enforcement.

### 3.3 Control Plane (`backend/app/`) & Web Console (`web/src/`)

- **Backend**:
  - `services/quick.py` + `quick_{models,telemetry,cmd,streaming,runner}.py`: chunked `/dev/shm` streaming, `outage_windows` clipping, atmosphere & impairment forwarding with Pydantic 422 checks, 409 session mutex, `POST /quick/gain`, `source_stalls`/`gain_online` telemetry.
  - `services/health.py`: sysfs-first USB 3.0 `usb3_5000m` detection with `lsusb -t` fallback.
  - `api/bench.py`: `/bench/preflight`, `/bench/truth/{kind}/{id}`, `/bench/skyplot`, and `/bench/dual-rx`.
  - `api/tracks.py`: `POST /tracks/import` (GPX/KML/NMEA) and `GET /tracks/dual-rx.kml`.
  - `services/{jobs,sdr,safety,cleanup}.py` and `paths.py` (Storage v2).
- **Frontend**:
  - `pages/Console.tsx` + `components/console/*` + `hooks/*`, 4 workspace groups & 8 lazy-loaded routes.
  - Native interactive SVG `SpeedChart.tsx` (`lib/speedChart.ts`, replacing `echarts` for a `−38%` bundle reduction).
  - Modular API client `lib/api/*` (8 submodules) and `components/jobs/*`.
  - `SkyplotCard`, `RfBandBar`, `ImpairmentsPanel` (with one-click presets), `TrackImportButton` (`lib/trackImport.ts`), shared 3-curve `TruthSpark.tsx`, Dual-RX comparison card & KML export in `Storage.tsx`, dark/light themes, and `Ctrl+Shift+X` global E-stop.

### 3.4 Python Validation & Companion Tooling (`python/`)

- `receiver_probe.py`, `obs_quality.py` (Unicore `#OBSVMA` CRC/clock/ISB residuals & `#BESTVELA`), `phone_sidecar.py` (`<1 s` targeted single-file `adb pull`), `phone_validate.py`, `ttff_bench.py`, `ub482_handover.py`, `dual_rx_report.py`, `bench_preflight.py`, `box_link_cal.py`, `loopback_cal.py`, `bench_suite.py`, `track_io.py`, `scenario_dsl.py`, and `render_progress.py`.
- Companion Android app: [GNSScope 1.3.1](https://github.com/addxemmm/gnsscope) (modularized with `GnssSessionLogger`, `GnssMeasurementFormatter`, and `GnssIntentController`).
