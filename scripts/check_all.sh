#!/usr/bin/env bash
# One-shot full-stack gate for the GNSS-B210 repo (M12-4, hardened in M13-4).
#
#   scripts/check_all.sh                      # everything
#   scripts/check_all.sh --skip-web           # skip npm test/build
#   scripts/check_all.sh --quick              # skip clippy and web (fast edit loop)
#   scripts/check_all.sh --log path/to.log    # mirror stdout/stderr to a log file
#
# Exit codes: 0 every selected stage passed, 1 a stage failed, 2 invalid usage.
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

SKIP_WEB=0
QUICK=0
LOG_FILE=""
while [ "$#" -gt 0 ]; do
    case "$1" in
        --skip-web)
            SKIP_WEB=1
            shift
            ;;
        --quick)
            QUICK=1
            shift
            ;;
        --log)
            if [ "$#" -lt 2 ] || [ -z "$2" ] || [ "${2#-}" != "$2" ]; then
                echo "error: --log requires a file path" >&2
                exit 2
            fi
            LOG_FILE="$2"
            shift 2
            ;;
        --log=*)
            LOG_FILE="${1#--log=}"
            if [ -z "$LOG_FILE" ]; then
                echo "error: --log requires a file path" >&2
                exit 2
            fi
            shift
            ;;
        -h|--help)
            sed -n '2,9p' "$0"
            exit 0
            ;;
        *)
            echo "error: unknown option $1" >&2
            exit 2
            ;;
    esac
done

have() { command -v "$1" >/dev/null 2>&1; }

detect_python() {
    local candidate
    for candidate in backend/.venv/bin/python backend/.venv/Scripts/python.exe python3 python; do
        case "$candidate" in
            python3|python)
                if have "$candidate" && "$candidate" -c "import sys" >/dev/null 2>&1; then
                    command -v "$candidate"
                    return 0
                fi
                ;;
            *)
                if [ -x "$ROOT/$candidate" ] && "$ROOT/$candidate" -c "import sys" >/dev/null 2>&1; then
                    echo "$ROOT/$candidate"
                    return 0
                fi
                ;;
        esac
    done
    return 1
}

run_main() {
    local PYTHON_BIN BACKEND_PY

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

    PYTHON_BIN="$(detect_python)" || PYTHON_BIN=""

    # Backend tests need the app dependencies; only the venv interpreter (or a
    # system Python that can already import fastapi + pytest) may run them.
    BACKEND_PY=""
    for candidate in backend/.venv/bin/python backend/.venv/Scripts/python.exe; do
        if [ -x "$ROOT/$candidate" ]; then
            BACKEND_PY="$ROOT/$candidate"
            break
        fi
    done
    if [ -z "$BACKEND_PY" ]; then
        BACKEND_PY="$PYTHON_BIN"
    fi

    if [ -n "$BACKEND_PY" ] && "$BACKEND_PY" -c "import fastapi, pytest" >/dev/null 2>&1; then
        export BACKEND_PY
        run "backend pytest" bash -c 'cd backend && "$BACKEND_PY" -m pytest -q'
    else
        echo "warning: fastapi unavailable, skipping backend pytest" >&2
    fi

    if [ -n "$PYTHON_BIN" ]; then
        run "python pytest" "$PYTHON_BIN" -m pytest python/tests -q
        run "progress check" "$PYTHON_BIN" python/render_progress.py --check
    else
        echo "error: no Python interpreter found (looked for backend/.venv, python3, python)" >&2
        RESULTS+=("FAIL  python interpreter")
        FAILED=1
    fi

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
        return 1
    fi
    echo "check_all: OK (${#RESULTS[@]} stage(s))"
    return 0
}

if [ -n "$LOG_FILE" ]; then
    mkdir -p "$(dirname "$LOG_FILE")" || {
        echo "error: cannot create log directory for $LOG_FILE" >&2
        exit 2
    }
    # tee mirrors both streams without masking the gate's own exit status.
    run_main 2>&1 | tee "$LOG_FILE"
    exit "${PIPESTATUS[0]}"
fi

run_main
exit $?
