# Testing generated IQ with `scripts/validate_iq.sh`

`scripts/validate_iq.sh` is a **file-only** validation harness. It runs GNSS-SDR
on an `int16` interleaved (`ci16_le`) IQ recording, adapts a stock GNSS-SDR
configuration to that file, and prints a compact summary plus a PASS/FAIL check
against an optional expected position.

It never opens the USRP and never transmits RF. Use it after `gnss-sim` (or any
other IQ generator) to answer: *did the receiver acquire, track, decode
ephemeris and compute a position?*

## Requirements

On the Linux machine that runs the receiver:

- `gnss-sdr` in `PATH` (0.0.19 is known to work);
- stock configs under `/usr/share/gnss-sdr/conf/` (override with
  `GNSS_SDR_CONF_DIR`);
- `python3` (stdlib only);
- an IQ file in `ishort` format (`ci16_le`: 2 × int16 per sample).

## Usage

```bash
scripts/validate_iq.sh <iq-file> --signal <sig> --fs <hz> [options]

# Positional shorthand:
scripts/validate_iq.sh <iq-file> <sig> <hz> [outdir] [options]
```

Signals and their GNSS-SDR templates:

| `--signal` | Template | Notes |
|---|---|---|
| `GPS_L1CA` | `gnss-sdr_GPS_L1_ishort.conf` | GPS L1 C/A |
| `GPS_L1C` | `presets/gnss-sdr_GPS_L1C.conf` | **self-check only** — no GNSS-SDR L1C chain |
| `GPS_L2C` | `presets/gnss-sdr_GPS_L2C.conf` | GPS L2C CM/CL, CNAV 12 s |
| `GPS_L5` | `presets/gnss-sdr_GPS_L5.conf` | GPS L5 I5/Q5, CNAV |
| `GLONASS_L1` | `presets/gnss-sdr_GLONASS_L1.conf` | GLONASS G1 C/A, FDMA 1602 MHz, 10 Msps |
| `GLONASS_G2` | `presets/gnss-sdr_GLONASS_G2.conf` | GLONASS G2 C/A, FDMA 1246 MHz, 10 Msps |
| `GAL_E1` | `gnss-sdr_Galileo_E1_ishort.conf` | Galileo E1-B/E1-C, I/NAV |
| `GAL_E5A` | `presets/gnss-sdr_GAL_E5A.conf` | Galileo E5a-I/Q, F/NAV + CS20/CS100 |
| `GAL_E5B` | `presets/gnss-sdr_GAL_E5B.conf` | Galileo E5b-I/Q, I/NAV + CS100 |
| `BDS_B1I` | `gnss-sdr_BDS_B1I_byte.conf` | adapted from `byte` to `ishort` |
| `BDS_B2I` | `gnss-sdr_BDS_B1I_byte.conf` | baseband-equivalent: same 2046 code + D1/NH20; RF 1207.14 MHz pending |
| `BDS_B2A` | — | **self-check only** — no GNSS-SDR B2a chain |
| `BDS_B3I` | `gnss-sdr_BDS_B3I_short.conf` | B3I (D1/NH20) |
| `BDS_B2B` | — | **self-check only** — no GNSS-SDR B2b chain |
| `QZSS_L1CA` | — | **self-check only** — no GNSS-SDR QZSS acquisition chain; verify with `cargo test -p gnss-core ca::tests` and phone/UB482 |

Options:

```text
--lat/--lon/--alt <deg|deg|m>  Expected WGS84 position (default: truth.csv row 1)
--tolerance-m <m>              Allowed 3-D error of the final/latest fix (default 100)
--out/--log-dir <dir>          Output directory (default /tmp/gnss-validate/<sig>_<utc>)
--truth <csv>                  Truth CSV (default: <iq-dir>/truth.csv if present)
--prns <list>                  GPS L2C/L5, GLONASS, BDS, E5a/E5b PRN list, e.g. 7,8,9,14,30,4
--channels <n>                 GPS/GAL channel count (default 8; L2C/L5/GLONASS/BDS/E5a/E5b = #PRNs)
--timeout <s>                  Wall-clock limit for gnss-sdr (default 900, 0 = none)
```

For `GPS_L2C`, `GPS_L5`, `GLONASS_L1`, `BDS_B1I`, `BDS_B3I`, `GAL_E5A` and `GAL_E5B`,
a PRN list is **required** (via `--prns` or a truth CSV). GNSS-SDR otherwise scans
all PRNs sequentially on each channel, which is extremely slow. The truth CSV is
read by `system`/`signal` columns, so all generated files work with the same
format produced by `gnss-sim`.

`GPS_L1C` and `BDS_B2A` are intentionally not run: GNSS-SDR 0.0.19/0.0.22 have no
L1C or B2a acquisition/tracking/telemetry blocks. The script prints a
`SELF-CHECK ONLY` notice and exits non-zero; it never fabricates a PASS. Verify
the generated L1C signal with `cargo test -p gnss-core cnav2` and the B2a signal
with `cargo test -p gnss-core bcnav2` (plus the `gnss-synth` correlation tests).

`BDS_B2A` and `BDS_B2B` are also reported as `SELF-CHECK ONLY` (exit code 3):
GNSS-SDR has no B2a/B2b receiver. Verify them with
`cargo test -p gnss-core b2a`, `cargo test -p gnss-core bcnav2`,
`cargo test -p gnss-core b2b`, `cargo test -p gnss-core bcnav3`, and the
corresponding `gnss-synth` correlation tests.

## What gets adapted

For every run the script writes `validate_<SIGNAL>.conf` into the output
directory and injects/removes:

- `SignalSource.filename`, `item_type=ishort`, `sampling_frequency`, `samples=0`;
- `GNSS-SDR.internal_fs_sps` and a pass-through `Resampler`
  (`sample_freq_in/out` both equal `--fs`);
- `Ishort_To_Complex` + `Pass_Through` conditioner (fixes the B1I `byte`
  template);
- `PVT.positioning_mode=Single` (sane for a finite file), 500 ms output;
- all acquisition/tracking/telemetry/observables/PVT dumps off, RTCM server and
  TTY outputs off, RINEX/GPX/KML/GeoJSON output off;
- BDS `Channels_<B1|B3>.count` / E5b `Channels_7X.count` / L5 `Channels_L5.count` and
  `ChannelN.satellite` from the PRN list.

GNSS-SDR runs **inside the output directory**, so its log, NMEA and summary
files stay together and do not pollute the repository.

## Summary and PASS/FAIL

The script locates the newest `gnss-sdr.*.log.INFO.*` and prints:

```text
Acquisitions:  7 (C14, C19, C21, C22, C31, C34, C35)
Tracked:       7 (C14, C19, C21, C22, C31, C34, C35)
C/N0:          17.1 .. 48.5 dB-Hz (median 45.6, n=308)
Ephemeris:     saved: BeiDou DNAV Ephemeris
Almanac:       not saved (empty/invalid map)
PVT positions: 7684
First fix:     39.3357230, -98.9007630, 1783.5 m @ ...
Last fix (log): 39.3019380, -99.3256960, -3375.5 m @ ...
Latest TOW:    39.3357000, -98.9008000, 1782.8 m @ ...   (only if different)
TOW order:     non-monotonic (3550 fixes, span 0:03:30.940000)
Expected:      39.3357178, -98.9008041, 1795.0 m
Error (last):  E ... m, N ... m, U ... m | 2D ... m, 3D ... m
Last-10% med:  ...
Tolerance:     100 m (3D, final/latest fix)
RESULT:        FAIL (...)
```

PASS requires all of:

1. `gnss-sdr` exited 0;
2. at least one PVT fix;
3. if an expected position is given, the **last** fix is within
   `--tolerance-m` in 3-D (ENU computed against WGS84). When the newest
   timestamp in the log differs from the last logged epoch (GNSS-SDR can emit
   non-monotonic TOW at the tail), that latest-TOW fix must also be within
   tolerance.

`Last-10% med` is diagnostic only; it helps distinguish a real bias from a
single bad final epoch. Position values in the INFO log are printed by GNSS-SDR
with 4 decimals; the matching console-log epoch (6 decimals) is substituted
when available, so the error calculation uses the better precision.

Exit codes: `0` PASS, `1` validation failure, `2` usage/environment error.

## Examples

Galileo static file, expected position also auto-read from `truth.csv`:

```bash
scripts/validate_iq.sh /tmp/gal_alm_now/rf.iq GAL_E1 2500000 \
  --lat 39.3357178 --lon -98.9008041 --alt 1795
```

BeiDou B3I with an explicit PRN list and a looser tolerance:

```bash
scripts/validate_iq.sh /tmp/b3i240/rf.iq BDS_B3I 20460000 \
  --prns 14,19,21,22,31,34,35,42 \
  --lat 39.3357178 --lon -98.9008041 --alt 1795 --tolerance-m 100
```

B1I using the adjacent truth CSV:

```bash
scripts/validate_iq.sh /dev/shm/b1i/rf.iq BDS_B1I 4092000 \
  --truth /dev/shm/b1i/truth.csv
```

Positional form (IQ, signal, fs, output dir):

```bash
scripts/validate_iq.sh /tmp/gal_new2/rf.iq GAL_E1 2500000 /tmp/val/gal_new2
```

## Generating fresh test IQ

`gnss-sim` produces `rf.iq`, `truth.csv` and SigMF metadata. Example GPS and B1I
files at the Nairobi test site (both verified with this harness):

```bash
cd /home/emba/workspace/gnss/app
GPS_RINEX=/home/emba/workspace/gnss/library/ephemeris/eph_eb590a9d9e/nav.rnx
BDS_RINEX=/home/emba/workspace/gnss/library/ephemeris/eph_3e7c2676ff/nav.rnx

./target/release/gnss-sim --rinex "$GPS_RINEX" --start 2026-11-24T04:00:00Z \
  --duration 90 --fs 2500000 --lat 39.3357178 --lon -98.9008041 --alt 1795 \
  --out /tmp/val/gen_gps

./target/release/gnss-sim --rinex "$BDS_RINEX" --start 2026-11-24T05:00:00Z \
  --duration 120 --fs 4092000 --beidou --no-gps --bds-max-sat 8 \
  --lat 39.3357178 --lon -98.9008041 --alt 1795 \
  --out /tmp/val/gen_b1i

# Galileo E5b (I/NAV reuse; no phone validation)
./target/release/gnss-sim --rinex "$GPS_RINEX" --start 2026-11-25T10:05:00Z \
  --duration 60 --fs 20460000 --galileo-e5b --no-gps --gal-max-sat 6 \
  --lat 39.3357178 --lon -98.9008041 --alt 1795 --retime \
  --out /tmp/val/gen_e5b

scripts/validate_iq.sh /tmp/val/gen_e5b/rf.iq GAL_E5B 20460000 \
  --prns 36,6,11,5,4,34 \
  --lat 39.3357178 --lon -98.9008041 --alt 1795

# GPS L5 (CNAV; data I5 + pilot Q5)
./target/release/gnss-sim --rinex "$GPS_RINEX" --start 2026-11-25T20:05:00Z \
  --duration 90 --fs 20460000 --gps-l5 --max-sat 6 --cn0 50 \
  --lat 39.3357178 --lon -98.9008041 --alt 1795 --retime \
  --out /tmp/val/gen_l5

scripts/validate_iq.sh /tmp/val/gen_l5/rf.iq GPS_L5 20460000 \
  --prns 7,8,9,14,30,4 \
  --lat 39.3357178 --lon -98.9008041 --alt 1795
```

Then run the harness against each `rf.iq`. Keep B1I recordings at ~120 s and
avoid very low-elevation satellites when possible: short B1I files can decode
ephemeris but produce too few usable epochs for an RTKLIB fix.

## Known-state notes (2026-11-25)

- Galileo E1 and B1I PVT are expected to stay within the default 100 m.
- Galileo E5b uses the same I/NAV message; the 2026-11-25 60 s static recording
  passed with 6 satellites, 586 fixes and a 36.5 m 3-D error. E5b needs PVT
  averaging enabled (the harness does this automatically); phones do not
  receive E5b, so GNSS-SDR/F9P is the validation target.
- B3I PVT: the simulator signal is correct. The previous ~37 km tail was caused by
  GNSS-SDR's B3I tracking block defaulting to 1 ms coherent integration while
  D1 symbols are 20 ms. `validate_iq.sh` now injects
  `Tracking_B3.extend_correlation_symbols=20` (and enables PVT averaging); the
  240 s recording then **PASSes** with 7 satellites, 3784 fixes and a 3-D error
  of 11.4 m. The `TOW update does not match` warnings are benign GNSS-SDR
  artifacts.
- GPS L5 (2026-11-25, 90 s static) passed with 5 tracked satellites, CNAV
  ephemeris/UTC/ionosphere decoded, 1495 fixes and an 80.3 m 3-D error. The
  preset tracks the I5 data component and integrates one full 10 ms CNAV
  symbol (`Tracking_L5.extend_correlation_symbols=10`); without that, 0.0.19
  interpolates TOW at the 1 ms code rate and the pseudoranges acquire a
  ~60 ms common bias, so PVT never converges.
- Very large files are read at file-source speed; a 240 s / 20.46 Msps B3I
  recording takes tens of seconds, not four minutes.

## Phone validation harness

The phone-side tools have their own pure-Python regression tests (no device or
RF needed):

`powershell
python -m pytest python/tests -q
`

They cover NMEA parsing, ENU error math, multi-band NDJSON aggregation, tag
filtering, truth.csv time matching, PASS/FAIL rules, and adb command
construction.  The on-device run is:

`powershell
python python/phone_validate.py --serial e03e3272 \
  --apk ../gnsscope/app/build/outputs/apk/release/app-release.apk \
  --seconds 60 --tag smoke --screen-off \
  --band-only --require GPS:1575.42 --min-cn0 10
`

PASS requires one new tagged session whose state records cover the capture
window.  With --truth the probe also matches each phone fix to the nearest
truth epoch and requires the horizontal/speed error to be inside tolerance.
