#!/usr/bin/env bash
set -euo pipefail
ROOT="${GNSS_ROOT:-$HOME/workspace/gnss}"
exec "$ROOT/app/scripts/gnssctl.sh" start
