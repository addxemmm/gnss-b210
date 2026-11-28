# CLAUDE.md — GNSS-B210 Agent 入口 (`gnss-b210/`)

进入本仓库后，请先阅读以下规范与状态入口：

1. 若当前工作区存在本地 [`AGENTS.md`](AGENTS.md)（不入库），优先一并阅读以获取本机硬件与环境细则。
2. 必读入库通用协作与文档同步规范：[`docs/AGENT_GUIDE.md`](docs/AGENT_GUIDE.md)。
3. 查看实时进度与可执行任务卡：[`docs/tracking/PROGRESS_TABLE.html`](docs/tracking/PROGRESS_TABLE.html) · [`docs/tracking/BACKLOG.md`](docs/tracking/BACKLOG.md)。

## 强制要求（Done-Means-Documented & Synced）

- **开发/测试收尾必同步文档与进度**：完成任何代码改动、问题修复或接收机验证后，必须按 [`docs/AGENT_GUIDE.md`](docs/AGENT_GUIDE.md) 的「改动 → 必同步文档映射表」更新对应的 `docs/handbook/*.md` / `docs/testing/*.md` / `docs/INDEX.md`，同步 [`docs/tracking/BACKLOG.md`](docs/tracking/BACKLOG.md) 与 [`docs/tracking/status.json`](docs/tracking/status.json)，并运行 `python python/render_progress.py && python python/render_progress.py --check` 刷新 `PROGRESS_TABLE.{html,md}`。最终回复必须附上本次同步更新的文档与进度清单。
- **硬件安全红线**：严禁覆盖 BlackSDR B210 FPGA 镜像（MD5 `f8a3511c7a2a5d13ed07a494b49c874e`）或执行 `uhd_images_downloader`；严禁未授权真发或无衰减 TX→RX 回环；发射测试后必须停发并确认 `pgrep -a gnss-tx` 为空（`NO_TX`）；UB482 严禁执行 `freset` 或随意 `saveconfig`。
