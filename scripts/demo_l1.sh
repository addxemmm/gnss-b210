#!/usr/bin/env bash
# First end-to-end demo: generate GPS L1 C/A IQ with our Rust core and verify it.
# No RF transmission.
set -euo pipefail

ROOT="${GNSS_ROOT:-$HOME/workspace/gnss}"
APP="$ROOT/app"
OUT="${1:-$ROOT/data/out/demo_l1}"
RINEX="${2:-}"

if [ -z "$RINEX" ]; then
  RINEX=$(find "$ROOT/data/eph" -type f \( -name '*.n' -o -name '*.rnx' -o -name 'nav.*' \) | head -1 || true)
fi
if [ -z "$RINEX" ] || [ ! -f "$RINEX" ]; then
  echo "no RINEX found; upload one in the web UI or pass it as arg2" >&2
  exit 1
fi

BIN="$APP/target/release/gnss-sim"
if [ ! -x "$BIN" ]; then
  echo "gnss-sim not built; run: cd $APP && cargo build --release" >&2
  exit 1
fi

mkdir -p "$OUT"
echo "rinex: $RINEX"
echo "out:   $OUT"

"$BIN" \
  --rinex "$RINEX" \
  --start "2022-01-01T00:00:00Z" \
  --duration 30 \
  --fs 5000000 \
  --freq 1575420000 \
  --out "$OUT" \
  --lat 31.2304 --lon 121.4737 --alt 10 \
  --cn0 45 --elev-mask 5

ls -lh "$OUT"
echo "--- verify PRN 15 ---"
python3 "$APP/python/verify_l1.py" "$OUT/rf.iq" --fs 5000000 --prn 15 --blocks 20 || true
