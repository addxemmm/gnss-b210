# GNSS-B210 Documentation Index (`docs/INDEX.en.md`)

[简体中文](INDEX.md) · **English**

Quickly locate any guide, technical handbook, API reference, testing SOP, or tracking artifact in **GNSS-B210**.

## 1. 30-Second Reading Paths

| Goal | Start With | Next |
|---|---|---|
| **First visit / Build / CLI & Console** | [`../README.en.md`](../README.en.md) · [`USAGE.en.md`](USAGE.en.md) | [`handbook/ARCHITECTURE.en.md`](handbook/ARCHITECTURE.en.md) |
| **Live progress & test results** | [`tracking/PROGRESS_TABLE.html`](tracking/PROGRESS_TABLE.html) | [`testing/EVIDENCE_LOG.md`](testing/EVIDENCE_LOG.md) |
| **Modify Rust signals / nav / modulation** | [`handbook/SIGNAL_ENGINE_GUIDE.en.md`](handbook/SIGNAL_ENGINE_GUIDE.en.md) | [`handbook/ARCHITECTURE.en.md`](handbook/ARCHITECTURE.en.md) |
| **Run Mi 10 / UB482 / GNSS-SDR tests** | [`testing/VALIDATION_SOP.en.md`](testing/VALIDATION_SOP.en.md) | [`handbook/HARDWARE_AND_SAFETY.en.md`](handbook/HARDWARE_AND_SAFETY.en.md) |
| **Work on FastAPI backend / Storage / API** | [`handbook/OPS_STORAGE_API.en.md`](handbook/OPS_STORAGE_API.en.md) | [`handbook/ARCHITECTURE.en.md`](handbook/ARCHITECTURE.en.md) |
| **Add a non-UHD SDR driver** | [`handbook/SDR_ABSTRACTION.en.md`](handbook/SDR_ABSTRACTION.en.md) | [`handbook/HARDWARE_AND_SAFETY.en.md`](handbook/HARDWARE_AND_SAFETY.en.md) |
| **Contribute / Security / Releases** | [`../CONTRIBUTING.en.md`](../CONTRIBUTING.en.md) · [`../SECURITY.en.md`](../SECURITY.en.md) | [`../CHANGELOG.en.md`](../CHANGELOG.en.md) |

## 2. Bilingual Active Documentation (Separate Files)

### 2.0 Entry, Usage & Community
| English | 简体中文 | Scope |
|---|---|---|
| [`../README.en.md`](../README.en.md) | [`../README.md`](../README.md) | Landing page, Mermaid architecture, 16-signal summary, quick start |
| [`USAGE.en.md`](USAGE.en.md) | [`USAGE.md`](USAGE.md) | Build, `gnss-sim`/`gnss-tx` CLI, impairments, tracks, Web Console & probes |
| [`../CONTRIBUTING.en.md`](../CONTRIBUTING.en.md) | [`../CONTRIBUTING.md`](../CONTRIBUTING.md) | Dev setup, `./scripts/check_all.sh` gate, commit & PR rules |
| [`../SECURITY.en.md`](../SECURITY.en.md) | [`../SECURITY.md`](../SECURITY.md) | RF regulatory compliance, hardware protection, vulnerability reporting |
| [`../CHANGELOG.en.md`](../CHANGELOG.en.md) | [`../CHANGELOG.md`](../CHANGELOG.md) | Wave 1–20 release history |

### 2.1 Technical Handbooks (`handbook/`)
| English | 简体中文 | Scope |
|---|---|---|
| [`handbook/ARCHITECTURE.en.md`](handbook/ARCHITECTURE.en.md) | [`handbook/ARCHITECTURE.md`](handbook/ARCHITECTURE.md) | 5-layer architecture, Mermaid diagram & full module inventory |
| [`handbook/SIGNAL_ENGINE_GUIDE.en.md`](handbook/SIGNAL_ENGINE_GUIDE.en.md) | [`handbook/SIGNAL_ENGINE_GUIDE.md`](handbook/SIGNAL_ENGINE_GUIDE.md) | Time scales, pseudorange sign rule, atmo/impairments, nav pitfalls, 6-step checklist |
| [`handbook/SDR_ABSTRACTION.en.md`](handbook/SDR_ABSTRACTION.en.md) | [`handbook/SDR_ABSTRACTION.md`](handbook/SDR_ABSTRACTION.md) | C++ `SdrSink` / `UhdB210Sink` / `HackrfSink`, 6-SDR matrix, shared LO, online gain |
| [`handbook/HARDWARE_AND_SAFETY.en.md`](handbook/HARDWARE_AND_SAFETY.en.md) | [`handbook/HARDWARE_AND_SAFETY.md`](handbook/HARDWARE_AND_SAFETY.md) | BlackSDR FPGA MD5 redline, conducted RF rules, B210 / Mi 10 / UB482 profiles |
| [`handbook/OPS_STORAGE_API.en.md`](handbook/OPS_STORAGE_API.en.md) | [`handbook/OPS_STORAGE_API.md`](handbook/OPS_STORAGE_API.md) | Deployment, Storage v2 layout, REST/WS API reference & streaming lifecycle |

### 2.2 Testing & Evidence (`testing/`)
| English | 简体中文 | Scope |
|---|---|---|
| [`testing/VALIDATION_SOP.en.md`](testing/VALIDATION_SOP.en.md) | [`testing/VALIDATION_SOP.md`](testing/VALIDATION_SOP.md) | GNSS-SDR, Mi 10 (`phone_validate`/`sidecar`), UB482 (`receiver_probe`/`obs_quality`), `bench_suite` |
| [`testing/EVIDENCE_LOG.md`](testing/EVIDENCE_LOG.md) | [`testing/EVIDENCE_LOG.md`](testing/EVIDENCE_LOG.md) | Raw quantitative logs & root-cause archive (single-source) |

## 3. Single-Source Tracking & Archive

- [`tracking/status.json`](tracking/status.json) — Machine-readable SSOT for signals, milestones, test counts, and changelog.
- [`tracking/PROGRESS_TABLE.html`](tracking/PROGRESS_TABLE.html) / [`tracking/PROGRESS_TABLE.md`](tracking/PROGRESS_TABLE.md) — Auto-generated dashboards (run `python python/render_progress.py`).
- [`tracking/BACKLOG.md`](tracking/BACKLOG.md) & [`tracking/WAVE14_17_ROADMAP.md`](tracking/WAVE14_17_ROADMAP.md) — Active engineering task cards (Chinese).
- [`AGENT_GUIDE.md`](AGENT_GUIDE.md) — Repository AI agent collaboration & doc-sync matrix (Chinese).
- [`archive/`](archive/) — Historical pre-v1 plans and superseded docs (read-only).
