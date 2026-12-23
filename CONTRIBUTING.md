# 贡献指南

**简体中文** · [English](CONTRIBUTING.en.md)

感谢关注并为 **GNSS-B210** 贡献代码、文档或测试报告。提交 Pull Request 前请先阅读本指南以及 [`SECURITY.md`](SECURITY.md)。

## 1. 开发环境准备

| 组件 | 最低要求 | 说明 |
|---|---|---|
| Rust | stable（2021 edition） | `rustfmt`、`clippy` |
| C++ / SDR | GCC/Clang C++17、CMake ≥ 3.20、`libuhd-dev` | 可选 `libhackrf-dev`（`-DGNSS_TX_ENABLE_HACKRF=ON`） |
| Python | Python ≥ 3.12 | 后端使用 `backend/.venv` |
| Node.js | Node ≥ 20、npm | 前端位于 `web/` |
| 可选工具 | `gnss-sdr` | 用于 IQ 文件级离线定位验收 |

## 2. 贡献流程

1. Fork 本仓库并从 `main` 创建功能分支（例如 `feat/bds-b1c-decoder` 或 `fix/obs-wrap-tk`）。
2. 保持 PR 聚焦：**一个 PR 只解决一类问题或一项特性**。
3. 遵循 **Clean-Room** 原则：仅依据官方 ICD 与公开协议规范独立实现，禁止直接复制第三方 GPL/专有源码。
4. 保持文本文件使用 **LF (`\n`)** 换行。
5. 修改代码或行为后，同步更新对应的**中英双语文档**（`*.md` 与 `*.en.md` 分开维护）。

## 3. 提交前必须通过的门禁

在仓库根目录执行一键门禁：

```bash
./scripts/check_all.sh
```

也可以按层单独执行：

```bash
# Rust
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace

# C++
cmake -S cpp/gnss-tx -B cpp/build
cmake --build cpp/build -j$(nproc)
ctest --test-dir cpp/build --output-on-failure

# Python 后端与验证工具
backend/.venv/bin/python -m pytest backend/tests -q
python3 -m pytest python/tests -q
python3 python/render_progress.py --check

# Web 前端
npm --prefix web test -- --run
npm --prefix web run build
```

> 若修改了 [`docs/tracking/status.json`](docs/tracking/status.json)，必须运行 `python3 python/render_progress.py && python3 python/render_progress.py --check`，切勿手改自动生成的 `PROGRESS_TABLE.{html,md}`。

## 4. Commit 规范与禁止提交项

- 采用 **Conventional Commits**：`feat:`、`fix:`、`perf:`、`refactor:`、`docs:`、`test:`、`chore:`、`ci:`。
- **严禁提交**以下内容：
  - 原始 IQ / 临时产物 / 实验日志（`out/`、`logs/`、`*.iq`、`cal/*.json`）；
  - 私钥、Token、密码或本机私有环境配置（如 `.env`、本地 `AGENTS.md`）；
  - 任何未授权空口发射相关的默认放开配置（默认必须保持 `--dry-run`）。

## 5. 射频与硬件变更说明

涉及 `cpp/gnss-tx/`、`backend/app/services/safety.py` 或硬件验证的 PR，请在描述中明确说明：

- 是否进行了真实射频发射，及确认的物理链路（屏蔽箱 / ≥40 dB 衰减器 + DC Block）；
- 使用的 SDR 型号、采样率、MCR 与增益；
- 测试结束后是否确认 `NO_TX` 且无硬件配置破坏。
