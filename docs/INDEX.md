# GNSS-B210 文档总索引 (`docs/INDEX.md`)

> 任何新会话或自动化 Agent（如 Antigravity / OpenCode + DeepSeek / Claude Code / Codex）进入仓库前，先读 [AGENTS.md](../AGENTS.md)（若存在）与下方交接铁律，再按角色索引定位所需文档。

## 0. 任意 Agent 交接与收尾铁律（必读）

- **接手先看什么**：
  1. 看 [`tracking/PROGRESS_TABLE.html`](tracking/PROGRESS_TABLE.html)（或 [`tracking/PROGRESS_TABLE.md`](tracking/PROGRESS_TABLE.md)）顶部的 **「当前立即可执行的下一步（Next Up）」** 与 16 信号矩阵；
  2. 看 [`tracking/BACKLOG.md`](tracking/BACKLOG.md) 顶部的 **「Next Up」** 与对应里程碑任务卡（M2→M3→M4→M5→M6）。
- **收尾必做什么（未同步视为未完成）**：
  1. 若开过射频发射，确认停发且 `pgrep -a gnss-tx` 为空（`NO_TX`）；
  2. 实测数据记入 [`testing/EVIDENCE_LOG.md`](testing/EVIDENCE_LOG.md)；
  3. 更新 [`tracking/BACKLOG.md`](tracking/BACKLOG.md) 进度与 Next Up；
  4. 更新 [`tracking/status.json`](tracking/status.json)（信号状态、`milestones`、`changelog`、`next_up`、`git_baseline`）并执行 `python python/render_progress.py && python python/render_progress.py --check` 刷新 HTML/MD；
  5. 跑通对应单测，提交 `main` 并推送 `origin` 与 `deploy`。

## 1. 进度与可执行任务（唯一入口）

| 文档 | 用途 | 维护方式 |
|---|---|---|
| [`tracking/status.json`](tracking/status.json) | **唯一进度事实源（SSOT）**：16 信号状态、设备能力、M1–M6 状态、更新日志 | 手工/脚本修改 |
| [`tracking/PROGRESS_TABLE.html`](tracking/PROGRESS_TABLE.html) | 浏览器可视化总表（支持星座/接收机筛选） | `python python/render_progress.py` 自动生成 |
| [`tracking/PROGRESS_TABLE.md`](tracking/PROGRESS_TABLE.md) | 同内容 Markdown 镜像 | `python python/render_progress.py` 自动生成 |
| [`tracking/BACKLOG.md`](tracking/BACKLOG.md) | **可执行任务卡（M1–M6）**：含前置条件、目标文件、实现步骤、验证命令与 PASS 判据 | 按阶段更新状态 |

## 2. 技术手册与实现规范 (`handbook/`)

| 文档 | 内容范围 | 适合何时阅读 |
|---|---|---|
| [`handbook/ARCHITECTURE.md`](handbook/ARCHITECTURE.md) | 五层架构、Rust / C++ / FastAPI / React 模块清单、Storage v2、数据流 | 理解全局代码布局、改后端或前端 |
| [`handbook/SIGNAL_ENGINE_GUIDE.md`](handbook/SIGNAL_ENGINE_GUIDE.md) | **核心技术手册与排错心法**：时间基准、码调制、导航电文、实时分块流、新信号 6 步清单、接收机深坑库 | 改动 `crates/gnss-*`、调试接收机不定位 |
| [`handbook/SDR_ABSTRACTION.md`](handbook/SDR_ABSTRACTION.md) | C++ `SdrSink` / `UhdB210Sink` 接口、`/api/v1/devices`、6 款 SDR 能力矩阵、单台 B210 共 LO 铁律 | 改动 `cpp/gnss-tx` 或接入新 SDR 驱动 |
| [`handbook/HARDWARE_AND_SAFETY.md`](handbook/HARDWARE_AND_SAFETY.md) | B210 FPGA 红线、传导链路、Xiaomi Mi 10 ADB 规范、UB482 `COM5` 串口/授权/天线实测诊断 | 上电发射、排查 UB482 或手机收星异常 |
| [`handbook/OPS_STORAGE_API.md`](handbook/OPS_STORAGE_API.md) | 编译部署（`deploy main` / `doctor.sh`）、Storage v2 清理策略、REST/WS API 契约 | 服务器部署、API 联调、磁盘清理 |

## 3. 测试规范与实测证据 (`testing/`)

| 文档 | 内容范围 |
|---|---|
| [`testing/VALIDATION_SOP.md`](testing/VALIDATION_SOP.md) | GNSS-SDR 文件验证、Mi 10 `phone_validate.py`、UB482 串口/TCP 实测标准操作规程 |
| [`testing/EVIDENCE_LOG.md`](testing/EVIDENCE_LOG.md) | 2026-11-23 起全部已实测结果与抓包日志（含 600 s 路线、UB482 `COM5` 诊断原样输出） |

## 4. 历史归档与外部参考

- [`archive/`](archive/)：已合并/被取代的早期文档、开发日记与 v1 设计草案（保留查阅，不作为最新规范）。
- `../reference-icds/`（位于仓库上一级目录 `GNSS/reference-icds/`）：官方 ICD 与参考规范 PDF（`IS-GPS-200.pdf`、`rinex304.pdf` 等）。
