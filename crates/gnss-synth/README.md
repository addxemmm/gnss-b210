# gnss-synth

Clean-room GPS L1 C/A signal synthesis for the `gnss-sim` CLI.

## Pipeline

```
RINEX 2 nav ──► broadcast orbit + clock ──► satellite selection
     │                                         │
     │                                         ▼
     ├──► LNAV subframes 1/2/3 (+4 page18 / 5) ──► 50 bit/s data
     │
     └──► per-ms delay / code phase / Doppler ──► NCO + C/A + BPSK
                                                   │
                                                   ▼
                              rf.iq (ci16_le) + truth.csv + SigMF + manifest
```

The orbit, Sagnac rotation, clock, parity and message layout follow the public
GPS interface specification, IS-GPS-200 (Table 20-IV, §20.3.3, §20.3.5). No
third-party simulator source is used.

## CLI

```bash
cargo run --release --bin gnss-sim -- \
  --rinex /path/to/brdc0010.22n \
  --start 2022-01-01T00:00:00Z \
  --duration 30 --fs 5000000 --freq 1575420000 \
  --out out/ --lat 31.2304 --lon 121.4737 --alt 10
```

Optional:

```bash
# 10 Hz trajectory CSV: t,lat,lon,alt (seconds, deg, deg, m)
--trajectory route.csv

# receiver / signal knobs
--cn0 45 --elev-mask 5 --max-sat 12 --seed 42 --agc-rms 3000
```

## Outputs

| file | content |
|---|---|
| `rf.iq` | interleaved little-endian `int16` I/Q, one complex sample per 4 bytes |
| `truth.csv` | receiver state at 10 Hz plus az/el/range/range-rate/Doppler/CN0 per satellite (`iono_m`/`tropo_m` are 0) |
| `rf.sigmf-meta` | SigMF 1.0: `core:datatype=ci16_le`, `core:sample_rate`, `core:frequency`, `gnss:week`, `gnss:tow_at_sample0` |
| `manifest.json` | inputs, selected satellites, AGC/clipping statistics, file sizes, model notes |

`--start` is UTC; internally the generator converts to GPS time using the leap
seconds in the RINEX header (18 s for the 2022 test file). `gnss:tow_at_sample0`
in SigMF and the truth timestamps are GPS time / UTC respectively.

## Signal model

- C/A: G1/G2 LFSRs, ICD Table 3-I PRN taps, 1023 chips at 1.023 Mchip/s.
- Carrier: complex baseband at the Doppler frequency; per-ms two-point phase
  interpolation and a per-sample complex NCO.
- Data: LNAV 50 bit/s, subframes 1/2/3 carry clock/ephemeris, subframe 4 page 18
  carries UTC/ionosphere, other subframe 4/5 pages are legal empty pages.
- Noise: deterministic SplitMix64 + Box-Muller complex Gaussian, scaled so that
  the per-satellite amplitude follows the requested C/N0.
- AGC: one fixed gain maps the composite in-phase RMS to `--agc-rms` LSB; the
  number of clipped samples is recorded in `manifest.json`.

## Known limitations

- Ionospheric and tropospheric delays are not modelled (truth reports 0).
- No multipath, antenna pattern, group-delay or front-end effects.
- Satellite visibility is evaluated once at the start; the set is held for the
  whole run (fine for short scenarios).
- The LNAV almanac (subframes 4/5 excluding page 18) is empty, not a real
  almanac.
- Ephemeris selection accepts records within ±5 h of the start time.
