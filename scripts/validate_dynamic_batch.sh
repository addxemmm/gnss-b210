#!/usr/bin/env bash
# Batch dynamic validation for the 10 GNSS-SDR static-PASS signals (M4-1).
#
# For each signal: generate a 120 s static + motion IQ with gnss-sim, run
# validate_iq.sh against the truth end point, require >=1 km tracked
# displacement, then delete the large IQ immediately.
#
# Usage: scripts/validate_dynamic_batch.sh [--signals SIG1,SIG2] [--work DIR]
set -uo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SIM="${SIM_BIN:-$REPO_ROOT/target/release/gnss-sim}"
WORK="${WORK_ROOT:-/tmp/val_dyn}"
OUT="${OUT_DIR:-$REPO_ROOT/out/gnss_sdr_dyn}"
RINEX="${RINEX:-$(ls -t /home/emba/workspace/gnss/library/ephemeris/*/nav.rnx 2>/dev/null | head -1)}"
DISP_MIN=1000
TOLERANCE_M=100
SPEED_MPS="${SPEED_MPS:-15}"

SIGNALS_FILTER=""
while [ $# -gt 0 ]; do
  case "$1" in
    --signals) SIGNALS_FILTER="$2"; shift 2 ;;
    --work) WORK="$2"; shift 2 ;;
    --out) OUT="$2"; shift 2 ;;
    -h|--help) sed -n '2,12p' "$0"; exit 0 ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
done

if [ ! -x "$SIM" ]; then echo "gnss-sim not found: $SIM" >&2; exit 2; fi
if [ -z "$RINEX" ] || [ ! -f "$RINEX" ]; then echo "no RINEX nav file" >&2; exit 2; fi
mkdir -p "$WORK" "$OUT"

# SIG|FS|FREQ|LAT|LON|ALT|DURATION|FLAGS
TABLE=$(cat <<'EOF'
GPS_L1CA|2500000|1575420000|-1.2864|36.8172|1795|240|
BDS_B1I|4092000|1561098000|39.9042|116.4074|50|240|--beidou --bds-max-sat 10
GLONASS_L1|10000000|1602000000|55.7558|37.6173|150|240|--glonass
GLONASS_G2|10000000|1246000000|55.7558|37.6173|150|240|--glonass-g2
BDS_B2I|4092000|1207140000|39.9042|116.4074|50|240|--beidou-b2i --bds-max-sat 10
GPS_L2C|2046000|1227600000|-1.2864|36.8172|1795|300|--gps-l2c
GPS_L5|20460000|1176450000|-1.2864|36.8172|1795|300|--gps-l5
GAL_E5A|20460000|1176450000|-1.2864|36.8172|1795|300|--galileo-e5a --gal-max-sat 8
GAL_E5B|20460000|1207140000|-1.2864|36.8172|1795|300|--galileo-e5b --gal-max-sat 8
BDS_B3I|20460000|1268520000|39.9042|116.4074|50|300|--beidou --beidou-b3i --bds-max-sat 10
EOF
)

selected() {
  [ -z "$SIGNALS_FILTER" ] && return 0
  case ",$SIGNALS_FILTER," in *",$1,"*) return 0 ;; esac
  return 1
}

RESULTS="$OUT/results.ndjson"
: > "$RESULTS"
overall=0
while IFS='|' read -r sig fs freq lat lon alt dur flags; do
  [ -z "$sig" ] && continue
  selected "$sig" || continue
  dir="$WORK/$sig"
  rm -rf "$dir"; mkdir -p "$dir"
  echo "=== $sig (${dur}s, fs=$fs) ==="
  start="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  end_pos=$(python3 "$REPO_ROOT/python/dynamic_trajectory.py" \
    --lat "$lat" --lon "$lon" --alt "$alt" --duration "$dur" --speed "$SPEED_MPS" --out "$dir/trajectory.csv") || {
      echo "$sig: trajectory failed" >&2; overall=1; continue; }
  end_lat=$(echo "$end_pos" | cut -d, -f1)
  end_lon=$(echo "$end_pos" | cut -d, -f2)
  end_alt=$(echo "$end_pos" | cut -d, -f3)

  # shellcheck disable=SC2086
  "$SIM" --rinex "$RINEX" --start "$start" --retime --retime-to "$start" \
    --duration "$dur" --fs "$fs" --freq "$freq" --out "$dir" \
    --trajectory "$dir/trajectory.csv" --cn0 50 --elev-mask 5 --max-sat 12 \
    $flags >"$dir/generate.log" 2>&1 </dev/null
  gen_rc=$?
  if [ $gen_rc -ne 0 ] || [ ! -f "$dir/rf.iq" ]; then
    echo "$sig: generation failed rc=$gen_rc" >&2
    echo "{\"signal\":\"$sig\",\"pass\":false,\"reason\":\"generation rc=$gen_rc\"}" >> "$RESULTS"
    overall=1; rm -f "$dir/rf.iq"; continue
  fi

  "$REPO_ROOT/scripts/validate_iq.sh" "$dir/rf.iq" --signal "$sig" --fs "$fs" \
    --truth "$dir/truth.csv" --lat "$end_lat" --lon "$end_lon" --alt "$end_alt" \
    --tolerance-m "$TOLERANCE_M" --timeout 1800 >"$dir/validate.log" 2>&1 </dev/null
  val_rc=$?

  python3 - "$sig" "$dir/validate.log" "$val_rc" "$DISP_MIN" "$TOLERANCE_M" "$lat" "$lon" "$end_lat" "$end_lon" <<'PY' >> "$RESULTS"
import json, math, re, sys
sig, log, rc, disp_min, tol, s_lat, s_lon, e_lat, e_lon = (
    sys.argv[1], sys.argv[2], int(sys.argv[3]), float(sys.argv[4]), float(sys.argv[5]),
    float(sys.argv[6]), float(sys.argv[7]), float(sys.argv[8]), float(sys.argv[9]),
)
text = open(log, encoding="utf-8", errors="replace").read()
def pos(label):
    m = re.search(rf"{label}:\s+(-?[0-9.]+), (-?[0-9.]+), (-?[0-9.]+)", text)
    return (float(m.group(1)), float(m.group(2)), float(m.group(3))) if m else None
first = pos("First fix")
last = pos(r"Last fix \(log\)")
start_pt = (s_lat, s_lon)
end_pt = (e_lat, e_lon)
def hav(a, b):
    if not a or not b: return None
    r = 6371000.0
    p1, p2 = math.radians(a[0]), math.radians(b[0])
    dp = p2 - p1
    dl = math.radians(b[1] - a[1])
    h = math.sin(dp/2)**2 + math.cos(p1)*math.cos(p2)*math.sin(dl/2)**2
    return 2*r*math.asin(math.sqrt(h))
expected_disp = hav(start_pt, end_pt)
tracked_disp = hav(start_pt, (last[0], last[1])) if last else None
first_to_last = hav((first[0], first[1]) if first else None, (last[0], last[1]) if last else None)
m = re.search(r"Error \(last\):.*?3D ([0-9.]+) m", text)
err3d = float(m.group(1)) if m else None
m_med = re.search(r"Last-10% med:.*?3D ([0-9.]+) m", text)
med3d = float(m_med.group(1)) if m_med else None
ok = (
    rc == 0
    and tracked_disp is not None
    and expected_disp is not None
    and tracked_disp >= disp_min
    and abs(tracked_disp - expected_disp) <= tol
    and err3d is not None
    and err3d <= tol
)
print(json.dumps({
    "signal": sig,
    "pass": ok,
    "rc": rc,
    "tracked_disp_m": round(tracked_disp, 1) if tracked_disp is not None else None,
    "expected_disp_m": round(expected_disp, 1) if expected_disp is not None else None,
    "first_to_last_m": round(first_to_last, 1) if first_to_last is not None else None,
    "last_3d_m": err3d,
    "last10_med_3d_m": med3d,
}, ensure_ascii=False))
PY

  pass_flag=$(tail -1 "$RESULTS" | python3 -c 'import json,sys; print("PASS" if json.load(sys.stdin).get("pass") else "FAIL")')
  echo "$sig: $pass_flag"
  [ "$pass_flag" = "PASS" ] || overall=1
  rm -f "$dir/rf.iq"
done <<< "$TABLE"

echo "results: $RESULTS"
exit $overall
