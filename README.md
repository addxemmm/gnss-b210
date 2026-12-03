# GNSS-B210 Simulator

本地/局域网使用的多星座 GNSS 场景模拟与真机验证平台：地图选点与路径规划 → 10 Hz 运动剖面 → 场景编译与多星座 IQ 生成（Rust） → SDR 发射（C++ `SdrSink` / UHD） → 接收机自动验收（GNSS-SDR / Mi 10 / UB482）。

> 安全第一：本项目默认仅允许 `--dry-run` 与**传导/屏蔽**发射（≥40 dB 衰减器 + DC Block），严禁直接接天线对空口辐射；BlackSDR B210 mini 克隆板严禁使用 `uhd_images_downloader` 覆盖定制 FPGA（要求 MD5 `f8a3511c7a2a5d13ed07a494b49c874e`）。

## 技术栈与能力概览

| 层 | 选型 | 说明 |
|---|---|---|
| **Web 控制台** | React 18 + TS + Vite + Ant Design 5 + Leaflet | 一键任务台（10 个实验场景模板、链路模式、`climb_m` 剖面、台架体检胶囊、发射中在线调增益、实时 `/dev/shm`/UF/STALL 遥测、1.5 s 日志抽屉、地图运动光标）、Jobs 真值迷你轨迹、场景/路线/运动分段编辑、存储清理、设置；WGS84 内部 / GCJ-02 显示 |
| **控制面后端** | Python 3.12 + FastAPI + uvicorn + Pydantic | REST/WS、Storage v2、持续分块流、TX 审计（`tx_audit.ndjson`）与安全门禁 |
| **信号核心** | Rust（`gnss-core` / `gnss-synth` / `gnss-cli`） | 16 个单系统信号：GPS L1 C/A/L1C/L2C/L5、Galileo E1/E5a/E5b、BeiDou B1I/B1C/B2I/B2a/B2b/B3I、GLONASS G1/G2、QZSS L1 C/A |
| **SDR 发射** | C++17 + UHD 4.6.0（`SdrSink`） | `--driver uhd`（`UhdB210Sink`）、定时起流、EOB 收尾、`--follow-dir` 后台删块 |
| **自动化验证** | Bash + Python | GNSS-SDR (`validate_iq.sh`)、Mi 10 GNSScope (`phone_validate.py`)、UB482 (`receiver_probe.py`) |
| **存储与部署** | 文件系统 Storage v2 + systemd | `config / inputs / library / runs / tmp / archive`，无重型数据库；`origin` + `deploy` 双远端 |

## 目录结构

```text
gnss-b210/
├── AGENTS.md                 # 本地 Agent 首读入口与硬件细则（不入库）
├── CLAUDE.md                 # Claude Code 自动入口（指向 AGENT_GUIDE / AGENTS）
├── backend/                  # FastAPI 控制面（Storage v2, safety, sdr, quick）
├── web/                      # React 前端控制台
├── crates/                   # Rust 信号核心（gnss-core, gnss-synth, gnss-cli）
├── cpp/gnss-tx/              # C++/UHD SDR 发射器（SdrSink 抽象）
├── python/                   # 验证探针、手机一键脚本与 SSOT 进度渲染器
├── presets/                  # gnss-sdr/ 接收机配置模板 & scenes/ 标准场景 JSON
├── deploy/                   # systemd 服务模板与部署脚本
├── scripts/                  # doctor/build/gnssctl/validate_iq/storage/check_all/connect
├── tests/                    # 集成与黄金向量测试
└── docs/
    ├── INDEX.md              # 文档总索引
    ├── AGENT_GUIDE.md        # 入库通用 Agent 协作、改动→文档同步矩阵与自检门禁
    ├── tracking/             # status.json (SSOT) → PROGRESS_TABLE.{html,md} + BACKLOG.md
    ├── handbook/             # 架构、核心技术手册、SDR 抽象、硬件与安全、运维 API
    ├── testing/              # 测试 SOP 与实测证据归档
    └── archive/              # 历史文档与早先设计草稿归档
```

## 快速开始（服务器控制台）

```powershell
# Windows：打开局域网 Web 控制台 (http://192.168.100.247:8080)
.\scripts\connect.ps1
.\scripts\remote-start.ps1
.\scripts\remote-stop.ps1
```

Linux 服务器自检与构建：

```bash
cd /home/emba/workspace/gnss/app
./scripts/doctor.sh
./scripts/gnssctl.sh status
./scripts/build.sh
```

## 文档与进度入口（人类 / AI 通用）

- [`../README.md`](../README.md) — 上层工作区（`gnss-b210` / `gnsscope` / `ub482` / `reference-icds`）4 目录总览
- [`AGENTS.md`](AGENTS.md) · [`CLAUDE.md`](CLAUDE.md) — 本地首读约束与跨工具入口
- [`docs/AGENT_GUIDE.md`](docs/AGENT_GUIDE.md) — **入库通用 AI Agent 协作指南**（含改动→文档同步矩阵、交卷前 6 项自检与安全红线）
- [`docs/INDEX.md`](docs/INDEX.md) — 完整文档索引与按角色 30 秒阅读路径
- [`docs/tracking/PROGRESS_TABLE.html`](docs/tracking/PROGRESS_TABLE.html) · [`PROGRESS_TABLE.md`](docs/tracking/PROGRESS_TABLE.md) — **Next Up** 与 16 信号实时进度总表（由 [`docs/tracking/status.json`](docs/tracking/status.json) 自动生成）
- [`docs/tracking/BACKLOG.md`](docs/tracking/BACKLOG.md) — 分阶段可执行任务卡（当前主线：**`Wave 13: M13-1 → M13-2 → M13-3 → M13-4 → M6`**）
- [`docs/handbook/SIGNAL_ENGINE_GUIDE.md`](docs/handbook/SIGNAL_ENGINE_GUIDE.md) — 核心信号数学、电文与排错手册
- [`docs/handbook/HARDWARE_AND_SAFETY.md`](docs/handbook/HARDWARE_AND_SAFETY.md) — B210 / Mi 10 / UB482 现场实测档案与安全红线
