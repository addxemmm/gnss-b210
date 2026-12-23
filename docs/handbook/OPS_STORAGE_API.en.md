# Build, Deployment, Storage v2 & API Reference (`OPS_STORAGE_API.en.md`)

[简体中文](OPS_STORAGE_API.md) · **English**

> Updated: 2026-12-23 (covers Waves 12–20 endpoints including `/quick/gain`, `/bench/*`, `/tracks/*`, and `./scripts/check_all.sh`).

---

## 1. Deployment & Daily Operations

- Branch convention: `main` with LF (`\n`) line endings enforced via `.gitattributes`.
- Optional dual-remote setup:
  - `origin`: public GitHub repository (`https://github.com/addxemmm/gnss-b210`)
  - `deploy`: optional bare Git repo on a Linux lab server with a `post-receive` checkout hook.
- Full-stack verification gate:

```bash
./scripts/check_all.sh                 # Full 9-stage gate
./scripts/check_all.sh --skip-web      # Skip Vitest + Vite build
./scripts/check_all.sh --quick         # Fast edit loop (skip clippy & web)
./scripts/check_all.sh --log gate.log  # Mirror output to log file
```

- `deploy/systemd/gnss-web.service` configures `LimitRTPRIO=99` and `AmbientCapabilities=CAP_SYS_NICE` for optional `--realtime` experiments; `deploy/install.sh` uses `systemctl enable` + `systemctl restart` to prevent stale PIDs.

---

## 2. Storage Layout v2 (`GNSS_ROOT`)

Never hardcode legacy `data/` or `jobs/` paths. Resolve everything through `backend/app/paths.py`:

```text
GNSS_ROOT/
├── config/          # defaults.json, signal_profiles.json, storage.json, ui.json (never auto-deleted)
├── inputs/          # User-uploaded reference files (never auto-deleted)
├── library/         # ephemeris/eph_<sha10>/, routes/, trajectories/, scenes/, motion/
├── runs/            # Self-contained run dirs: j_<hex>/ or live_<UTC>/
├── tmp/             # Temporary chunks & build dirs (TTL cleanup; /dev/shm/gnss_live_* preferred)
├── archive/         # Cold archive
├── logs/            # Includes tx_audit.ndjson
└── .storage-layout  # Content: "2"
```

Active `queued`/`running` jobs and live `stream_dir` folders (including `/dev/shm` chunks) are protected from automatic cleanup.

---

## 3. REST & WebSocket API Reference (Base: `/api/v1`)

### 3.1 Health, Devices & Time

| Method | Path | Description |
|---|---|---|
| `GET` | `/health` | FPGA MD5, UHD device status, sysfs-first `usb3_5000m`, clock source, disk & active jobs |
| `GET` | `/devices` | Multi-SDR capability registry (`driver`, `implemented`, `freq_range_hz`, `max_rate_sps`, `shared_tx_lo`, `tx_channels`) |
| `POST` | `/devices/{id}/probe` | Re-probe connected SDR hardware |
| `GET` | `/time/scales?utc=...` | Convert UTC to GPS / Galileo GST / BDT week & seconds-of-week |

### 3.2 Quick Console (`/quick/*`), Bench (`/bench/*`), Tracks (`/tracks/*`) & Jobs (`/jobs/*`)

| Method | Path | Description |
|---|---|---|
| `GET` | `/quick/status` | Live session state, hardware/gate status, `defaults`, `shm_free_gb`, `stream_storage` (`shm\|disk`), `underflows`, `source_stalls`, `tx_rate_msps`, `gain_online` |
| `POST` | `/quick/start` | Launch static/route simulation (16 signals, `Multi L1`, `Multi Wideband`, `loop=true` streaming, `outage_windows`, `climb_m`, `iono_model`/`tropo_model`, and `M15-2` impairments with 422 validation). Returns **`409 session_active`** unless `force=true`. |
| `POST` | `/quick/stop` | Stop active generation & `gnss-tx`. Optional `?session_id=` enforces ownership (`409 session_mismatch`). |
| `GET` | `/quick/log?lines=60` | Tail latest TX log |
| `POST` | `/quick/gain` | Hitless online gain (`{gain: 0..89.75, session_id?}`); validates ownership, writes control file atomically, logs `tx_audit.ndjson` |
| `GET` | `/bench/preflight` | Server-side preflight check (FPGA MD5, UHD, `usb3_5000m`, `NO_TX`, `/dev/shm`, active session) |
| `GET` | `/bench/truth/{kind}/{id}?points=200` | Downsampled truth track (`kind ∈ run\|job`, `points ≤ 300`, whitelist + traversal guard) with `sha256_16` |
| `GET` | `/bench/skyplot?kind=run\|job&id=...` | Satellite az/el/system/sv/cn0, carrier, sample rate & atmosphere from `manifest.json` |
| `GET` | `/bench/dual-rx` | Latest `dual_rx_*.json` summary & ≤300-point `truth`/`ub482`/`phone` tracks (returns empty 200 state if absent) |
| `POST` | `/tracks/import` | Upload GPX 1.1 / KML 2.2 / NMEA (`≤2 MB`, `413` oversized, `422` invalid); returns GeoJSON `LineString`, distance & elevation stats |
| `GET` | `/tracks/dual-rx.kml` | Download styled Google Earth `.kml` (Truth green, UB482 blue, Mi 10 amber; `404` if no artifact) |
| `GET/PUT` | `/quick/defaults` | Read/update defaults and `signal_profiles` |
| `GET/POST` | `/jobs` & `/jobs/{id}/{start,stop,artifacts/{name}}` | Batch job lifecycle & artifact download (`rf.iq`, `truth.csv`, `rf.sigmf-meta`, `manifest.json`) |
| `WS` | `/ws/jobs/{id}` | Real-time job event stream |

### 3.3 Other Control-Plane Routes

- `/scenes/*`, `/routes/plan` (OSRM / manual), `/routes/*`
- `/motion-profiles/*`, `/motion/presets` (10 built-in motion profiles)
- `/ephemeris/*` (RINEX upload/download/activation under `library/ephemeris/`)
- `/storage/*` (disk usage breakdown, retention config, safe cleanup)
- `/settings`, `/settings/ui` (display timezone and UI preferences)

---

## 4. Streaming Chunk Lifecycle (`loop=true`)

- `chunk_s = max(10, min(300, 3e9 / (4 * fs)))`; high-rate `20.46 / 25 Msps` uses ~30 s chunks (~3 GB) in `/dev/shm/gnss_live_<UTC>/`.
- On stop, only lightweight artifacts (`truth.csv`, `tx.log`, `generate.log`, `manifest.json`, `rf.sigmf-meta`) are copied to `runs/live_<UTC>/` and chunks are deleted.
- `_clip_outage_windows()` translates global `[start_s, end_s)` outage windows into each chunk's relative offset.
- `run.json` records `stream_storage` (`shm` or `disk`); disk fallback always emits a `[WARN]` line in `generate.log`.
