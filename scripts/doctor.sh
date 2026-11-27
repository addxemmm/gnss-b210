#!/usr/bin/env bash
# Preflight checks for the GNSS-B210 host. No RF is transmitted.
set -uo pipefail

ROOT="${GNSS_ROOT:-$HOME/workspace/gnss}"
FPGA="/usr/share/uhd/images/usrp_b210_fpga.bin"
EXPECT="f8a3511c7a2a5d13ed07a494b49c874e"
SERIAL="${GNSS_DEVICE_SERIAL:-2548123}"
FAIL=0

ok()   { printf '  [ OK ] %s\n' "$*"; }
warn() { printf '  [WARN] %s\n' "$*"; }
bad()  { printf '  [FAIL] %s\n' "$*"; FAIL=1; }

echo "== GNSS-B210 doctor =="
echo "root: $ROOT"

echo "-- FPGA"
if [ -f "$FPGA" ]; then
  actual=$(md5sum "$FPGA" | awk '{print $1}')
  if [ "$actual" = "$EXPECT" ]; then ok "FPGA md5 $actual"; else bad "FPGA md5 $actual != $EXPECT"; fi
else
  bad "missing $FPGA"
fi
backup="$ROOT/fpga/usrp_b210_fpga.blackSDR.bin"
if [ -f "$backup" ]; then
  bmd5=$(md5sum "$backup" | awk '{print $1}')
  if [ "$bmd5" = "$EXPECT" ]; then ok "backup md5 $bmd5"; else bad "backup md5 $bmd5"; fi
else
  warn "no FPGA backup at $backup"
fi

echo "-- UHD / device"
if command -v uhd_find_devices >/dev/null 2>&1; then
  out=$(uhd_find_devices 2>&1 || true)
  if echo "$out" | grep -q "$SERIAL"; then ok "device $SERIAL found"; else bad "device $SERIAL not found"; fi
  ver=$(echo "$out" | grep -o 'UHD_[0-9.]*' | head -1 || true)
  [ -n "$ver" ] && ok "UHD $ver" || warn "UHD version unknown"
else
  bad "uhd_find_devices not installed"
fi

echo "-- USB"
if command -v lsusb >/dev/null 2>&1; then
  if lsusb -t 2>/dev/null | grep -q '5000M'; then ok "USB SuperSpeed"; else warn "USB not 5000M"; fi
else
  warn "lsusb not available"
fi

echo "-- clock"
if command -v uhd_usrp_probe >/dev/null 2>&1; then
  probe=$(uhd_usrp_probe --args "serial=$SERIAL" 2>&1 | head -40 || true)
  if echo "$probe" | grep -qi 'No GPSDO found'; then warn "no GPSDO (internal clock)"; fi
else
  warn "uhd_usrp_probe not installed"
fi

echo "-- disk / ports"
free_gb=$(df -BG --output=avail / | tail -1 | tr -dc '0-9')
if [ "${free_gb:-0}" -ge 20 ]; then ok "disk ${free_gb}G free"; else bad "disk ${free_gb}G free (<20G)"; fi
if [ "$(ss -ltn 2>/dev/null | grep -c ':8080 ')" -gt 0 ]; then
  if systemctl is-active --quiet gnss-web 2>/dev/null; then
    ok "port 8080 owned by gnss-web"
  else
    warn "port 8080 already in use (not gnss-web)"
  fi
else
  ok "port 8080 free"
fi

echo "-- toolchain"
for c in python3 node npm git; do
  if command -v "$c" >/dev/null 2>&1; then ok "$c $($c --version 2>/dev/null | head -1)"; else warn "$c missing"; fi
done
command -v cargo >/dev/null 2>&1 && ok "cargo $(cargo --version)" || warn "cargo missing (Rust stage)"

echo "-- ephemeris"
if find "$ROOT/library/ephemeris" -type f 2>/dev/null | grep -q .; then
  ok "ephemeris files present (v2: library/ephemeris)"
elif find "$ROOT/data/eph" -type f 2>/dev/null | grep -q .; then
  ok "ephemeris files present (v1: data/eph)"
else
  warn "no ephemeris files in $ROOT/library/ephemeris (or $ROOT/data/eph)"
fi

echo
if [ "$FAIL" -eq 0 ]; then echo "doctor: OK"; else echo "doctor: FAILED"; fi
exit "$FAIL"
