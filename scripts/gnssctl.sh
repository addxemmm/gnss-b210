#!/usr/bin/env bash
# Start/stop/restart the web console. Uses systemd when installed, otherwise
# falls back to a PID file + nohup (for development).
set -euo pipefail
ROOT="${GNSS_ROOT:-$HOME/workspace/gnss}"
APP="${GNSS_APP:-$ROOT/app}"
PIDFILE="$ROOT/logs/web.pid"
LOG="$ROOT/logs/web.log"
UNIT="gnss-web"

have_systemd() {
  local count
  count=$(systemctl list-unit-files --no-pager 2>/dev/null | grep -c "^${UNIT}\.service" || true)
  [ "${count:-0}" -gt 0 ]
}

start_fallback() {
  mkdir -p "$ROOT/logs"
  if [ -f "$PIDFILE" ] && kill -0 "$(cat "$PIDFILE")" 2>/dev/null; then
    echo "already running pid $(cat "$PIDFILE")"; return 0
  fi
  cd "$APP/backend"
  nohup .venv/bin/uvicorn app.main:app --host 127.0.0.1 --port 8080 \
    >"$LOG" 2>&1 &
  echo $! >"$PIDFILE"
  echo "started pid $(cat "$PIDFILE"), log $LOG"
}

stop_fallback() {
  if [ -f "$PIDFILE" ] && kill -0 "$(cat "$PIDFILE")" 2>/dev/null; then
    kill "$(cat "$PIDFILE")" || true
    sleep 1
    kill -9 "$(cat "$PIDFILE")" 2>/dev/null || true
    rm -f "$PIDFILE"
    echo "stopped"
  else
    echo "not running"
  fi
}

cmd="${1:-status}"
case "$cmd" in
  start)
    if have_systemd; then sudo systemctl start "$UNIT"; else start_fallback; fi ;;
  stop)
    if have_systemd; then sudo systemctl stop "$UNIT"; else stop_fallback; fi ;;
  restart)
    if have_systemd; then sudo systemctl restart "$UNIT"; else stop_fallback; start_fallback; fi ;;
  status)
    if have_systemd; then systemctl --no-pager status "$UNIT" || true
    elif [ -f "$PIDFILE" ]; then echo "pid $(cat "$PIDFILE")"
    else echo "not running"; fi ;;
  logs)
    if have_systemd; then journalctl -u "$UNIT" -n 200 -f; else tail -n 200 -f "$LOG"; fi ;;
  doctor)
    exec "$ROOT/app/scripts/doctor.sh" ;;
  *)
    echo "usage: $0 start|stop|restart|status|logs|doctor"; exit 2 ;;
esac
