#!/usr/bin/env bash
# validate_iq.sh — file-based GNSS-SDR validation harness for generated IQ.
#
# Runs GNSS-SDR on a recorded/generated int16 (ci16_le) IQ file, adapting one of
# the stock GNSS-SDR configuration files for the requested signal, then prints a
# compact acquisition/tracking/PVT summary and checks the final fix against an
# optional expected position.  File source only: this script never touches RF.
#
# Usage:
#   scripts/validate_iq.sh <iq-file> --signal <sig> --fs <hz> [options]
#   scripts/validate_iq.sh <iq-file> <sig> <hz> [outdir] [options]
#
# Signals:
#   GPS_L1CA   GPS L1 C/A          -> gnss-sdr_GPS_L1_ishort.conf
#   GPS_L1C    GPS L1C (CNAV-2)    -> self-check only (no GNSS-SDR L1C)
#   GPS_L2C    GPS L2C (CNAV)      -> presets/gnss-sdr/gnss-sdr_GPS_L2C.conf
#   GPS_L5     GPS L5 (CNAV)       -> presets/gnss-sdr/gnss-sdr_GPS_L5.conf
#   GLONASS_L1 GLONASS G1 C/A      -> presets/gnss-sdr/gnss-sdr_GLONASS_L1.conf
#   GLONASS_G2 GLONASS G2 C/A      -> presets/gnss-sdr/gnss-sdr_GLONASS_G2.conf
#   GAL_E1     Galileo E1 (I/NAV)  -> gnss-sdr_Galileo_E1_ishort.conf
#   GAL_E5A    Galileo E5a (F/NAV) -> presets/gnss-sdr/gnss-sdr_GAL_E5A.conf
#   GAL_E5B    Galileo E5b         -> presets/gnss-sdr/gnss-sdr_GAL_E5B.conf
#   BDS_B1I    BeiDou B1I          -> gnss-sdr_BDS_B1I_byte.conf (adapted to ishort)
#   BDS_B2I    BeiDou B2I          -> B1I chain (same 2046 code + D1/NH20; baseband check)
#   BDS_B3I    BeiDou B3I          -> gnss-sdr_BDS_B3I_short.conf
#   BDS_B1C    BeiDou B1C          -> self-check only (no GNSS-SDR B1C in 0.0.19)
#   BDS_B2A    BeiDou B2a          -> self-check only (GNSS-SDR 0.0.19 has no B2a)
#   BDS_B2B    BeiDou B2b          -> self-check only (GNSS-SDR has no B2b)
#
# Exit codes: 0 = PASS, 1 = validation failure, 2 = usage/environment error,
#             3 = signal not supported by GNSS-SDR (no receiver run).
set -euo pipefail

PROG="$(basename "$0")"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_PRESETS="$SCRIPT_DIR/../presets/gnss-sdr"
CONF_DIR="${GNSS_SDR_CONF_DIR:-/usr/share/gnss-sdr/conf}"
TOLERANCE_M=100
TIMEOUT_S=900
CHANNELS=""

usage() {
  cat <<EOF
Usage: $PROG <iq-file> --signal <sig> --fs <hz> [options]
       $PROG <iq-file> <sig> <hz> [outdir] [options]

Signals: GPS_L1CA | GPS_L1C | GPS_L2C | GPS_L5 | GLONASS_L1 | GLONASS_G2 |
         GAL_E1 | GAL_E5A | GAL_E5B | BDS_B1I | BDS_B2I | BDS_B1C | BDS_B3I | BDS_B2A | BDS_B2B

Note: GPS_L1C, BDS_B1C, BDS_B2A and BDS_B2B have no GNSS-SDR receiver yet; they are
      reported as "self-check only" and never as PASS/FAIL.

Options:
  --signal <sig>        Signal type (see above). Also accepted positionally.
  --fs <hz>             IQ sample rate in Hz. Also accepted positionally.
  --out, --log-dir <d>  Output/log directory. Also accepted positionally (4th).
  --lat <deg>           Expected WGS84 latitude for PASS/FAIL.
  --lon <deg>           Expected WGS84 longitude.
  --alt <m>             Expected WGS84 ellipsoid height (default: truth.csv).
  --tolerance-m <m>     Allowed 3-D position error, final/latest fix (default 100).
  --prns <list>         GPS L2C/L5/BDS/E5b only: explicit PRNs, e.g. 14,19,21,22
  --truth <csv>         Truth CSV (default: <iq-dir>/truth.csv when present).
  --channels <n>        Channel count for GPS/GAL (default 8; L2C/L5/BDS/E5b use PRN count).
  --timeout <s>         Wall-clock timeout for gnss-sdr (default 900; 0 = none).
  -h, --help            Show this help.

Configuration adaptation:
  internal fs, source filename/format/rate, pass-through conditioner, PVT Single,
  RTCM/TTY/dump outputs disabled, and the L2C/L5/BDS/E5b PRN list is injected per run.

PASS requires: gnss-sdr exit 0, at least one PVT fix, and (when an expected
position is given) both the final logged fix and the latest-TOW fix (when they
differ) within --tolerance-m in 3-D.

Examples:
  $PROG /tmp/gal_alm_now/rf.iq GAL_E1 2500000 \\
      --lat 39.3357178 --lon -98.9008041 --alt 1795
  $PROG /tmp/b3i240/rf.iq BDS_B3I 20460000 --truth /tmp/b3i240/truth.csv \\
      --lat 39.3357178 --lon -98.9008041 --alt 1795
EOF
}

die() { echo "$PROG: $*" >&2; exit 2; }

need_value() { [ "$#" -ge 2 ] || die "option $1 needs a value"; }

# ---------------------------------------------------------------- arguments
POSITIONAL=()
while [ "$#" -gt 0 ]; do
  case "$1" in
    -h|--help) usage; exit 0 ;;
    --signal) need_value "$@"; SIGNAL="$2"; shift 2 ;;
    --fs|--sample-rate) need_value "$@"; FS="$2"; shift 2 ;;
    --out|--outdir|--log-dir) need_value "$@"; OUT="$2"; shift 2 ;;
    --lat) need_value "$@"; LAT="$2"; shift 2 ;;
    --lon) need_value "$@"; LON="$2"; shift 2 ;;
    --alt) need_value "$@"; ALT="$2"; shift 2 ;;
    --tolerance-m) need_value "$@"; TOLERANCE_M="$2"; shift 2 ;;
    --prns) need_value "$@"; PRNS="$2"; shift 2 ;;
    --truth) need_value "$@"; TRUTH="$2"; shift 2 ;;
    --channels) need_value "$@"; CHANNELS="$2"; shift 2 ;;
    --timeout) need_value "$@"; TIMEOUT_S="$2"; shift 2 ;;
    --) shift; while [ "$#" -gt 0 ]; do POSITIONAL+=("$1"); shift; done ;;
    -*) die "unknown option: $1 (try --help)" ;;
    *) POSITIONAL+=("$1"); shift ;;
  esac
done

IQ="${IQ:-}"
[ -n "$IQ" ] || IQ="${POSITIONAL[0]:-}"
if [ -z "${SIGNAL:-}" ] && [ "${#POSITIONAL[@]}" -ge 2 ]; then SIGNAL="${POSITIONAL[1]}"; fi
if [ -z "${FS:-}" ] && [ "${#POSITIONAL[@]}" -ge 3 ]; then FS="${POSITIONAL[2]}"; fi
if [ -z "${OUT:-}" ] && [ "${#POSITIONAL[@]}" -ge 4 ]; then OUT="${POSITIONAL[3]}"; fi

[ -n "$IQ" ] || { usage >&2; die "missing IQ file"; }
[ -f "$IQ" ] || die "IQ file not found: $IQ"
[ -r "$IQ" ] || die "IQ file not readable: $IQ"
[ -n "${SIGNAL:-}" ] || die "missing --signal (GPS_L1CA|GPS_L1C|GPS_L2C|GPS_L5|GLONASS_L1|GLONASS_G2|GAL_E1|GAL_E5A|GAL_E5B|BDS_B1I|BDS_B1C|BDS_B3I|BDS_B2A|BDS_B2B)"

normalize_signal() {
  local s
  s="$(printf '%s' "$1" | tr '[:lower:]' '[:upper:]' | tr -d ' _/-')"
  case "$s" in
    GPSL1C|GPSL1CD|L1C) echo GPS_L1C ;;
    GPSL1CA|GPSL1|GPS|L1CA|L1) echo GPS_L1CA ;;
    GPSL2C|GPSL2|L2C|2S) echo GPS_L2C ;;
    GPSL5|GPSL5I|L5|L5I) echo GPS_L5 ;;
    GLONASSG1CA|GLONASSL1CA|GLONASSG1|GLONASSL1|GLONASS|G1CA|G1|1G) echo GLONASS_L1 ;;
    GLONASSG2CA|GLONASSL2CA|GLONASSG2|GLONASSL2|G2CA|G2|2G) echo GLONASS_G2 ;;
    GALE1|GALILEOE1|GALILEO|E1) echo GAL_E1 ;;
    GALE5A|GALILEOE5A|E5A) echo GAL_E5A ;;
    GALE5B|GALILEOE5B|E5B) echo GAL_E5B ;;
    BDSB1I|BEIDOUB1I|B1I) echo BDS_B1I ;;
    BDSB2I|BEIDOUB2I|B2I) echo BDS_B2I ;;
    BDSB1C|BEIDOUB1C|B1C) echo BDS_B1C ;;
    BDSB2A|BEIDOUB2A|B2A) echo BDS_B2A ;;
    BDSB2B|BEIDOUB2B|B2B) echo BDS_B2B ;;
    BDSB3I|BEIDOUB3I|B3I) echo BDS_B3I ;;
    *) return 1 ;;
  esac
}

SIGNAL="$(normalize_signal "$SIGNAL")" || die "unknown signal type: $SIGNAL"

# BeiDou B1C: GNSS-SDR 0.0.19 has no B1C acquisition/tracking/telemetry blocks
# (later releases advertise experimental B1C tracking, but none is installed
# here).  Do not fake a PASS: report the limitation and point at the Rust
# B-CNAV1/Weil round-trip self-check.
if [ "$SIGNAL" = "BDS_B1C" ]; then
  cat >&2 <<'EOF'
BDS_B1C: self-check only — no GNSS-SDR B1C acquisition/tracking/telemetry block.
No receiver run was performed and no PASS/FAIL is claimed.
Verify the generator with:
  cargo test -p gnss-core b1c
  cargo test -p gnss-core bcnav1
  cargo test -p gnss-synth b1c
EOF
  exit 3
fi

# GNSS-SDR 0.0.19 (and current main) ships no B2a telemetry decoder.  Do not
# fake a PASS: report the limitation and let the Rust round-trip self-check
# (crates/gnss-core/src/bcnav2_decode.rs) stand in until a B2a receiver exists.
if [ "$SIGNAL" = "BDS_B2A" ]; then
  cat >&2 <<'EOF'
BDS_B2A: self-check only — GNSS-SDR has no B2a acquisition/tracking/telemetry block.
No receiver run was performed and no PASS/FAIL is claimed.
Verify the generator with:
  cargo test -p gnss-core bcnav2
  cargo test -p gnss-synth b2a
EOF
  exit 3
fi

# B2b is also absent from GNSS-SDR.  Report the honest status; the generator is
# verified by the Rust B-CNAV3 round-trip (LDPC(162,81) + CRC-24Q) and the code
# table checks, not by a receiver.
if [ "$SIGNAL" = "BDS_B2B" ]; then
  cat >&2 <<'EOF'
BDS_B2B: self-check only — GNSS-SDR has no B2b acquisition/tracking/telemetry block.
No receiver run was performed and no PASS/FAIL is claimed.
Verify the generator with:
  cargo test -p gnss-core b2b
  cargo test -p gnss-core bcnav3
  cargo test -p gnss-synth b2b
EOF
  exit 3
fi

# GPS L1C: GNSS-SDR 0.0.19/0.0.22 has no L1C acquisition/tracking/telemetry
# blocks.  There is nothing to run here, so report the honest status instead of
# producing a fake PASS.  The signal itself is verified by the Rust CNAV-2
# self-check decoder (cargo test -p gnss-core cnav2).
if [ "$SIGNAL" = "GPS_L1C" ]; then
  cat >&2 <<EOF
$PROG: GPS L1C validation is self-check only

  No GNSS-SDR L1C receiver chain is available (0.0.19/0.0.22 have no L1C
  acquisition, tracking or CNAV-2 telemetry decoder).  This harness will not
  report PASS or FAIL for GPS_L1C.

  Generated signal:  gnss-sim --gps-l1c ...
  Self-check:        cargo test -p gnss-core cnav2
                     (BCH(51,8), LDPC(1200,600)/(548,274), CRC-24Q,
                      interleaver and ephemeris/UTC round-trip)

  The placeholder preset is presets/gnss-sdr/gnss-sdr_GPS_L1C.conf.
EOF
  echo "RESULT:        SELF-CHECK ONLY (no GNSS-SDR L1C receiver)" >&2
  exit 2
fi

case "$SIGNAL" in
  GPS_L1CA)
    BASE="$CONF_DIR/gnss-sdr_GPS_L1_ishort.conf"
    PREFIX=1C; SIGCODE=1C; DEFAULT_CHANNELS=8 ;;
  GPS_L2C)
    BASE="$REPO_PRESETS/gnss-sdr_GPS_L2C.conf"
    PREFIX=2S; SIGCODE=2S; DEFAULT_CHANNELS=6 ;;
  GPS_L5)
    BASE="$REPO_PRESETS/gnss-sdr_GPS_L5.conf"
    PREFIX=L5; SIGCODE=L5; DEFAULT_CHANNELS=6 ;;
  GLONASS_L1)
    BASE="$REPO_PRESETS/gnss-sdr_GLONASS_L1.conf"
    PREFIX=1G; SIGCODE=1G; DEFAULT_CHANNELS=6 ;;
  GLONASS_G2)
    BASE="$REPO_PRESETS/gnss-sdr_GLONASS_G2.conf"
    PREFIX=2G; SIGCODE=2G; DEFAULT_CHANNELS=6 ;;
  GAL_E1)
    BASE="$CONF_DIR/gnss-sdr_Galileo_E1_ishort.conf"
    PREFIX=1B; SIGCODE=1B; DEFAULT_CHANNELS=8 ;;
  GAL_E5A)
    BASE="$REPO_PRESETS/gnss-sdr_GAL_E5A.conf"
    PREFIX=5X; SIGCODE=5X; DEFAULT_CHANNELS=6 ;;
  GAL_E5B)
    BASE="$REPO_PRESETS/gnss-sdr_GAL_E5B.conf"
    PREFIX=7X; SIGCODE=7X; DEFAULT_CHANNELS=6 ;;
  BDS_B1I)
    BASE="$CONF_DIR/gnss-sdr_BDS_B1I_byte.conf"
    PREFIX=B1; SIGCODE=B1; DEFAULT_CHANNELS=0 ;;
  BDS_B2I)
    # B2I reuses the B1I 2046-chip code and D1/NH20 message.  A file-source
    # GNSS-SDR B1I chain validates the baseband code/message; the 1207.14 MHz
    # RF carrier still needs UB482/other receiver coverage.
    BASE="$CONF_DIR/gnss-sdr_BDS_B1I_byte.conf"
    PREFIX=B1; SIGCODE=B1; DEFAULT_CHANNELS=0 ;;
  BDS_B3I)
    BASE="$CONF_DIR/gnss-sdr_BDS_B3I_short.conf"
    PREFIX=B3; SIGCODE=B3; DEFAULT_CHANNELS=0 ;;
esac
[ -f "$BASE" ] || die "GNSS-SDR config template not found: $BASE"

# Derive sample rate from SigMF metadata when not supplied.
if [ -z "${FS:-}" ]; then
  SIGMF="$(dirname "$IQ")/rf.sigmf-meta"
  if [ -f "$SIGMF" ]; then
    FS="$(python3 - "$SIGMF" <<'PY'
import json, sys
try:
    meta = json.load(open(sys.argv[1], encoding="utf-8"))
    fs = meta.get("global", {}).get("core:sample_rate")
    if fs:
        print(int(round(float(fs))))
except Exception:
    pass
PY
)"
    [ -n "$FS" ] && echo "note: using sample rate from $SIGMF: $FS Hz" >&2
  fi
fi
[ -n "${FS:-}" ] || die "missing --fs (Hz); no SigMF sample rate found next to IQ"
case "$FS" in ''|*[!0-9]*) die "--fs must be a positive integer (got: $FS)";; esac
[ "$FS" -gt 0 ] || die "--fs must be positive"

case "$TOLERANCE_M" in ''|*[!0-9.]*) die "--tolerance-m must be numeric";; esac
case "$TIMEOUT_S" in ''|*[!0-9]*) die "--timeout must be an integer number of seconds";; esac
if [ -n "${CHANNELS:-}" ]; then
  case "$CHANNELS" in ''|*[!0-9]*) die "--channels must be an integer";; esac
fi

IQ="$(readlink -f "$IQ")"
IQ_DIR="$(dirname "$IQ")"
IQ_BYTES="$(stat -c %s "$IQ")"
[ $((IQ_BYTES % 4)) -eq 0 ] || echo "warning: IQ size is not a multiple of 4 bytes (int16 I/Q)" >&2

# ------------------------------------------------------- truth / expectations
if [ -z "${TRUTH:-}" ] && [ -f "$IQ_DIR/truth.csv" ]; then
  TRUTH="$IQ_DIR/truth.csv"
fi
TRUTH_LAT=""; TRUTH_LON=""; TRUTH_ALT=""
if [ -n "${TRUTH:-}" ]; then
  [ -f "$TRUTH" ] || die "truth CSV not found: $TRUTH"
  IFS=$'\t' read -r TRUTH_LAT TRUTH_LON TRUTH_ALT < <(
    python3 - "$TRUTH" <<'PY'
import csv, sys
lat = lon = alt = ""
try:
    with open(sys.argv[1], newline="", encoding="utf-8") as f:
        row = next(csv.DictReader(f), None)
    if row:
        lat = (row.get("lat_deg") or "").strip()
        lon = (row.get("lon_deg") or "").strip()
        alt = (row.get("alt_m") or "").strip()
except Exception:
    pass
print(f"{lat}\t{lon}\t{alt}")
PY
  ) || true
fi
[ -n "${LAT:-}" ] || LAT="$TRUTH_LAT"
[ -n "${LON:-}" ] || LON="$TRUTH_LON"
[ -n "${ALT:-}" ] || ALT="$TRUTH_ALT"
if { [ -n "${LAT:-}" ] && [ -z "${LON:-}" ]; } || { [ -z "${LAT:-}" ] && [ -n "${LON:-}" ]; }; then
  die "expected position needs both --lat and --lon"
fi
[ -n "${ALT:-}" ] || ALT=0
if [ -n "${LAT:-}" ] && [ -n "${LON:-}" ]; then
  HAVE_EXPECTED=1
else
  HAVE_EXPECTED=0
fi

# ---------------------------------------------------------- explicit PRN list
PRNS="${PRNS:-}"
PRNS="$(printf '%s' "$PRNS" | tr '[:space:]' ',' | tr -s ',' | sed 's/^,//; s/,$//')"
if [ -z "$PRNS" ] && [ -n "${TRUTH:-}" ]; then
  PRNS="$(python3 - "$TRUTH" "$SIGNAL" <<'PY'
import csv, sys
path, sig = sys.argv[1], sys.argv[2]
if sig == "GPS_L2C":
    want = "L2C"
elif sig == "GPS_L5":
    want = "L5I"
elif sig == "GLONASS_L1":
    want = "G1 C/A"
elif sig == "GLONASS_G2":
    want = "G2 C/A"
elif sig == "GAL_E5A":
    want = "E5A-I"
elif sig == "GAL_E5B":
    want = "E5B-I"
elif sig == "BDS_B1I":
    want = "B1I"
elif sig == "BDS_B2I":
    want = "B2I"
else:
    want = "B3I"
seen, out = set(), []
try:
    with open(path, newline="", encoding="utf-8") as f:
        for row in csv.DictReader(f):
            system = (row.get("system") or "").strip().lower()
            signal = (row.get("signal") or "").strip().upper()
            if sig == "GPS_L2C":
                if not ("gps" in system or signal.startswith("L2C")):
                    continue
            elif sig == "GPS_L5":
                if not ("gps" in system or signal.startswith("L5")):
                    continue
            elif sig == "GLONASS_L1":
                if not ("glonass" in system or signal.startswith("G1")):
                    continue
            elif sig == "GLONASS_G2":
                if not ("glonass" in system or signal.startswith("G2")):
                    continue
            elif sig == "GAL_E5A":
                if not ("galileo" in system or signal.startswith("E5A")):
                    continue
            elif sig == "GAL_E5B":
                if not ("galileo" in system or signal.startswith("E5B")):
                    continue
            elif sig == "BDS_B2I":
                if not ("beidou" in system or "bds" in system or signal.startswith("B2I")):
                    continue
            elif sig in ("BDS_B1I", "BDS_B3I"):
                if not ("beidou" in system or "bds" in system or signal in ("B1I", "B3I")):
                    continue
            if signal and signal != want:
                continue
            try:
                prn = int(float(row.get("prn") or 0))
            except ValueError:
                continue
            if prn > 0 and prn not in seen:
                seen.add(prn)
                out.append(str(prn))
except Exception as e:
    print(f"warning: could not read PRNs from {path}: {e}", file=sys.stderr)
print(",".join(out))
PY
)"
fi

if [ "$SIGNAL" = "BDS_B1I" ] || [ "$SIGNAL" = "BDS_B2I" ] || [ "$SIGNAL" = "BDS_B3I" ] || [ "$SIGNAL" = "GAL_E5A" ] || [ "$SIGNAL" = "GAL_E5B" ] || [ "$SIGNAL" = "GPS_L5" ] || [ "$SIGNAL" = "GPS_L2C" ] || [ "$SIGNAL" = "GLONASS_L1" ] || [ "$SIGNAL" = "GLONASS_G2" ]; then
  if [ -z "$PRNS" ]; then
    die "$SIGNAL needs an explicit PRN list: pass --prns 14,19,... or --truth <csv>"
  fi
  case "$PRNS" in *[!0-9,]*) die "invalid --prns list: $PRNS" ;; esac
  CHANNELS="$(printf '%s' "$PRNS" | awk -F, '{print NF}')"
  [ "$CHANNELS" -gt 0 ] || die "empty --prns list"
else
  if [ -z "${CHANNELS:-}" ]; then CHANNELS="$DEFAULT_CHANNELS"; fi
  [ "$CHANNELS" -gt 0 ] || die "--channels must be positive"
fi

# ---------------------------------------------------------------- run layout
if [ -z "${OUT:-}" ]; then
  OUT="${TMPDIR:-/tmp}/gnss-validate/${SIGNAL}_$(date -u +%Y%m%d-%H%M%S)"
fi
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
CONF="$OUT/validate_${SIGNAL}.conf"
STDOUT_LOG="$OUT/gnss-sdr.stdout.log"

# --------------------------------------------------------- generate config
python3 - "$BASE" "$CONF" "$FS" "$IQ" "$PREFIX" "$SIGCODE" "$CHANNELS" "$PRNS" "$SIGNAL" <<'PY'
import re, sys

base, conf, fs, iq, prefix, sigcode, channels, prns_arg, signal = sys.argv[1:10]

drop_prefixes = (
    "GNSS-SDR.internal_fs_sps",
    "SignalSource.",
    "DataTypeAdapter.",
    "InputFilter.",
    "Resampler.",
    "Channel.signal",
    "Channels.in_acquisition",
    "Observables.",
    "PVT.",
    "ControlThread.wait_for_flowgraph",
)
drop_re = re.compile(
    r"^(Channels_\w+\.count|Channel\d+\.satellite"
    r"|(Acquisition|Tracking|TelemetryDecoder)_\w+\.dump)"
)

kept = []
with open(base, encoding="utf-8", errors="replace") as f:
    for line in f:
        s = line.strip()
        if not s or s.startswith(";"):
            kept.append(line.rstrip("\n"))
            continue
        if s.startswith(drop_prefixes) or drop_re.match(s):
            continue
        kept.append(line.rstrip("\n"))

# Keep only one [GNSS-SDR] header; the override block re-declares it.
header = "[GNSS-SDR]"
body = [ln for ln in kept if ln.strip() != header]

prns = [p for p in re.split(r"[,\s]+", prns_arg.strip()) if p]

lines = [header]
lines += [""]
lines += [
    "GNSS-SDR.internal_fs_sps=" + fs,
    "",
    ";######### SIGNAL SOURCE (validate_iq.sh) #########",
    "SignalSource.implementation=File_Signal_Source",
    "SignalSource.filename=" + iq,
    "SignalSource.item_type=ishort",
    "SignalSource.sampling_frequency=" + fs,
    "SignalSource.samples=0",
    "SignalSource.repeat=false",
    "SignalSource.dump=false",
    "SignalSource.enable_throttle_control=false",
    "",
    ";######### SIGNAL CONDITIONER (validate_iq.sh) #########",
    "SignalConditioner.implementation=Signal_Conditioner",
    "DataTypeAdapter.implementation=Ishort_To_Complex",
    "InputFilter.implementation=Pass_Through",
    "InputFilter.input_item_type=gr_complex",
    "InputFilter.output_item_type=gr_complex",
    "Resampler.implementation=Pass_Through",
    "Resampler.item_type=gr_complex",
    "Resampler.sample_freq_in=" + fs,
    "Resampler.sample_freq_out=" + fs,
    "Resampler.dump=false",
    "",
    ";######### CHANNELS (validate_iq.sh) #########",
    "Channels_" + prefix + ".count=" + channels,
    "Channels.in_acquisition=1",
    "Channel.signal=" + sigcode,
]
for i, prn in enumerate(prns):
    lines.append(f"Channel{i}.satellite={prn}")

if signal in ("BDS_B1I", "BDS_B3I"):
    lines += [
        "",
        "; BeiDou D1: 20 ms coherent integration per 50 bps nav bit",
        "; (GNSS-SDR default 1 ms breaks the 20 ms/symbol DNAV decoder)",
        "Tracking_" + prefix + ".extend_correlation_symbols=20",
    ]

lines += [
    "",
    ";######### DUMPS OFF (validate_iq.sh) #########",
    "Acquisition_" + prefix + ".dump=false",
    "Tracking_" + prefix + ".dump=false",
    "TelemetryDecoder_" + prefix + ".dump=false",
    "Observables.implementation=Hybrid_Observables",
    "Observables.dump=false",
    "",
    ";######### PVT FOR A FILE SOURCE (validate_iq.sh) #########",
    "PVT.implementation=RTKLIB_PVT",
    "PVT.positioning_mode=Single",
    "PVT.iono_model=Broadcast",
    "PVT.trop_model=Saastamoinen",
    "PVT.output_rate_ms=500",
    "PVT.display_rate_ms=1000",
    "PVT.averaging_depth=100",
    "PVT.flag_averaging=true",
    "PVT.dump=false",
    "PVT.dump_filename=./pvt",
    "PVT.nmea_dump_filename=./pvt.nmea",
    "PVT.flag_nmea_tty_port=false",
    "PVT.flag_rtcm_server=false",
    "PVT.flag_rtcm_tty_port=false",
    "PVT.rinex_output_enabled=false",
    "PVT.gpx_output_enabled=false",
    "PVT.kml_output_enabled=false",
    "PVT.geojson_output_enabled=false",
    "",
]

with open(conf, "w", encoding="utf-8", newline="\n") as f:
    f.write("\n".join([header] + body + lines[1:]))
PY

command -v gnss-sdr >/dev/null 2>&1 || die "gnss-sdr not found in PATH"

{
  echo "=== validate_iq.sh ==="
  echo "IQ:            $IQ ($IQ_BYTES bytes)"
  echo "Signal:        $SIGNAL"
  echo "Sample rate:   $FS Hz"
  echo "Config:        $CONF (from $BASE)"
  echo "Channels:      $CHANNELS${PRNS:+  PRNs: $PRNS}"
  echo "Output dir:    $OUT"
  if [ "$HAVE_EXPECTED" -eq 1 ]; then
    echo "Expected:      lat $LAT, lon $LON, alt $ALT m (tolerance ${TOLERANCE_M} m)"
  else
    echo "Expected:      (none; PASS only requires a PVT fix)"
  fi
  echo "----------------------"
} | tee "$OUT/summary.txt"

GNSS_RC=0
START_TS="$(date +%s)"
set +e
if [ "$TIMEOUT_S" -gt 0 ]; then
  ( cd "$OUT" && timeout --signal=INT --kill-after=30 "$TIMEOUT_S" \
      gnss-sdr --config_file="$CONF" --log_dir="$OUT" ) >"$STDOUT_LOG" 2>&1
else
  ( cd "$OUT" && gnss-sdr --config_file="$CONF" --log_dir="$OUT" ) >"$STDOUT_LOG" 2>&1
fi
GNSS_RC=$?
set -e
ELAPSED=$(( $(date +%s) - START_TS ))

INFO_LOG=""
if [ -L "$OUT/gnss-sdr.INFO" ] && [ -f "$(readlink -f "$OUT/gnss-sdr.INFO")" ]; then
  INFO_LOG="$(readlink -f "$OUT/gnss-sdr.INFO")"
fi
if [ -z "$INFO_LOG" ]; then
  INFO_LOG="$(find "$OUT" -maxdepth 1 -type f -name 'gnss-sdr.*.log.INFO.*' \
    -printf '%T@ %p\n' 2>/dev/null | sort -n | tail -1 | cut -d' ' -f2- || true)"
fi

{
  echo "Run:           ${ELAPSED} s, gnss-sdr exit $GNSS_RC"
  echo "INFO log:      ${INFO_LOG:-<none>}"
  echo "stdout log:    $STDOUT_LOG"
} | tee -a "$OUT/summary.txt"

set +e
python3 - "$INFO_LOG" "$STDOUT_LOG" "$SIGNAL" "$LAT" "$LON" "$ALT" \
  "$TOLERANCE_M" "$GNSS_RC" <<'PY' | tee -a "$OUT/summary.txt"
import math
import datetime
import os
import re
import statistics
import sys

(info_path, stdout_path, signal, exp_lat_s, exp_lon_s, exp_alt_s,
 tol_s, gnss_rc_s) = sys.argv[1:9]

tol = float(tol_s)
gnss_rc = int(gnss_rc_s)


def read_text(path):
    if not path or not os.path.isfile(path):
        return ""
    with open(path, "rb") as f:
        return f.read().decode("utf-8", "replace")


def strip_ansi(s):
    return re.sub(r"\x1b\[[0-9;]*m", "", s)


info = read_text(info_path)
out = strip_ansi(read_text(stdout_path))
both = info + "\n" + out

# ---- positions (INFO is complete; the console log has more decimals)
info_pos_re = re.compile(
    r"RTKLIB Position at (.+?) is Lat = ([-+]?\d+(?:\.\d+)?) \[deg\], "
    r"Long = ([-+]?\d+(?:\.\d+)?) \[deg\], Height\s*=\s*([-+]?\d+(?:\.\d+)?)"
)
out_pos_re = re.compile(
    r"Position at (.+?)(?: UTC)? using \d+ observations is Lat = ([-+]?\d+(?:\.\d+)?) "
    r"\[deg\], Long = ([-+]?\d+(?:\.\d+)?) \[deg\], Height = ([-+]?\d+(?:\.\d+)?)"
)

info_pos = [(m.group(1).strip(), float(m.group(2)), float(m.group(3)), float(m.group(4)))
            for m in info_pos_re.finditer(info)]
out_pos = [(m.group(1).strip(), float(m.group(2)), float(m.group(3)), float(m.group(4)))
           for m in out_pos_re.finditer(out)]
n_pos = len(info_pos) if info_pos else len(out_pos)
if info_pos:
    # The INFO log is complete but prints 4 decimals; the console log prints
    # 6 decimals for a subset of epochs.  Use the console values when the
    # timestamp matches, while keeping the full INFO epoch sequence/order.
    out_by_ts = {p[0].replace(" UTC", "").strip(): p for p in out_pos}
    pos = []
    for p in info_pos:
        q = out_by_ts.get(p[0])
        pos.append((p[0], q[1], q[2], q[3]) if q else p)
else:
    pos = out_pos

# ---- acquisitions
acq_re = re.compile(r"positive acquisition, satellite\s+([A-Za-z])\s+(\d+)")
acq = []
for m in acq_re.finditer(info):
    sid = f"{m.group(1).upper()}{int(m.group(2)):02d}"
    if sid not in acq:
        acq.append(sid)

# ---- tracked satellites (stdout has these for Galileo; INFO for BDS)
trk_re = re.compile(
    r"Tracking of .*? signal started on channel \d+ for satellite\s+(\w+)\s+PRN\s+(\w+)"
)
sys_letter = {"beidou": "C", "galileo": "E", "gps": "G", "glonass": "R", "sbas": "S"}
trk = []
for m in trk_re.finditer(both):
    system, prn = m.group(1), m.group(2)
    if prn[:1].isalpha():
        sid = prn.upper()
    else:
        sid = sys_letter.get(system.lower(), system[:1].upper()) + f"{int(prn):02d}"
    if sid not in trk:
        trk.append(sid)

# ---- C/N0 (telemetry messages carry CN0=; some signals only log it on stdout)
cn0 = [float(x) for x in re.findall(r"CN0\s*=\s*([0-9]+(?:\.[0-9]+)?)", both)]
cn0 = [x for x in cn0 if 0.0 < x < 70.0]

# ---- ephemeris / almanac persistence
eph_saved, alm_saved, alm_failed = [], [], 0
for line in info.splitlines():
    msg = line.split("] ", 1)[-1] if "] " in line else line
    if "Failed to save" in msg:
        if "almanac" in msg.lower():
            alm_failed += 1
        continue
    if "Saved" not in msg:
        continue
    cleaned = re.sub(r"^Saved\s+", "", msg)
    cleaned = re.sub(r"\s+map data\s*$", "", cleaned, flags=re.I)
    cleaned = re.sub(r"\s+data\s*$", "", cleaned, flags=re.I)
    if re.search(r"ephemeris", cleaned, re.I):
        if cleaned not in eph_saved:
            eph_saved.append(cleaned)
    if re.search(r"almanac", cleaned, re.I):
        if cleaned not in alm_saved:
            alm_saved.append(cleaned)

# ---- geodetic helpers
A = 6378137.0
F = 1.0 / 298.257223563
E2 = F * (2.0 - F)


def ecef(lat, lon, h):
    la, lo = math.radians(lat), math.radians(lon)
    n = A / math.sqrt(1.0 - E2 * math.sin(la) ** 2)
    return ((n + h) * math.cos(la) * math.cos(lo),
            (n + h) * math.cos(la) * math.sin(lo),
            (n * (1.0 - E2) + h) * math.sin(la))


def enu_error(lat, lon, h, rlat, rlon, rh):
    x, y, z = ecef(lat, lon, h)
    rx, ry, rz = ecef(rlat, rlon, rh)
    dx, dy, dz = x - rx, y - ry, z - rz
    la, lo = math.radians(rlat), math.radians(rlon)
    e = -math.sin(lo) * dx + math.cos(lo) * dy
    n = (-math.sin(la) * math.cos(lo) * dx
         - math.sin(la) * math.sin(lo) * dy
         + math.cos(la) * dz)
    u = (math.cos(la) * math.cos(lo) * dx
         + math.cos(la) * math.sin(lo) * dy
         + math.sin(la) * dz)
    return e, n, u, math.hypot(e, n), math.sqrt(e * e + n * n + u * u)


def fmt_pos(p):
    return f"{p[1]:.7f}, {p[2]:.7f}, {p[3]:.1f} m"


print("=== GNSS-SDR summary ===")
if acq:
    more = "" if len(acq) <= 24 else f" ... (+{len(acq) - 24})"
    print(f"Acquisitions:  {len(acq)} ({', '.join(acq[:24])}{more})")
else:
    print("Acquisitions:  0")

if trk:
    more = "" if len(trk) <= 24 else f" ... (+{len(trk) - 24})"
    print(f"Tracked:       {len(trk)} ({', '.join(trk[:24])}{more})")
else:
    print("Tracked:       0")

if cn0:
    print(f"C/N0:          {min(cn0):.1f} .. {max(cn0):.1f} dB-Hz "
          f"(median {statistics.median(cn0):.1f}, n={len(cn0)})")
else:
    print("C/N0:          n/a")

print("Ephemeris:     " + ("saved: " + "; ".join(eph_saved) if eph_saved else "not saved"))
if alm_saved:
    print("Almanac:       saved: " + "; ".join(alm_saved))
elif alm_failed:
    print("Almanac:       not saved (empty/invalid map)")
else:
    print("Almanac:       not saved")

print(f"PVT positions: {n_pos}")
latest = last = None
if pos:
    first, last = pos[0], pos[-1]
    latest = last
    print(f"First fix:     {fmt_pos(first)}  @ {first[0]}")
    print(f"Last fix (log): {fmt_pos(last)}  @ {last[0]}")

    def parse_ts(s):
        for fmt in ("%Y-%b-%d %H:%M:%S.%f", "%Y-%b-%d %H:%M:%S"):
            try:
                return datetime.datetime.strptime(s, fmt)
            except ValueError:
                pass
        return None

    stamped = [(parse_ts(p[0]), p) for p in pos]
    stamped = [(t, p) for t, p in stamped if t is not None]
    if stamped:
        latest = max(stamped, key=lambda x: x[0])[1]
        earliest = min(stamped, key=lambda x: x[0])[1]
        if latest[0] != last[0]:
            print(f"Latest TOW:    {fmt_pos(latest)}  @ {latest[0]}")
        if earliest[0] != first[0]:
            print(f"Earliest TOW:  {fmt_pos(earliest)}  @ {earliest[0]}")
        times = [t for t, _ in stamped]
        if any(times[i] > times[i + 1] for i in range(len(times) - 1)):
            span = max(times) - min(times)
            print(f"TOW order:     non-monotonic ({len(pos)} fixes, span {span})")
else:
    print("First fix:     none")
    print("Last fix:      none")

have_expected = bool(exp_lat_s.strip()) and bool(exp_lon_s.strip())
failures = []
if gnss_rc != 0:
    failures.append(f"gnss-sdr exit {gnss_rc}")
if n_pos == 0:
    failures.append("no PVT fix")

if have_expected:
    rlat = float(exp_lat_s)
    rlon = float(exp_lon_s)
    rh = float(exp_alt_s) if exp_alt_s.strip() else 0.0
    print(f"Expected:      {rlat:.7f}, {rlon:.7f}, {rh:.1f} m")
    if pos:
        checks = [("last", last)]
        if latest is not None and latest[0] != last[0]:
            checks.append(("latest TOW", latest))
        worst_d3 = 0.0
        for label, p in checks:
            e, n, u, h2, d3 = enu_error(p[1], p[2], p[3], rlat, rlon, rh)
            print(f"Error ({label}): E {e:+.1f} m, N {n:+.1f} m, U {u:+.1f} m "
                  f"| 2D {h2:.1f} m, 3D {d3:.1f} m")
            if d3 > worst_d3:
                worst_d3 = d3
        tail = pos[-max(1, len(pos) // 10):]
        mlat = statistics.median(p[1] for p in tail)
        mlon = statistics.median(p[2] for p in tail)
        malt = statistics.median(p[3] for p in tail)
        me, mn, mu, mh2, md3 = enu_error(mlat, mlon, malt, rlat, rlon, rh)
        print(f"Last-10% med:  {mlat:.7f}, {mlon:.7f}, {malt:.1f} m "
              f"| 2D {mh2:.1f} m, 3D {md3:.1f} m")
        print(f"Tolerance:     {tol:.0f} m (3D, final/latest fix)")
        if worst_d3 > tol:
            failures.append(f"fix 3D error {worst_d3:.1f} m > {tol:.0f} m")

if failures:
    print("RESULT:        FAIL (" + "; ".join(failures) + ")")
    print("None of these are RF tests; everything above came from a file source.")
    sys.exit(1)

print("RESULT:        PASS")
print("None of these are RF tests; everything above came from a file source.")
sys.exit(0)
PY
SUMMARY_RC=$?
set -e

exit "$SUMMARY_RC"
