#!/usr/bin/env bash
# One-shot full-stack gate for the GNSS-B210 repo (M12-4).
#
#   scripts/check_all.sh              # everything
#   scripts/check_all.sh --skip-web   # skip npm test/build
#   scripts/check_all.sh --quick      # skip clippy and web (fast edit loop)
#
# Exit code 0 only when every selected stage passes.
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

SKIP_WEB=0
QUICK=0
for arg in "$@"; do
    case "$arg" in
        --skip-web) SKIP_WEB=1 ;;
        --quick) QUICK=1 ;;
        -h|--help)
            sed -n '2,9p' "$0"
            exit 0
            ;;
        *)
            echo "error: unknown option $arg" >&2
            exit 2
            ;;
    esac
done

RESULTS=()
FAILED=0

run() {
    local name="$1"
    shift
    echo
    echo "== $name"
    if "$@"; then
        RESULTS+=("PASS  $name")
    else
        RESULTS+=("FAIL  $name")
        FAILED=1
    fi
}

have() { command -v "$1" >/dev/null 2>&1; }

if have cargo; then
    run "rust fmt" cargo fmt --all -- --check
    if [ "$QUICK" -eq 0 ]; then
        run "rust clippy" cargo clippy --all-targets -- -D warnings
    fi
    run "rust test" cargo test
else
    echo "warning: cargo not found, skipping Rust gates" >&2
fi

if [ -d cpp/build ] && have ctest; then
    run "ctest" ctest --test-dir cpp/build --output-on-failure
else
    echo "warning: cpp/build missing or ctest unavailable, skipping CTest" >&2
fi

if [ -x backend/.venv/bin/pytest ]; then
    PYTEST_BIN="$ROOT/backend/.venv/bin/pytest"
elif have pytest; then
    PYTEST_BIN="$(command -v pytest)"
else
    PYTEST_BIN=""
fi

if [ -n "$PYTEST_BIN" ]; then
    export PYTEST_BIN
    run "backend pytest" bash -c 'cd backend && "$PYTEST_BIN" -q'
    run "python pytest" "$PYTEST_BIN" python/tests -q
else
    echo "warning: pytest not found, skipping Python test stages" >&2
fi
run "progress check" python python/render_progress.py --check

if [ "$SKIP_WEB" -eq 0 ] && [ "$QUICK" -eq 0 ]; then
    if have npm; then
        run "web vitest" npm --prefix web test -- --run
        run "web build" npm --prefix web run build
    else
        echo "warning: npm not found, skipping Web gates" >&2
    fi
fi

echo
echo "== summary"
for line in "${RESULTS[@]}"; do
    echo "  $line"
done
if [ "$FAILED" -ne 0 ]; then
    echo "check_all: FAILED"
    exit 1
fi
echo "check_all: OK (${#RESULTS[@]} stage(s))"
