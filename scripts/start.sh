#!/usr/bin/env bash
set -euo pipefail
ROOT="${GNSS_ROOT:-$HOME/gnss-b210}"
exec "$ROOT/app/scripts/gnssctl.sh" start
