# GNSS-B210

**A clean-room open-source platform for multi-constellation GNSS RF signal simulation, physical-layer impairment injection, and automated receiver verification.**

[简体中文](README.md) · **English**

[![CI](https://github.com/addxemmm/gnss-b210/actions/workflows/ci.yml/badge.svg)](https://github.com/addxemmm/gnss-b210/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-2021-orange.svg?logo=rust)](Cargo.toml)
[![C++17](https://img.shields.io/badge/C%2B%2B-17%20%2F%20UHD-00599C.svg?logo=cplusplus)](cpp/gnss-tx/CMakeLists.txt)
[![FastAPI](https://img.shields.io/badge/FastAPI-Python%203.12-009688.svg?logo=fastapi)](backend/pyproject.toml)
[![React](https://img.shields.io/badge/React-18%20%2B%20TS-61DAFB.svg?logo=react&logoColor=black)](web/package.json)
[![Signals](https://img.shields.io/badge/GNSS%20Signals-16-2ea44f.svg)](docs/tracking/PROGRESS_TABLE.md)

GNSS-B210 combines a **high-performance Rust signal synthesis core**, a **C++17/UHD streaming SDR transmitter (`SdrSink`)**, a **FastAPI control plane**, a **React 18 instrument workbench**, and an **automated receiver verification toolchain** into a single end-to-end testbench. It spans route/track authoring, ephemeris retiming, propagation and impairment modeling, and dual-receiver evaluation across GNSS-SDR, Unicore UB482, and Android [GNSScope](https://github.com/addxemmm/gnsscope).

> [!WARNING]
> **Legal & RF Safety Notice**: This software is strictly intended for authorized **shielded-box, anechoic-chamber, or conducted (≥40 dB fixed attenuation + DC Block)** laboratory testing and educational research. All tools default to `--dry-run`; real RF transmission requires both `--tx` and `GNSS_ALLOW_TX=1`. Never radiate GNSS signals over the air with an unshielded antenna, and never loop SDR TX into RX without sufficient attenuation. If using a BlackSDR B210 mini clone, follow the FPGA checksum protection rules in [`SECURITY.en.md`](SECURITY.en.md) and [`docs/handbook/HARDWARE_AND_SAFETY.en.md`](docs/handbook/HARDWARE_AND_SAFETY.en.md).

---

## Key Features

- **16 GNSS Signals Across 5 Constellations (Clean-Room)**: GPS (L1 C/A, L1C, L2C, L5), Galileo (E1, E5a, E5b), BeiDou (B1I, B1C, B2a, B2b, B2I, B3I), GLONASS (G1, G2), and QZSS (L1 C/A). All 16 pass code/message/correlation self-checks; 11 pass GNSS-SDR static verification, and the 4 primary constellations complete full static + dynamic loops on both UB482 and Xiaomi Mi 10.
- **Co-Channel & Wideband Multi-Constellation**: A single USRP B210 supports co-channel `Multi L1 (GPS+GAL / GPS+GAL+QZSS @ 1575.42 MHz)` and wideband `Multi Wideband (B1I+L1+E1 @ 1568.259 MHz)` (`20.46 Msps` baseline `uf=0`, and `25 Msps / MCR 50 MHz` 333 s verified `uf=0`).
- **High-Throughput Rust Synthesis Engine**: Uses `ZIGNOR` Ziggurat normal sampling, 1 ms `f32` NCO + 12× subcarrier LUTs, a persistent thread pool, parallel geometry evaluation, and Unix `pwrite` direct writes. Achieves ~`293 Msps` benchmark throughput (`2.6–3.1×` real-time for 27-channel wideband IQ).
- **Physical Propagation & Impairment Modeling**:
  - Optional **Klobuchar ionospheric** (dispersive code delay / carrier advance + LNAV SF4 Page 18 broadcast) and **Saastamoinen tropospheric** models;
  - **Elevation C/N0 roll-off** (`--elev-cn0-model hemisphere`), **azimuth sector masking** (`--mask-sector`), and **360° horizon profiles** (`--horizon-profile`);
  - **2-Ray specular multipath** and **per-SV / elevation-selective multipath** (`--multipath` / `--multipath-sv`);
  - **Timed CW / band-limited jammers** (`--jammer`), **tunnel outage reacquisition windows** (`--outage`), and **`C²` quintic smooth position pull-in** (`--spoof-ramp`).
- **Zero-Underflow Streaming SDR & Online Gain Control**: C++ `SdrSink` abstraction (`UhdB210Sink` + optional `HackrfSink`) with a 3 s asynchronous prefetch ring buffer, pre-allocated tmpfs chunk reuse, EOB async draining, CPU core pinning, **hitless online gain tuning** (`--control-file` / `POST /api/v1/quick/gain`), and opt-in `--realtime` priority.
- **Modern Instrument-Grade Web Console**: React 18 + TypeScript + Vite + Ant Design 5 featuring dark/light themes, a hardware safety strip with `Ctrl+Shift+X` E-stop, **Skyplot & RF Band Bar**, 10 built-in scenario presets, GPX/KML/NMEA track import, one-click impairment presets, **Dual-RX 3-curve SVG overlay (Truth / UB482 / Mi 10) with KML export**, live `/dev/shm`/`UF`/`STALL` telemetry, and a polling log drawer.
- **Automated Verification & Calibration Toolchain**: Includes offline GNSS-SDR runners (`validate_iq.sh`, `validate_dynamic_batch.sh`), UB482 `#OBSVMA`/`#BESTVELA` residual analysis (`obs_quality.py`), lightweight Mi 10 sidecar probing (`phone_sidecar.py`), bench preflight checks (`bench_preflight.py`), single-session link calibration (`box_link_cal.py`), track/DSL tooling (`track_io.py`, `scenario_dsl.py`), and an unattended regression suite (`bench_suite.py`).

---

## System Architecture

```mermaid
flowchart LR
    subgraph L5["L5 · Interaction & Authoring"]
        WEB["Web Console<br/>React 18 + AntD + Leaflet"]
        CLI["CLI / DSL<br/>gnss-sim · scenario_dsl.py"]
    end

    subgraph L4["L4 · Control Plane (Python / FastAPI)"]
        API["REST / WS API<br/>/quick · /jobs · /bench · /tracks"]
        STORE["Storage v2<br/>config · library · runs · logs"]
    end

    subgraph L3["L3 · Signal Engine (Rust)"]
        CORE["gnss-core<br/>Orbits / RINEX / Nav / Atmo"]
        SYNTH["gnss-synth<br/>16 Signals · Impairments · ZIGNOR"]
    end

    subgraph L2["L2 · TX Abstraction (C++17)"]
        TX["gnss-tx (SdrSink)<br/>UhdB210Sink · FollowDir · GainControl"]
    end

    subgraph L1["L1 · Shielded Bench & Receivers"]
        SDR["USRP B210<br/>+ ≥40 dB Atten & DC Block"]
        RX1["GNSS-SDR<br/>(Offline IQ Validation)"]
        RX2["Unicore UB482<br/>(#OBSVMA / #BESTVELA)"]
        RX3["Android GNSScope<br/>(RAW / AGC Sidecar)"]
    end

    WEB --> API
    API <--> STORE
    API --> SYNTH
    CLI --> SYNTH
    CORE --> SYNTH
    SYNTH -->|"sc16 IQ chunks (/dev/shm)<br/>truth.csv · SigMF"| TX
    SYNTH -.->|"Offline IQ"| RX1
    TX -->|"USB3 5000M"| SDR
    SDR -->|"Conducted / Shielded"| RX2
    SDR -->|"Shielded Box"| RX3
```

See [`docs/handbook/ARCHITECTURE.en.md`](docs/handbook/ARCHITECTURE.en.md) for the complete 5-layer architecture, module breakdown, and data-flow invariants.

---

## 16-Signal Validation Matrix Summary

> Full metrics, milestones, and live test counts are auto-generated from [`docs/tracking/status.json`](docs/tracking/status.json) into [`docs/tracking/PROGRESS_TABLE.md`](docs/tracking/PROGRESS_TABLE.md) and [`PROGRESS_TABLE.html`](docs/tracking/PROGRESS_TABLE.html).

| # | Signal | Freq (MHz) | Code / Self-Check | GNSS-SDR (Stat / Dyn) | UB482 (Stat / Dyn) | Mi 10 (Stat / Dyn) |
|---:|---|---:|:---:|:---:|:---:|:---:|
| 1 | **GPS L1 C/A** | 1575.42 | ✅ / ✅ | ✅ / ✅ | ✅ / ✅ | ✅ / ✅ |
| 2 | **GPS L1C** | 1575.42 | ✅ / ✅ | — | — | — |
| 3 | **GPS L2C** | 1227.60 | ✅ / ✅ | ✅ / ✅ | 🟡 Single-LO / — | — |
| 4 | **GPS L5** | 1176.45 | ✅ / ✅ | ✅ / 🟡 | — | 🟡 Single-LO / — |
| 5 | **Galileo E1** | 1575.42 | ✅ / ✅ | ✅ / ✅ | ✅ / ✅ | ✅ / ✅ |
| 6 | **Galileo E5a** | 1176.45 | ✅ / ✅ | ✅ / ✅ | — | 🟡 Single-LO / — |
| 7 | **Galileo E5b** | 1207.14 | ✅ / ✅ | ✅ / ✅ | 🟡 Single-LO | — |
| 8 | **BeiDou B1I** | 1561.098 | ✅ / ✅ | ✅ / ✅ | ✅ / ✅ | ✅ / ✅ |
| 9 | **BeiDou B1C** | 1575.42 | ✅ / ✅ | — | — | — |
| 10 | **BeiDou B2a** | 1176.45 | ✅ / ✅ | — | — | 🟡 Single-LO / — |
| 11 | **BeiDou B2b** | 1207.14 | ✅ / ✅ | — | — | — |
| 12 | **BeiDou B2I** | 1207.14 | ✅ / ✅ | ✅ / ✅ | 🟡 Single-LO / — | — |
| 13 | **BeiDou B3I** | 1268.52 | ✅ / ✅ | ✅ / 🟡 | 🟡 Single-LO / — | — |
| 14 | **GLONASS G1 C/A** | 1602.0 | ✅ / ✅ | ✅ / ✅ | ✅ / ✅ | ✅ / ✅ |
| 15 | **GLONASS G2 C/A** | 1246.0 | ✅ / ✅ | ✅ / ✅ | 🟡 Single-LO | — |
| 16 | **QZSS L1 C/A** | 1575.42 | ✅ / ✅ | — | 🟡 Co-ch Stat/Dyn PASS | ⛔ No standalone fix |

Legend: `✅` Pass · `🟡` Partial or limited by single-B210 shared TX LO · `⛔` Blocked / failed · `—` Unsupported by receiver hardware/license/chain.

---

## Quick Start

### 1. Build All Components

```bash
git clone https://github.com/addxemmm/gnss-b210.git
cd gnss-b210

# Rust signal engine
cargo build --release

# C++ SDR transmitter (requires libuhd-dev and CMake >= 3.20)
cmake -S cpp/gnss-tx -B cpp/build
cmake --build cpp/build -j$(nproc)

# Python control-plane backend (venv recommended)
python3 -m venv backend/.venv
backend/.venv/bin/pip install -e "backend[dev]"

# React web console (requires Node.js >= 20)
npm --prefix web ci
npm --prefix web run build
```

### 2. Generate Offline IQ & Verify With GNSS-SDR (No RF TX)

```bash
# Synthesize 120 s co-channel GPS L1 C/A + Galileo E1 IQ with atmosphere enabled
./target/release/gnss-sim \
  --rinex /path/to/brdc.rnx \
  --start 2026-12-01T09:00:00Z \
  --duration 120 \
  --fs 5000000 \
  --freq 1575420000 \
  --galileo --with-gps \
  --lat 39.9042 --lon 116.4074 --alt 50 \
  --iono klobuchar --tropo saastamoinen \
  --retime \
  --out /tmp/gnss_demo

# File-level PVT verification via GNSS-SDR (read-only IQ, zero RF emission)
./scripts/validate_iq.sh /tmp/gnss_demo/rf.iq GPS_L1CA 5000000 \
  --lat 39.9042 --lon 116.4074 --alt 50
```

### 3. Launch the Web Console

```bash
# Starts FastAPI control plane in dry-run mode (export GNSS_ALLOW_TX=1 only for authorized RF benches)
cd backend
.venv/bin/uvicorn app.main:app --host 0.0.0.0 --port 8080
```

Open `http://<host>:8080` to access scenario presets, Skyplot, track import, impairment controls, and Dual-RX comparison views.

### 4. Run the Full-Stack Verification Gate

```bash
./scripts/check_all.sh
```

Current baseline (Wave 19–20): **Rust 322 passed** · **CTest 4/4** · **Backend 342 passed** · **Python 235 passed** · **Progress SSOT OK** · **Web 117 passed + build OK**.

For complete CLI examples (multipath, horizon profiles, jammers, `C²` pull-in, track import, safe TX, gain calibration, and troubleshooting), see [`docs/USAGE.en.md`](docs/USAGE.en.md).

---

## Documentation (Separate Bilingual Files)

| Topic | English | 简体中文 |
|---|---|---|
| Overview | [`README.en.md`](README.en.md) | [`README.md`](README.md) |
| Usage, CLI & Console Guide | [`docs/USAGE.en.md`](docs/USAGE.en.md) | [`docs/USAGE.md`](docs/USAGE.md) |
| System Architecture | [`docs/handbook/ARCHITECTURE.en.md`](docs/handbook/ARCHITECTURE.en.md) | [`docs/handbook/ARCHITECTURE.md`](docs/handbook/ARCHITECTURE.md) |
| Signal Engine Math & Nav Guide | [`docs/handbook/SIGNAL_ENGINE_GUIDE.en.md`](docs/handbook/SIGNAL_ENGINE_GUIDE.en.md) | [`docs/handbook/SIGNAL_ENGINE_GUIDE.md`](docs/handbook/SIGNAL_ENGINE_GUIDE.md) |
| SDR Abstraction & Capabilities | [`docs/handbook/SDR_ABSTRACTION.en.md`](docs/handbook/SDR_ABSTRACTION.en.md) | [`docs/handbook/SDR_ABSTRACTION.md`](docs/handbook/SDR_ABSTRACTION.md) |
| Hardware Profiles & RF Safety | [`docs/handbook/HARDWARE_AND_SAFETY.en.md`](docs/handbook/HARDWARE_AND_SAFETY.en.md) | [`docs/handbook/HARDWARE_AND_SAFETY.md`](docs/handbook/HARDWARE_AND_SAFETY.md) |
| Build, Deploy, Storage v2 & API | [`docs/handbook/OPS_STORAGE_API.en.md`](docs/handbook/OPS_STORAGE_API.en.md) | [`docs/handbook/OPS_STORAGE_API.md`](docs/handbook/OPS_STORAGE_API.md) |
| Validation & Test SOP | [`docs/testing/VALIDATION_SOP.en.md`](docs/testing/VALIDATION_SOP.en.md) | [`docs/testing/VALIDATION_SOP.md`](docs/testing/VALIDATION_SOP.md) |
| Documentation Index | [`docs/INDEX.en.md`](docs/INDEX.en.md) | [`docs/INDEX.md`](docs/INDEX.md) |
| Contributing Guide | [`CONTRIBUTING.en.md`](CONTRIBUTING.en.md) | [`CONTRIBUTING.md`](CONTRIBUTING.md) |
| Security & RF Compliance | [`SECURITY.en.md`](SECURITY.en.md) | [`SECURITY.md`](SECURITY.md) |
| Changelog | [`CHANGELOG.en.md`](CHANGELOG.en.md) | [`CHANGELOG.md`](CHANGELOG.md) |

Live tracking & evidence records (single-source): [`docs/tracking/PROGRESS_TABLE.md`](docs/tracking/PROGRESS_TABLE.md) · [`PROGRESS_TABLE.html`](docs/tracking/PROGRESS_TABLE.html) · [`BACKLOG.md`](docs/tracking/BACKLOG.md) · [`docs/testing/EVIDENCE_LOG.md`](docs/testing/EVIDENCE_LOG.md).

---

## Repository Structure

```text
gnss-b210/
├── .github/                  # GitHub Actions CI, Issue & PR templates
├── crates/                   # Rust signal core (gnss-core / gnss-synth / gnss-cli)
├── cpp/gnss-tx/              # C++17 / UHD transmitter & SdrSink (optional HackrfSink)
├── backend/                  # FastAPI control plane, Storage v2, safety gates & tests
├── web/                      # React 18 + TS + Vite + Ant Design 5 instrument console
├── python/                   # Receiver probes, obs_quality, sidecar, track_io, bench_suite
├── presets/                  # gnss-sdr/ receiver templates & scenes/ JSON presets
├── deploy/                   # systemd unit template & deployment script
├── scripts/                  # build / doctor / gnssctl / validate_iq / check_all
└── docs/                     # Bilingual guides, handbooks, SOP & evidence archive
```

---

## Related Projects & License

- **Companion Android Probe**: [GNSScope](https://github.com/addxemmm/gnsscope) (read-only Android GNSS HAL / `GnssMeasurement` / AGC / NMEA logger with ADB session control).
- **License**: Released under the [MIT License](LICENSE).
- **Clean-Room Acknowledgements**: Implemented independently from official GNSS ICDs and public protocol specifications. Thanks to the GNSS-SDR, UHD, RTKLIB, and SigMF communities for open standards and validation tooling.
