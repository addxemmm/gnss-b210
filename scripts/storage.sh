#!/usr/bin/env bash
# Storage layout maintenance for the GNSS data root.
#
#   ./scripts/storage.sh report              # usage report (read only)
#   ./scripts/storage.sh plan                # what a cleanup would remove
#   ./scripts/storage.sh apply               # run the retention policy
#   ./scripts/storage.sh migrate             # preview v1 -> v2 layout move
#   ./scripts/storage.sh migrate --apply     # perform the move (stop gnss-web)
#
# `migrate` only moves directories on the same filesystem; it never copies IQ
# payloads and never deletes data.
set -euo pipefail

ROOT="${GNSS_ROOT:-$HOME/workspace/gnss}"
APP="${GNSS_APP:-$ROOT/app}"
PY="${GNSS_PY:-$APP/backend/.venv/bin/python}"

if [ ! -x "$PY" ]; then
  echo "missing $PY; run scripts/build.sh first" >&2
  exit 1
fi

cmd="${1:-report}"
shift || true
cd "$APP/backend"

case "$cmd" in
  report)  exec "$PY" -m app.services.cleanup --report "$@" ;;
  plan)    exec "$PY" -m app.services.cleanup "$@" ;;
  apply)   exec "$PY" -m app.services.cleanup --apply "$@" ;;
  migrate) exec "$PY" -m app.services.storage_layout "$@" ;;
  *)
    echo "usage: $0 report|plan|apply|migrate [args]" >&2
    exit 2
    ;;
esac
