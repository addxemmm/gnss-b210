#!/usr/bin/env bash
# Install the GNSS-B210 web console as a systemd service.
# Run as root: sudo bash deploy/install.sh
set -euo pipefail

if [ "${EUID}" -ne 0 ]; then
  echo "run as root: sudo bash $0"
  exit 1
fi

ROOT="${GNSS_ROOT:-/home/emba/workspace/gnss}"
USER_NAME="${GNSS_USER:-emba}"
UNIT_SRC="$ROOT/app/deploy/systemd/gnss-web.service"
UNIT_DST="/etc/systemd/system/gnss-web.service"
SUDOERS="/etc/sudoers.d/gnssctl"

if [ ! -f "$UNIT_SRC" ]; then
  echo "missing $UNIT_SRC"; exit 1
fi
if [ ! -x "$ROOT/app/backend/.venv/bin/uvicorn" ]; then
  echo "missing uvicorn in $ROOT/app/backend/.venv; run scripts/build.sh first"
  exit 1
fi

install -m 644 "$UNIT_SRC" "$UNIT_DST"

cat >"$SUDOERS" <<EOF
$USER_NAME ALL=(root) NOPASSWD: /usr/bin/systemctl start gnss-web, /usr/bin/systemctl stop gnss-web, /usr/bin/systemctl restart gnss-web, /usr/bin/systemctl status gnss-web, /usr/bin/systemctl is-active gnss-web, /usr/bin/journalctl -u gnss-web
EOF
chmod 440 "$SUDOERS"
visudo -cf "$SUDOERS"

systemctl daemon-reload
systemctl enable --now gnss-web
systemctl --no-pager --full status gnss-web || true
