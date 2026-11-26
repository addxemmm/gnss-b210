#!/usr/bin/env bash
# GNSS data retention: report usage, then delete by policy.
#
#   ./scripts/cleanup.sh                 # preview only (safe)
#   ./scripts/cleanup.sh --apply         # execute the sweep
#   ./scripts/cleanup.sh --report        # usage report only
#   ./scripts/cleanup.sh --set keep_iq_newest=1   # temporary override
#
# The same policy is used by the web console (存储 / 清理) and by the
# background sweep started with the API service.
set -euo pipefail

ROOT="${GNSS_ROOT:-$HOME/workspace/gnss}"
APP="${GNSS_APP:-$ROOT/app}"
PY="$APP/backend/.venv/bin/python"

if [ ! -x "$PY" ]; then
  echo "missing $PY; run scripts/build.sh first" >&2
  exit 1
fi

cd "$APP/backend"
exec "$PY" -m app.services.cleanup "$@"