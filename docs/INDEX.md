# GNSS-B210 文档总索引 (`docs/INDEX.md`)

**简体中文** · [English](INDEX.en.md)

> 任何人类开发者或自动化 Agent（Antigravity / OpenCode + DeepSeek / Claude Code / Codex）进入仓库前，请先阅读本索引，按角色或任务在 30 秒内定位目标文档。

## 0. 任意 Agent 交接与收尾铁律（Done-Means-Documented & Synced）

- **完整入库协作规范**：[`AGENT_GUIDE.md`](AGENT_GUIDE.md)（包含完整的「改动 → 必同步/补全文档映射表」与 6 项交卷前自检门禁，跨所有工具与克隆环境生效）。
- **接手先看什么**：
  1. 先看工作区本地规则 [`../AGENTS.md`](../AGENTS.md)（若存在；不入库文件）与 [`AGENT_GUIDE.md`](AGENT_GUIDE.md)；
  2. 看可视化总表 [`tracking/PROGRESS_TABLE.html`](tracking/PROGRESS_TABLE.html)（或 [`tracking/PROGRESS_TABLE.md`](tracking/PROGRESS_TABLE.md)）顶部的 **「Next Up」** 与 16 信号矩阵；
  3. 再看可执行任务书 [`tracking/BACKLOG.md`](tracking/BACKLOG.md) 与深化演进总计划 [`tracking/WAVE14_17_ROADMAP.md`](tracking/WAVE14_17_ROADMAP.md)（Wave 19–20 已归档，当前重点：排查 Mi 10 GNSScope 1.3.1 0-fix/0-measurement 与 `obs_quality.py` 跨周 `_wrap_tk`，以及远期 **`M6`**）。
- **收尾必做什么（未补文档与同步进度视为未完成）**：
  1. 若开过射频发射，先 `POST /api/v1/quick/stop` 并确认 `pgrep -a gnss-tx` 为空（`NO_TX`）；
  2. **补全受影响的技术文档**：对照 [`AGENT_GUIDE.md`](AGENT_GUIDE.md) 的映射表更新对应的 `handbook/*.md`、`testing/VALIDATION_SOP.md`、`presets/README.md` 与 `docs/INDEX.md`（并同步英文版 `*.en.md`），将实测数字、underflows 与根因写入 [`testing/EVIDENCE_LOG.md`](testing/EVIDENCE_LOG.md)；
  3. 更新 [`tracking/BACKLOG.md`](tracking/BACKLOG.md) 任务卡状态、实测结果与顶部 **Next Up**（本地有 `AGENTS.md` 时同步其基线）；
  4. 更新 [`tracking/status.json`](tracking/status.json)（信号、`test_counts`、`milestones`、`changelog`、`next_up`、`git_baseline`），执行 `python python/render_progress.py && python python/render_progress.py --check` 刷新 HTML/MD；
  5. 跑通对应测试后按 Conventional Commits 提交 `main` 并推送 `origin` 与 `deploy`，回复中列出同步的文档清单。

## 1. 按角色 / 场景的 30 秒阅读路径

| 你想做什么 | 首读文档 | 接着读 |
|---|---|---|
| **首次上手 / 安装构建 / CLI 与控制台** | [`../README.md`](../README.md) · [`USAGE.md`](USAGE.md) | [`handbook/ARCHITECTURE.md`](handbook/ARCHITECTURE.md) |
| **AI Agent 首次接手 / 收尾文档同步规范** | [`AGENT_GUIDE.md`](AGENT_GUIDE.md) · [`../AGENTS.md`](../AGENTS.md)（若存在） | [`tracking/BACKLOG.md`](tracking/BACKLOG.md) |
| **查进度与最新实测结论** | [`tracking/PROGRESS_TABLE.html`](tracking/PROGRESS_TABLE.html) | [`testing/EVIDENCE_LOG.md`](testing/EVIDENCE_LOG.md) |
| **修改 Rust 信号 / 电文 / 调制** | [`handbook/SIGNAL_ENGINE_GUIDE.md`](handbook/SIGNAL_ENGINE_GUIDE.md) | [`handbook/ARCHITECTURE.md`](handbook/ARCHITECTURE.md) |
| **跑 Mi 10 / UB482 / GNSS-SDR 验证** | [`testing/VALIDATION_SOP.md`](testing/VALIDATION_SOP.md) | [`handbook/HARDWARE_AND_SAFETY.md`](handbook/HARDWARE_AND_SAFETY.md) |
| **改后端控制面 / API / 部署** | [`handbook/OPS_STORAGE_API.md`](handbook/OPS_STORAGE_API.md) | [`handbook/ARCHITECTURE.md`](handbook/ARCHITECTURE.md) |
| **接入第二个非 UHD SDR 驱动** | [`handbook/SDR_ABSTRACTION.md`](handbook/SDR_ABSTRACTION.md) | [`handbook/HARDWARE_AND_SAFETY.md`](handbook/HARDWARE_AND_SAFETY.md) |
| **开源贡献 / 安全政策 / 变更日志** | [`../CONTRIBUTING.md`](../CONTRIBUTING.md) · [`../SECURITY.md`](../SECURITY.md) | [`../CHANGELOG.md`](../CHANGELOG.md) |

## 2. 活跃文档清单（Active Docs，中英双语独立文件）

### 2.0 入口、使用指南与协作规范
| 文档（简体中文） | 英文版（English） | 用途 |
|---|---|---|
| [`../README.md`](../README.md) | [`../README.en.md`](../README.en.md) | 仓库首页、架构图、16 信号摘要与快速开始 |
| [`USAGE.md`](USAGE.md) | [`USAGE.en.md`](USAGE.en.md) | 安装构建、`gnss-sim`/`gnss-tx` CLI、轨迹、控制台与校验 |
| [`../CONTRIBUTING.md`](../CONTRIBUTING.md) | [`../CONTRIBUTING.en.md`](../CONTRIBUTING.en.md) | 开发环境、测试门禁、Commit 与 PR 规范 |
| [`../SECURITY.md`](../SECURITY.md) | [`../SECURITY.en.md`](../SECURITY.en.md) | 法规合规、射频安全、硬件保护与漏洞报告 |
| [`../CHANGELOG.md`](../CHANGELOG.md) | [`../CHANGELOG.en.md`](../CHANGELOG.en.md) | Wave 1–20 里程碑与版本变更日志 |
| [`AGENT_GUIDE.md`](AGENT_GUIDE.md) | — | **入库通用 AI Agent 协作指南**：改动→文档映射表、收尾 5 步与自检门禁 |

### 2.1 进度与可执行任务 (`tracking/`)
| 文档 | 用途 | 维护方式 |
|---|---|---|
| [`tracking/status.json`](tracking/status.json) | **唯一进度事实源（SSOT）**：16 信号状态、设备能力、M1–M17、`next_up`、日志 | 脚本/手工按规约修改 |
| [`tracking/PROGRESS_TABLE.html`](tracking/PROGRESS_TABLE.html) | 浏览器可视化总表（含 Next Up、进度条、筛选与搜索） | `python python/render_progress.py` 自动生成（勿手改） |
| [`tracking/PROGRESS_TABLE.md`](tracking/PROGRESS_TABLE.md) | 同内容 Markdown 镜像 | `python python/render_progress.py` 自动生成（勿手改） |
| [`tracking/BACKLOG.md`](tracking/BACKLOG.md) | **模型可直接执行的任务卡**：含精确文件、命令、门禁与止损规则 | 按任务完成情况同步 |
| [`tracking/WAVE14_17_ROADMAP.md`](tracking/WAVE14_17_ROADMAP.md) | **Wave 14–17 深化演进总计划与完整任务书** | 按波次推进同步 |

### 2.2 技术手册与工程规范 (`handbook/`)
| 中文手册 | 英文手册 | 内容范围 |
|---|---|---|
| [`handbook/ARCHITECTURE.md`](handbook/ARCHITECTURE.md) | [`handbook/ARCHITECTURE.en.md`](handbook/ARCHITECTURE.en.md) | 5 层软件架构、Mermaid 图、Rust/C++/FastAPI/React 模块清单 |
| [`handbook/SIGNAL_ENGINE_GUIDE.md`](handbook/SIGNAL_ENGINE_GUIDE.md) | [`handbook/SIGNAL_ENGINE_GUIDE.en.md`](handbook/SIGNAL_ENGINE_GUIDE.en.md) | **核心算法手册**：时间基准、伪距符号、大气/损伤模型、电文踩坑与 6 步接入清单 |
| [`handbook/SDR_ABSTRACTION.md`](handbook/SDR_ABSTRACTION.md) | [`handbook/SDR_ABSTRACTION.en.md`](handbook/SDR_ABSTRACTION.en.md) | C++ `SdrSink` / `UhdB210Sink` 接口、6 款 SDR 能力矩阵、在线调增益与双 LO 约束 |
| [`handbook/HARDWARE_AND_SAFETY.md`](handbook/HARDWARE_AND_SAFETY.md) | [`handbook/HARDWARE_AND_SAFETY.en.md`](handbook/HARDWARE_AND_SAFETY.en.md) | B210 FPGA MD5 红线、射频传导与衰减要求、Mi 10 ADB 规范、UB482 `COM5` 实测档案 |
| [`handbook/OPS_STORAGE_API.md`](handbook/OPS_STORAGE_API.md) | [`handbook/OPS_STORAGE_API.en.md`](handbook/OPS_STORAGE_API.en.md) | `origin`/`deploy` 部署、Storage v2 目录结构与保护规则、REST/WS API 清单 |

### 2.3 测试标准与证据归档 (`testing/`)
| 中文文档 | 英文文档 | 内容范围 |
|---|---|---|
| [`testing/VALIDATION_SOP.md`](testing/VALIDATION_SOP.md) | [`testing/VALIDATION_SOP.en.md`](testing/VALIDATION_SOP.en.md) | GNSS-SDR、`phone_validate.py`、`phone_sidecar.py`、`receiver_probe.py`、`obs_quality.py` 与 `bench_suite.py` |
| [`testing/EVIDENCE_LOG.md`](testing/EVIDENCE_LOG.md) | — | 2026-11-23 起全量实测数据（含 Wave 18–20）与故障根因归档 |

## 3. 历史归档与外部参考（只读，不作最新规范）

- [`archive/`](archive/)：已合并/取代的早期 `docs/*.md` 与 `pre-v1/` 设计草稿（保留查阅历史上下文，不要按过时内容修改代码）。
- 配套工作区（若本地检出）：`gnsscope/`（Mi 10 Android 测试端 GNSScope 1.3.1 仓库）、`ub482/`（UB482 串口辅助脚本及 `UB482_User_Manual_CH_R41.pdf`）、`reference-icds/`（官方 ICD 与参考设计 PDF）。
