# GNSS-B210 文档总索引 (`docs/INDEX.md`)

> 任何人类开发者或自动化 Agent（Antigravity / OpenCode + DeepSeek / Claude Code / Codex）进入仓库前，请先阅读本索引，按角色或任务在 30 秒内定位目标文档。

## 0. 任意 Agent 交接与收尾铁律（Done-Means-Documented & Synced）

- **完整入库协作规范**：[`AGENT_GUIDE.md`](AGENT_GUIDE.md)（包含完整的「改动 → 必同步/补全文档映射表」与 6 项交卷前自检门禁，跨所有工具与克隆环境生效）。
- **接手先看什么**：
  1. 先看工作区本地规则 [`../AGENTS.md`](../AGENTS.md)（若存在；不入库文件）与 [`AGENT_GUIDE.md`](AGENT_GUIDE.md)；
  2. 看可视化总表 [`tracking/PROGRESS_TABLE.html`](tracking/PROGRESS_TABLE.html)（或 [`tracking/PROGRESS_TABLE.md`](tracking/PROGRESS_TABLE.md)）顶部的 **「Next Up」** 与 16 信号矩阵；
  3. 再看可执行任务书 [`tracking/BACKLOG.md`](tracking/BACKLOG.md) 与深化演进总计划 [`tracking/WAVE14_17_ROADMAP.md`](tracking/WAVE14_17_ROADMAP.md)（Wave 13 已收口于 `e86b855`，当前主线：**Wave 14–17 `M14 → M15 → M16 → M17 → M6`**）。
- **收尾必做什么（未补文档与同步进度视为未完成）**：
  1. 若开过射频发射，先 `POST /api/v1/quick/stop` 并确认 `pgrep -a gnss-tx` 为空（`NO_TX`）；
  2. **补全受影响的技术文档**：对照 [`AGENT_GUIDE.md`](AGENT_GUIDE.md) 的映射表更新对应的 `handbook/*.md`、`testing/VALIDATION_SOP.md`、`presets/README.md` 与 `docs/INDEX.md`，并将实测数字、underflows 与根因写入 [`testing/EVIDENCE_LOG.md`](testing/EVIDENCE_LOG.md)；
  3. 更新 [`tracking/BACKLOG.md`](tracking/BACKLOG.md) 任务卡状态、实测结果与顶部 **Next Up**（本地有 `AGENTS.md` 时同步其基线）；
  4. 更新 [`tracking/status.json`](tracking/status.json)（信号、`test_counts`、`milestones`、`changelog`、`next_up`、`git_baseline`），执行 `python python/render_progress.py && python python/render_progress.py --check` 刷新 HTML/MD；
  5. 跑通对应测试后按 Conventional Commits 提交 `main` 并推送 `origin` 与 `deploy`，回复中列出同步的文档清单。

## 1. 按角色 / 场景的 30 秒阅读路径

| 你想做什么 | 首读文档 | 接着读 |
|---|---|---|
| **AI Agent 首次接手 / 收尾文档同步规范** | [`AGENT_GUIDE.md`](AGENT_GUIDE.md) · [`../AGENTS.md`](../AGENTS.md)（若存在） | [`tracking/BACKLOG.md`](tracking/BACKLOG.md) |
| **第一次接手项目 / 查进度** | [`../README.md`](../README.md) · [`tracking/PROGRESS_TABLE.html`](tracking/PROGRESS_TABLE.html) | [`tracking/BACKLOG.md`](tracking/BACKLOG.md) |
| **直接开始做下一步任务** | [`tracking/BACKLOG.md`](tracking/BACKLOG.md)（看顶部 Next Up 与对应卡片） | [`testing/EVIDENCE_LOG.md`](testing/EVIDENCE_LOG.md)（防重复踩坑） |
| **修改 Rust 信号 / 电文 / 调制** | [`handbook/SIGNAL_ENGINE_GUIDE.md`](handbook/SIGNAL_ENGINE_GUIDE.md) | [`handbook/ARCHITECTURE.md`](handbook/ARCHITECTURE.md) |
| **跑 Mi 10 / UB482 / GNSS-SDR 验证** | [`testing/VALIDATION_SOP.md`](testing/VALIDATION_SOP.md) | [`handbook/HARDWARE_AND_SAFETY.md`](handbook/HARDWARE_AND_SAFETY.md) |
| **改后端控制面 / API / 部署** | [`handbook/OPS_STORAGE_API.md`](handbook/OPS_STORAGE_API.md) | [`handbook/ARCHITECTURE.md`](handbook/ARCHITECTURE.md) |
| **接入第二个非 UHD SDR 驱动** | [`handbook/SDR_ABSTRACTION.md`](handbook/SDR_ABSTRACTION.md) | [`handbook/HARDWARE_AND_SAFETY.md`](handbook/HARDWARE_AND_SAFETY.md) |

## 2. 活跃文档清单（Active Docs，4 层结构）

### 2.0 通用协作规范（根目录）
| 文档 | 用途 | 维护方式 |
|---|---|---|
| [`AGENT_GUIDE.md`](AGENT_GUIDE.md) | **入库通用 AI Agent 协作指南**：改动→文档映射表、收尾 5 步、6 项自检门禁与红线 | 随工程流程演进同步更新 |

### 2.1 进度与可执行任务 (`tracking/`)
| 文档 | 用途 | 维护方式 |
|---|---|---|
| [`tracking/status.json`](tracking/status.json) | **唯一进度事实源（SSOT）**：16 信号状态、设备能力、M1–M13、`next_up`、日志 | 脚本/手工按规约修改 |
| [`tracking/PROGRESS_TABLE.html`](tracking/PROGRESS_TABLE.html) | 浏览器可视化总表（含 Next Up、进度条、筛选与搜索） | `python python/render_progress.py` 自动生成（勿手改） |
| [`tracking/PROGRESS_TABLE.md`](tracking/PROGRESS_TABLE.md) | 同内容 Markdown 镜像 | `python python/render_progress.py` 自动生成（勿手改） |
| [`tracking/BACKLOG.md`](tracking/BACKLOG.md) | **模型可直接执行的任务卡（`M14-1 / M14-2 / M14-3 / M15–M17 / M6`）**：含精确文件、命令、门禁与止损规则 | 按任务完成情况同步 |
| [`tracking/WAVE14_17_ROADMAP.md`](tracking/WAVE14_17_ROADMAP.md) | **Wave 14–17 深化演进总计划与完整任务书**：涵盖合成提速、物理损伤、Mi 10 1.3.0 / UB482 原始观测与 Web 工作台 | 按波次推进同步 |

### 2.2 技术手册与工程规范 (`handbook/`)
| 文档 | 内容范围 |
|---|---|
| [`handbook/ARCHITECTURE.md`](handbook/ARCHITECTURE.md) | 工作区 4 目录分工、5 层软件架构、Rust/C++/FastAPI/React 模块清单 |
| [`handbook/SIGNAL_ENGINE_GUIDE.md`](handbook/SIGNAL_ENGINE_GUIDE.md) | **核心算法手册**：时间基准、伪距符号、调制 MCR、电文踩坑、`/dev/shm` 流式与新信号 6 步清单 |
| [`handbook/SDR_ABSTRACTION.md`](handbook/SDR_ABSTRACTION.md) | C++ `SdrSink` / `UhdB210Sink` 接口、`/api/v1/devices` 契约、6 款 SDR 能力矩阵与单 B210 共 LO 铁律 |
| [`handbook/HARDWARE_AND_SAFETY.md`](handbook/HARDWARE_AND_SAFETY.md) | B210 FPGA MD5 红线、射频传导与衰减要求、Mi 10 ADB 规范、UB482 `COM5` 实测档案 |
| [`handbook/OPS_STORAGE_API.md`](handbook/OPS_STORAGE_API.md) | `origin`/`deploy` 部署、Storage v2 目录结构与保护规则、REST/WS API 清单 |

### 2.3 测试标准与证据归档 (`testing/`)
| 文档 | 内容范围 |
|---|---|
| [`testing/VALIDATION_SOP.md`](testing/VALIDATION_SOP.md) | GNSS-SDR、`phone_validate.py` / `receiver_probe.py`（Mi 10 + UB482 `COM5`/TCP）操作规程 |
| [`testing/EVIDENCE_LOG.md`](testing/EVIDENCE_LOG.md) | 2026-11-23 起全量实测数据、2026-11-28 Wave 1/2 屏蔽箱日志结论与故障根因 |

## 3. 历史归档与外部参考（只读，不作最新规范）

- [`archive/`](archive/)：已合并/取代的早期 `docs/*.md` 与 `pre-v1/` 设计草稿（保留查阅历史上下文，不要按过时内容修改代码）。
- `../../gnsscope/`：Mi 10 Android 测试端 GNSScope 1.2.0 仓库。
- `../../ub482/`：UB482 串口辅助脚本及 `UB482_User_Manual_CH_R41.pdf`。
- `../../reference-icds/`：官方 ICD 与参考设计 PDF（`IS-GPS-200.pdf`、`rinex304.pdf`、`SignalSim` 规范等）。
