# Contributing Guide

[简体中文](CONTRIBUTING.md) · **English**

Thank you for your interest in contributing to **GNSS-B210**! Please review this guide and [`SECURITY.en.md`](SECURITY.en.md) before opening a pull request.

## 1. Development Setup

| Component | Requirement | Notes |
|---|---|---|
| Rust | stable (2021 edition) | Include `rustfmt` and `clippy` |
| C++ / SDR | C++17 compiler, CMake ≥ 3.20, `libuhd-dev` | Optional `libhackrf-dev` (`-DGNSS_TX_ENABLE_HACKRF=ON`) |
| Python | Python ≥ 3.12 | Backend venv at `backend/.venv` |
| Node.js | Node ≥ 20, npm | Frontend lives under `web/` |
| Optional | `gnss-sdr` | Offline IQ file-level PVT verification |

## 2. Contribution Workflow

1. Fork the repository and create a focused branch from `main` (e.g., `feat/bds-b1c-decoder` or `fix/obs-wrap-tk`).
2. Keep pull requests focused: **one feature or fix per PR**.
3. Respect the **clean-room** boundary: implement from official ICDs and public specifications; do not copy third-party GPL or proprietary source code.
4. Keep all text files formatted with **LF (`\n`)** line endings.
5. Update both **Chinese and English documentation** (`*.md` and `*.en.md`, maintained as separate files) whenever behavior, CLI flags, APIs, or architecture change.

## 3. Required Quality Gate

Run the full-stack check script from the repository root:

```bash
./scripts/check_all.sh
```

Or run each layer individually:

```bash
# Rust
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace

# C++
cmake -S cpp/gnss-tx -B cpp/build
cmake --build cpp/build -j$(nproc)
ctest --test-dir cpp/build --output-on-failure

# Python backend & tooling
backend/.venv/bin/python -m pytest backend/tests -q
python3 -m pytest python/tests -q
python3 python/render_progress.py --check

# Web console
npm --prefix web test -- --run
npm --prefix web run build
```

> Whenever you edit [`docs/tracking/status.json`](docs/tracking/status.json), run `python3 python/render_progress.py && python3 python/render_progress.py --check`. Never edit the auto-generated `PROGRESS_TABLE.{html,md}` files manually.

## 4. Commit Style & Restricted Files

- Use **Conventional Commits**: `feat:`, `fix:`, `perf:`, `refactor:`, `docs:`, `test:`, `chore:`, `ci:`.
- **Do not commit**:
  - Large IQ captures, scratch artifacts, or runtime logs (`out/`, `logs/`, `*.iq`, `cal/*.json`);
  - Secrets, tokens, passwords, or local-only configs (`.env`, local `AGENTS.md`);
  - Changes that bypass `--dry-run` or `GNSS_ALLOW_TX=1` safety gates.

## 5. RF & Hardware PR Notes

If your PR touches `cpp/gnss-tx/`, `backend/app/services/safety.py`, or hardware test scripts, please include:

- Whether any real RF transmission was performed and confirmation of the shielded/conducted setup (≥40 dB attenuator + DC Block);
- SDR hardware, sample rate, MCR, and gain used;
- Confirmation that TX stopped cleanly (`NO_TX`) and receiver/SDR firmware stayed untouched.
