# SDR Transmission Abstraction & Multi-Device Capabilities

[简体中文](SDR_ABSTRACTION.md) · **English**

This document defines the SDR driver abstraction contract across the **C++ transmitter (`cpp/gnss-tx`)** and **FastAPI control plane (`backend/`)**, the safety gates, hardware capability comparisons, and physical LO constraints.

---

## 1. Design Goals

1. **Decoupled core & driver**: Rust `gnss-sim` outputs standard little-endian interleaved `sc16` IQ + SigMF metadata; the transmitter talks to concrete hardware only through `SdrSink`.
2. **Safety gates first**: Every driver requires `--tx`, `GNSS_ALLOW_TX=1`, and serial/device whitelisting; `--dry-run` is always the default.
3. **Explicit capability modeling**: Frequency span, bandwidth, MCR, TX channels, shared LO, and timed-TX support are exposed via API so the Web Console blocks unreachable settings before launch.

---

## 2. C++ `SdrSink` Interface (`cpp/gnss-tx/src/sdr_sink.hpp`)

- Active driver: **`uhd`** (`UhdB210Sink`, built on UHD `multi_usrp`).
- Planned / conditional drivers: **`hackrf`** (optional compile via `-DGNSS_TX_ENABLE_HACKRF=ON` when `libhackrf` is present), `bladerf`, `pluto`, `limesdr`, `uhd_x310`.
- Key virtual methods:
  - `capabilities()` → `SdrDriverCapabilities`
  - `configure()` → validates hardware serial whitelist, MCR, frequency, gain, bandwidth, and antenna
  - `run(SampleSource&, target_samples, stop)` → returns `TxStats` (`samples_sent`, `underflows`, `async_errors`, `send_timeouts`, `startup_timeouts`, `interrupted`, `completed`)
  - `set_tx_gain(double gain_db)` → hitless online gain adjustment (default `false` no-op for drivers without runtime gain)

### 2.1 `UhdB210Sink` Production Highlights

1. **Post-open serial verification**: Re-reads `mboard_serial` via `get_usrp_tx_info()` before configuring RF parameters.
2. **Timed start & guaranteed EOB**: Sends `start_of_burst=true` with future `time_spec`; always transmits a zero-length `end_of_burst=true` packet on normal exit, `SIGINT/SIGTERM/SIGHUP`, or error, followed by a 50 ms `recv_async_msg()` drain loop to capture trailing `UNDERFLOW`/`SEQ_ERROR`/`TIME_ERROR`.
3. **Zero-underflow `FollowDir`**: Dedicated prefetch thread + 3 s bounded ring buffer + pre-opened next chunk + single recycler thread moving consumed chunks into `free/` (paired with `posix_fallocate` and `gnss-sim --reuse-out`). No `stat()`/`open()` ever runs in the UHD hot path.
4. **USB3 frame size**: UHD `send_frame_size` is measured in **bytes** (B210 max single frame = `2040 × 4 + 16 B CHDR = 8176 B`). Default is `8192` bytes (with `num_send_frames=4096` for high-rate live streams).
5. **Opt-in `--realtime` & startup timeout separation**: `gnss-tx` runs at normal priority by default because elevating only the synchronous TX loop to `SCHED_FIFO(99)` on shared cores starves UHD's libusb async thread (`uf 2 → 24`). Pass `--realtime` to opt into moderate `0.5F` RT when cores are isolated. Zero-byte returns during `--start-delay` are counted under `startup_timeouts`, separate from steady-state `send_timeouts`.

---

## 3. Online Gain Control (`--control-file` / `POST /api/v1/quick/gain`)

1. A dedicated `GainControl` thread reads `--control-file` every 100 ms (accepting `gain = 65.5`, case-insensitive, CRLF-safe) and updates an atomic value + generation counter.
2. The UHD loop polls the atomic counter once between `send()` batches and calls `UhdB210Sink::set_tx_gain()`, clamping to `[0.0, 89.75]` dB and logging `[control] set_tx_gain=<val> dB`.
3. Backend `POST /api/v1/quick/gain` validates session ownership (`409 session_mismatch` on mismatch), writes the file atomically via `os.replace`, updates `session["gain"]`, and appends to `logs/tx_audit.ndjson`.

---

## 4. Optional `HackrfSink`

Built only when `-DGNSS_TX_ENABLE_HACKRF=ON` and `libhackrf` is found via `pkg-config`:
- Pure conversion helper `sc16_to_sc8()` / `convert_sc16_to_sc8()` (arithmetic right shift by 8, clamped to `[-128, 127]`, covered by CTest `hackrf_convert`).
- Capabilities: `1 MHz–6 GHz`, `2–20 Msps`, `0–47 dB`, 1 TX channel.

---

## 5. Multi-SDR Capability Comparison

| Feature | USRP B210 (**active**) | HackRF One (planned) | BladeRF 2.0 (planned) | ADALM-Pluto (planned) | LimeSDR (planned) | USRP X310 (planned) |
|---|---|---|---|---|---|---|
| `--driver` | `uhd` | `hackrf` | `bladerf` | `pluto` | `limesdr` | `uhd_x310` |
| RFIC | AD9361 | MAX2837 + RFFC5072 | AD9361 | AD9363 | LMS7002M | Dual daughterboards |
| Freq range | 50 MHz–6 GHz | 1 MHz–6 GHz | 47 MHz–6 GHz | 325 MHz–3.8 GHz | 10 MHz–3.5 GHz | 10 MHz–6 GHz (UBX) |
| Max TX rate | 61.44 Msps | 20 Msps | 61.44 Msps | ~3–5 Msps (USB2) | 61.44 Msps | 200 Msps (10GbE) |
| Max inst. BW | 56 MHz | 20 MHz | 56 MHz | 20 MHz (56 ext.) | 60 MHz | 160 MHz / ch |
| Format | `sc16` (12-bit) | `sc8` (8-bit) | `sc16` (12-bit) | `sc16` (12-bit) | `sc16` (12-bit) | `sc16` (16-bit) |
| TX channels / LO | 2 TX, **shared LO** | 1 TX | 2 TX, **shared LO** | 1 TX (Rev C/D 2T) | 2 TX, shared LO | 2 slots, **independent LOs** |
| Host bus | USB 3.0 | USB 2.0 | USB 3.0 | USB 2.0 | USB 3.0 | Dual 10GbE / PCIe |
| Timed TX / EOB | Native | No | Yes | No | Yes | Native |

---

## 6. Why a Single USRP B210 Cannot Emit L1 + L5 Simultaneously

- **L1 (`1575.42 MHz`) − L5 (`1176.45 MHz`) = `398.97 MHz`**.
- Both `TX0` and `TX1` on a B210 share a single AD9361 TX LO, and maximum instantaneous bandwidth is `56 MHz`.
- True simultaneous dual-band L1 + L5 requires either **two B210 units locked to a common 10 MHz reference + 1 PPS** (`M6` contract) or a **USRP X310** with two independent RF daughterboards.
