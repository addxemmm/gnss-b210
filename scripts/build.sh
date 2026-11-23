#!/usr/bin/env bash
# Build backend, frontend, Rust and C++ components.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

echo "== backend =="
cd backend
if [ ! -d .venv ]; then python3 -m venv .venv; fi
. .venv/bin/activate
pip install -q -e ".[dev]"
cd ..

echo "== web =="
cd web
if [ -f package-lock.json ]; then npm ci; else npm install; fi
npm run build
cd ..

echo "== rust =="
if command -v cargo >/dev/null 2>&1; then
  cargo build --release
else
  echo "cargo not found; skip rust"
fi

echo "== c++ =="
if command -v cmake >/dev/null 2>&1; then
  cmake -S cpp/gnss-tx -B cpp/build -G Ninja -DCMAKE_BUILD_TYPE=Release
  cmake --build cpp/build
else
  echo "cmake not found; skip c++"
fi

echo "build: OK"
