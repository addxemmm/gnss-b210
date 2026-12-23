# Signal Engine Technical Guide (`SIGNAL_ENGINE_GUIDE.en.md`)

[简体中文](SIGNAL_ENGINE_GUIDE.md) · **English**

This guide documents the core mathematical models, modulation invariants, navigation-message pitfalls, streaming chunk design, and physical-layer impairment engine behind **GNSS-B210**'s 16 GNSS signals.

---

## 1. Time Scales, Pseudorange Sign & Propagation Models

### 1.1 Time Scale Conversion Rules

All orbit integration, Doppler, and delay math runs in **continuous GPS time (`GpsTime`)**. Conversion to constellation-native time happens only when packing navigation messages:

| Constellation | Nav Time Scale | Relationship to GPST | Week Rollover |
|---|---|---|---|
| GPS / QZSS | GPST | Reference | 10-bit WN (`week % 1024`) |
| Galileo | GST | `GST_SOW = GPS_SOW`; epoch +1024 weeks | `(gps_week - 1024) mod 4096` |
| BeiDou (D1/B-CNAV) | BDT | **14 s behind GPS**: `bdt_abs = gps_abs - 14.0`; epoch 2006-01-01 | `(bdt_gps_week - 1356) mod 8192` |
| GLONASS | GLOT (UTC+3h) | Subtract leap seconds, add 3 h | Day-seconds `tb`, `N_T`, `N_4` |

**Key lessons**:
1. Always convert to `bdt_sow` before quantizing BeiDou `toc/toe` or computing `mod 75_600` (skipping the 14 s offset creates a ~6.5 km eastward bias).
2. **Per-system `--retime`**: Multi-constellation retiming uses `RinexNav::retimed_per_system()` with `align_time_to_grid()` so each system hits its native LSB (GPS/QZSS 16 s / CNAV 300 s, GAL 60 s, BDS D1 8 s @ BDT / B-CNAV 300 s, GLO 900 s).

### 1.2 Pseudorange & Satellite Clock Sign Convention

$$\rho = r_{\text{geom}}(t_{\text{rx}}, t_{\text{tx}}) + \text{Sagnac} - c \cdot \delta t_{\text{sv}}$$

where $\delta t_{\text{sv}} = a_{f0} + a_{f1}\Delta t + a_{f2}\Delta t^2 + \Delta t_{\text{rel}} - T_{\text{GD}}$. All signals reuse `rinex::Ephemeris` to keep the minus sign consistent (flipping it breaks convergence completely).

### 1.3 Continuous `f64` Phase Accumulation

Carrier and code phases are never reset at 1 ms boundaries. Outer millisecond steps (`MsStep`) remain anchored in `f64`; inner 1 ms loops use `f32` accumulation and 12× subcarrier LUTs to eliminate per-sample `floor()` calls.

### 1.4 Optional Atmosphere (`M15-1`: Klobuchar + Saastamoinen)

Default is `off` (zero extra floating-point operations, bit-identical to baseline). When enabled via `crates/gnss-core/src/atmo.rs`:

- `code_delay = geom.delay + dt_tropo + dt_iono` (group delay)
- `carrier_delay = geom.delay + dt_tropo - dt_iono` (phase advance; non-dispersive tropo shares sign)
- **Klobuchar (`--iono klobuchar`)**: IS-GPS-200 §20.3.3.5.2.5, scaled by $(F_{L1}/f)^2$; falls back to `IonoParams::default_daytime()` when RINEX headers omit `ION ALPHA/BETA` and broadcasts via LNAV SF4 Page 18.
- **Saastamoinen (`--tropo saastamoinen`)**: Sea-level standard atmosphere ($P_0 = 1013.25\text{ hPa}$, $T_0 = 288.15\text{ K}$, RH $70\%$) with $1/\sin(\text{el})$ mapping.
- `truth.csv` records `iono_m` / `tropo_m`, and `manifest.json` records `atmosphere`.

### 1.5 Optional Physical Impairments & `C²` Pull-In (`M15-2` + Wave 19)

Implemented in `crates/gnss-synth/src/impairments.rs` (all default `off`, bit-identical baseline SHA-256):

- **Elevation C/N0 roll-off (`--elev-cn0-model hemisphere`)**: $-8 \cdot ((90^\circ - \text{el})/85^\circ)^2\text{ dB}$.
- **Sector masking (`--mask-sector AZ1:AZ2:MIN_ELEV`)**: Repeatable, supports North wrap-around (`330:30:40`), logged to `manifest.json`.
- **360° Horizon profile (`--horizon-profile AZ:EL,...` or `@FILE`)**: Wrapping piecewise-linear skyline elevation mask combined with sector masks.
- **2-Ray & selective multipath (`--multipath DELAY:ATTEN:DOPP` + `--multipath-sv G02,G07|elev<35`)**: Gated per SV or elevation via `MsStep::mp_scale` to avoid common-mode absorption into receiver clock bias.
- **Timed CW / band-limited jammers (`--jammer cw|band:OFFSET_HZ:JSR_DB:START_S:END_S`)**: Independent deterministic RNG budgeted into AGC RMS to keep `clipped_samples = 0`.
- **Outage windows (`--outage START_S:END_S`)**: Mutes satellite channels while preserving continuous thermal noise and carrier/code phase evolution.
- **Quintic `C²` smooth pull-in (`--spoof-ramp hold:ramp:de:dn:du`)**: Uses $s(u) = 6u^5 - 15u^4 + 10u^3$ with zero velocity/acceleration discontinuities at endpoints. Verified in 90 s GNSS-SDR (`+100.95 m`, RMS `1.26 m`) and UB482 Wave 20 (`+121.98 m`, peak `4.999 m/s`, `#BESTVELA 0.010 m/s`, 0 fix gaps).

---

## 2. Spreading Codes, Modulation, MCR & Performance

| Signal Family | Chip Rate | Modulation | Recommended `fs` | Required B210 MCR |
|---|---|---|---|---|
| GPS / QZSS L1 C/A | 1.023 Mcps | BPSK(1) | `2.5 Msps` | `40 MHz` |
| Galileo E1 | 1.023 Mcps | BOC(1,1) / CBOC(6,1,1/11) | **`5.0 Msps`** (`gal_max_sat=12`) | `40 MHz` |
| GPS L2C / L1C / BDS B1C | 1.023 Mcps | BPSK(1) / TMBOC / QMBOC | `≥ 2.046 Msps` (`≥12.5` for BOC(6,1)) | `40.92 MHz` |
| BeiDou B1I / B2I | 2.046 Mcps | BPSK(2) | `4.092 Msps` | **`40.92 MHz`** |
| GLONASS G1 / G2 | 0.511 Mcps (FDMA) | BPSK(0.5) @ $f_0 + k\Delta f$ | `10.0 Msps` | `40 MHz` |
| L5 / E5a / E5b / B2a / B2b / B3I | 10.23 Mcps | BPSK(10) | `20.46 Msps` | **`40.92 MHz`** |

**Engine performance design (`M14-1` — 2.3–2.7× speedup)**:
- `rng.rs`: Doornik (2005) **ZIGNOR Ziggurat** deterministic normal RNG.
- `synth.rs`: 1 ms `f32` accumulation + `[f32; 12]` subcarrier LUTs + persistent worker pool + Unix `pwrite` (`--reuse-out` with `truncate(false)`).
- `plan/mod.rs`: Parallel millisecond geometry evaluation (`MAX_PLAN_THREADS = 8`).
- Benchmarks: 30 s 27-channel wideband drops from `26.5 s → 11.1 s` (`20.46 Msps` shm) and `31.25 s → 13.5 s` (`25 Msps` shm); throughput bench ~`293.4 Msps` (`14.34×` real-time).

---

## 3. Navigation Message Encoding Highlights & Pitfalls

| Signal | Framework | Critical Pitfalls Fixed |
|---|---|---|
| **GPS L1 C/A** | LNAV 50 bps · SF1–3 + SF4/5 | Cross-subframe parity (`D29*/D30*`); SF4/5 almanac inclination is **`δi = i0 - 0.30` semicircles** (16-bit signed), not raw `i0`; every 30 s frame carries decodable Page 18/25. |
| **QZSS L1 C/A** | LNAV Data ID=3 · PRN 193–202 | Eccentricity filter up to `0.10`; `AODO` fixed to `31`; broadcasts SV51/56/61; falls back when `<4` healthy RINEX records exist. |
| **Galileo E1 / E5b** | I/NAV 250 sps · 15 pages / 30 s | 4 ms primary code period (not 1 ms); odd-second page starts; `5.0 Msps / gal_max_sat=12 / route_hold_s=120 s` handles UB482 2019 firmware (`≥5` SVs, ignores post-2019 PRNs). `E1-C` phase offset remains `0.0` (verified equivalent on UB482 in `M13-2`). |
| **Galileo E5a** | F/NAV 50 sps · 500 bit / 10 s | `CS20` on E5a-I data, `CS100` on E5a-Q pilot. |
| **BeiDou B1I/B2I/B3I** | D1 50 bps + NH20 · 72 pages | `toe` (17-bit, LSB 8 s) splits across SF2 & SF3; BCH interleaving on SF4/5; `AmEpID = 11b` required for SV31–63 extended almanacs. |
| **GLONASS G1 / G2** | GNAV 100 sps + 511-chip m-seq | PZ-90 RK4 integration ($J_2$ + rotating frame); strings 6–15 are ICD-safe zero placeholders (`nA=0, C=0`) locked by unit test. |
| **GPS L2C / L5** | CNAV 300 bit (6 s / 12 s) | L2C CM/CL chip-level TDM; L5 I5 (`NH10`) + Q5 (`NH20`) quadrature. |
| **L1C / B1C / B2a / B2b** | CNAV-2 / B-CNAV1–3 + BCH/LDPC | Full loopback encode/decode self-checks pass (`SELF-CHECK ONLY` pending receiver hardware). |

---

## 4. Chunked Streaming & Wideband Multi-Constellation

1. **Chunk sizing**: `chunk_s = max(10, min(300, 3e9 / (4 * fs)))` in `/dev/shm/gnss_live_<id>/`. Requires free `/dev/shm > (LIVE_MAX_AHEAD + 1) * chunk_bytes + 1 GB` (~13 GB for 20.46/25 Msps); otherwise backend explicitly logs fallback and sets `stream_storage="disk"`.
2. **Continuous `truth.csv`**: Chunk 0 writes header; subsequent chunks append rows with strictly increasing UTC (deduplicating chunk boundary timestamps). Always index time analysis by `utc` or `gps_tow`.
3. **Wideband (`--wideband-b1i-l1`, `1568.259 MHz`)**: Offsets B1I at `−7.161 MHz` and GPS/GAL at `+7.161 MHz` **before** `plan_channel()`. Uses `retimed_per_system()`. 28 shared channels dilute per-SV power by ~`4.5 dB`, requiring `gain=89.75 dB` on the shielded bench.

---

## 5. 6-Step Checklist to Add a New GNSS Signal

1. **ICD Alignment**: Verify carrier, chip rate, secondary code, modulation, time scale, framing, FEC/CRC, and available receivers.
2. **`gnss-core` Implementation**: Add code tables, message encoder/decoder **round-trip unit tests**, and orbit/retime support.
3. **`gnss-synth` Integration**: Register `SignalType`, secondary-code periods, mixer kernel, `truth.csv`, and SigMF metadata.
4. **`gnss-cli` Exposure**: Add `--<signal>` flag, sample-rate lower bound, and mutual-exclusion checks.
5. **`backend/` & `web/` Profiles**: Register recommended `fs`, `mcr_hz`, `gain`, and readiness badge.
6. **4-Level Verification**: `cargo test` → `validate_iq.sh` (or explicit `SELF-CHECK ONLY`) → static hardware fix → 600–900 s dynamic run + `status.json` / `render_progress.py`.

---

## 6. Key Physical Receiver Laws

- **Single-B210 Shared TX LO**: Cannot emit L1 (`1575.42 MHz`) and L5 (`1176.45 MHz`) simultaneously (`398.97 MHz` gap > `56 MHz` max bandwidth).
- **Android cross-constellation switching**: Reboot (`adb reboot`) or issue `ACTION_CLEAR_AIDING` (`GNSScope 1.3.x`) when switching constellations to avoid stale HAL caches.
- **Shielded-box gain floor**: `45 dB` is a near-field safety default; over the `≥40 dB` conducted/shielded chain, UB482 locks cleanly from `60 dB` upward (`85 dB` nominal, `89.75 dB` for B1I 900 s and wideband).
- **UB482 height datum**: `$G*GGA` outputs MSL orthometric height `H`; convert to WGS84 ellipsoidal height via `h = H + N` (GGA field 12 `geoid_sep`) before comparing against `truth.csv`.
