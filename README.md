# GNSS-B210

**面向多星座 GNSS 射频信号仿真、物理损伤注入与真机自动化验证的 Clean-Room 开源平台。**

**简体中文** · [English](README.en.md)

[![CI](https://github.com/addxemmm/gnss-b210/actions/workflows/ci.yml/badge.svg)](https://github.com/addxemmm/gnss-b210/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-2021-orange.svg?logo=rust)](Cargo.toml)
[![C++17](https://img.shields.io/badge/C%2B%2B-17%20%2F%20UHD-00599C.svg?logo=cplusplus)](cpp/gnss-tx/CMakeLists.txt)
[![FastAPI](https://img.shields.io/badge/FastAPI-Python%203.12-009688.svg?logo=fastapi)](backend/pyproject.toml)
[![React](https://img.shields.io/badge/React-18%20%2B%20TS-61DAFB.svg?logo=react&logoColor=black)](web/package.json)
[![Signals](https://img.shields.io/badge/GNSS%20Signals-16-2ea44f.svg)](docs/tracking/PROGRESS_TABLE.md)

GNSS-B210 将 **Rust 高性能信号合成核心**、**C++17/UHD 流式 SDR 发射器（`SdrSink`）**、**FastAPI 控制面后端**、**React 18 仪器级 Web 控制台**与**自动化接收机验证工具链**整合为一套端到端工作台，支持从地图选点/轨迹导入、星历重对齐、物理层损伤建模到 GNSS-SDR、Unicore UB482 及 Android [GNSScope](https://github.com/addxemmm/gnsscope) 双机对表验证。

> [!WARNING]
> **法规与射频安全声明**：本项目仅用于合法的**屏蔽箱、暗室或传导衰减（≥40 dB 固定衰减器 + DC Block）**实验与教学研究。所有工具默认 `--dry-run`，真实发射必须显式传入 `--tx` 与 `GNSS_ALLOW_TX=1`。严禁连接无屏蔽发射天线对公共空域辐射 GNSS 信号；严禁无衰减将 SDR TX 直连 RX。若使用 BlackSDR B210 mini 克隆设备，请务必遵循 [`SECURITY.md`](SECURITY.md) 与 [`docs/handbook/HARDWARE_AND_SAFETY.md`](docs/handbook/HARDWARE_AND_SAFETY.md) 的 FPGA 校验保护规范。

---

## 核心特性

- **5 星座 16 信号全覆盖（Clean-Room 实现）**：GPS（L1 C/A、L1C、L2C、L5）、Galileo（E1、E5a、E5b）、BeiDou（B1I、B1C、B2a、B2b、B2I、B3I）、GLONASS（G1、G2）、QZSS（L1 C/A）均完成代码实现与自研编解码/相关峰自检，其中 11 个信号通过 GNSS-SDR 静态验证，4 个主星座完成 UB482 与 Mi 10 静态/动态全闭环。
- **同频与宽带多星座合播**：单台 USRP B210 支持 `1575.42 MHz` 同频合路 `Multi L1 (GPS+GAL / GPS+GAL+QZSS)`，以及 `1568.259 MHz` 宽带合播 `Multi Wideband (B1I+L1+E1)`（`20.46 Msps` 基线 `uf=0`、`25 Msps / MCR 50 MHz` 333 s 实测 `uf=0`）。
- **高性能 Rust 信号引擎**：采用 `ZIGNOR` Ziggurat 快正态采样、1 ms `f32` NCO + 12 倍频子载波 LUT、持久线程池、并行几何计算与 Unix `pwrite` 直写；27 通道宽带合成吞吐可达约 `293 Msps`（`20.46 Msps` / `25 Msps` 达 **2.6–3.1× 实时**）。
- **物理层传播与损伤建模**：
  - 可选 **Klobuchar 电离层**（含码延/载波超前色散与 SF4 Page 18 广播）与 **Saastamoinen 对流层**模型；
  - **仰角滚降**（`--elev-cn0-model hemisphere`）、**方位扇区遮蔽**（`--mask-sector`）、**360° 城市天际线**（`--horizon-profile`）；
  - **2-Ray 镜面多径**及**逐星/仰角选择性多径**（`--multipath` / `--multipath-sv`）；
  - **可控 CW / 带限干扰**（`--jammer`）、**隧道遮挡重捕窗口**（`--outage`）与 **C² 五次多项式平滑位置牵引**（`--spoof-ramp`）。
- **零欠载流式 SDR 发射与在线调增益**：C++ `SdrSink` 抽象（`UhdB210Sink` + 条件编译 `HackrfSink`），内置 3 s 异步预读环形缓冲、tmpfs 分块池预分配复用、EOB 异步排空、CPU 核隔离、`--control-file` / `POST /api/v1/quick/gain` **不断流在线调增益**与可选 `--realtime` 优先级。
- **现代化仪器级 Web 控制台**：React 18 + TypeScript + Vite + Ant Design 5，支持深/浅双主题、顶部硬件安全光带与 `Ctrl+Shift+X` 急停、**Skyplot 星空图与频段视图**、10 个实验场景模板、GPX/KML/NMEA 轨迹导入、损伤一键预设、**Dual-RX 三曲线（Truth / UB482 / Mi 10）SVG 叠绘与 KML 导出**、实时 `/dev/shm`/`UF`/`STALL` 遥测与日志抽屉。
- **全自动接收机验证与测试套件**：内置 GNSS-SDR 离线批跑（`validate_iq.sh` / `validate_dynamic_batch.sh`）、UB482 `#OBSVMA`/`#BESTVELA` 残差评测（`obs_quality.py`）、小米 Mi 10 轻量旁路探针（`phone_sidecar.py`）、台架体检（`bench_preflight.py`）、单会话在线链路标定（`box_link_cal.py`）、轨迹与剧本 DSL（`track_io.py` / `scenario_dsl.py`）以及无人值守回归套件（`bench_suite.py`）。

---

## 系统架构

```mermaid
flowchart LR
    subgraph L5["L5 · 交互与编排"]
        WEB["Web Console<br/>React 18 + AntD + Leaflet"]
        CLI["CLI / DSL<br/>gnss-sim · scenario_dsl.py"]
    end

    subgraph L4["L4 · 控制面 (Python / FastAPI)"]
        API["REST / WS API<br/>/quick · /jobs · /bench · /tracks"]
        STORE["Storage v2<br/>config · library · runs · logs"]
    end

    subgraph L3["L3 · 信号引擎 (Rust)"]
        CORE["gnss-core<br/>轨道/星历/电文/大气"]
        SYNTH["gnss-synth<br/>16 信号 · 物理损伤 · ZIGNOR"]
    end

    subgraph L2["L2 · 发射抽象 (C++17)"]
        TX["gnss-tx (SdrSink)<br/>UhdB210Sink · FollowDir · GainControl"]
    end

    subgraph L1["L1 · 屏蔽箱与验证链"]
        SDR["USRP B210<br/>+ ≥40 dB 衰减 & DC Block"]
        RX1["GNSS-SDR<br/>(IQ 文件离线验证)"]
        RX2["Unicore UB482<br/>(#OBSVMA / #BESTVELA)"]
        RX3["Android GNSScope<br/>(RAW / AGC 旁路)"]
    end

    WEB --> API
    API <--> STORE
    API --> SYNTH
    CLI --> SYNTH
    CORE --> SYNTH
    SYNTH -->|"sc16 IQ chunks (/dev/shm)<br/>truth.csv · SigMF"| TX
    SYNTH -.->|"离线 IQ"| RX1
    TX -->|"USB3 5000M"| SDR
    SDR -->|"传导 / 屏蔽"| RX2
    SDR -->|"屏蔽箱"| RX3
```

更完整的五层架构、模块边界与数据流说明见 [`docs/handbook/ARCHITECTURE.md`](docs/handbook/ARCHITECTURE.md)（英文版：[`ARCHITECTURE.en.md`](docs/handbook/ARCHITECTURE.en.md)）。

---

## 16 信号验证矩阵摘要

> 完整动态数据、里程碑与实时统计由 [`docs/tracking/status.json`](docs/tracking/status.json) 自动生成，详见 [`docs/tracking/PROGRESS_TABLE.md`](docs/tracking/PROGRESS_TABLE.md)（或浏览器打开 [`PROGRESS_TABLE.html`](docs/tracking/PROGRESS_TABLE.html)）。

| # | 信号 | 频点 (MHz) | 代码 / 自检 | GNSS-SDR (静/动) | UB482 (静/动) | Mi 10 (静/动) |
|---:|---|---:|:---:|:---:|:---:|:---:|
| 1 | **GPS L1 C/A** | 1575.42 | ✅ / ✅ | ✅ / ✅ | ✅ / ✅ | ✅ / ✅ |
| 2 | **GPS L1C** | 1575.42 | ✅ / ✅ | — | — | — |
| 3 | **GPS L2C** | 1227.60 | ✅ / ✅ | ✅ / ✅ | 🟡 单LO受限 / — | — |
| 4 | **GPS L5** | 1176.45 | ✅ / ✅ | ✅ / 🟡 | — | 🟡 单LO受限 / — |
| 5 | **Galileo E1** | 1575.42 | ✅ / ✅ | ✅ / ✅ | ✅ / ✅ | ✅ / ✅ |
| 6 | **Galileo E5a** | 1176.45 | ✅ / ✅ | ✅ / ✅ | — | 🟡 单LO受限 / — |
| 7 | **Galileo E5b** | 1207.14 | ✅ / ✅ | ✅ / ✅ | 🟡 单LO受限 | — |
| 8 | **BeiDou B1I** | 1561.098 | ✅ / ✅ | ✅ / ✅ | ✅ / ✅ | ✅ / ✅ |
| 9 | **BeiDou B1C** | 1575.42 | ✅ / ✅ | — | — | — |
| 10 | **BeiDou B2a** | 1176.45 | ✅ / ✅ | — | — | 🟡 单LO受限 / — |
| 11 | **BeiDou B2b** | 1207.14 | ✅ / ✅ | — | — | — |
| 12 | **BeiDou B2I** | 1207.14 | ✅ / ✅ | ✅ / ✅ | 🟡 单LO受限 / — | — |
| 13 | **BeiDou B3I** | 1268.52 | ✅ / ✅ | ✅ / 🟡 | 🟡 单LO受限 / — | — |
| 14 | **GLONASS G1 C/A** | 1602.0 | ✅ / ✅ | ✅ / ✅ | ✅ / ✅ | ✅ / ✅ |
| 15 | **GLONASS G2 C/A** | 1246.0 | ✅ / ✅ | ✅ / ✅ | 🟡 单LO受限 | — |
| 16 | **QZSS L1 C/A** | 1575.42 | ✅ / ✅ | — | 🟡 合播静/动 PASS | ⛔ 单系统无独立解 |

图例：`✅` 通过 · `🟡` 部分通过或受限于单 B210 共本振 · `⛔` 受限/未通过 · `—` 当前接收机无对应硬件/授权/接收链。

---

## 测试环境与已知限制

### 验证测试环境

以下矩阵与实测结论均基于以下参考实验台架得出（不同主机、衰减链或接收机固件的表现可能存在差异）：

| 类别 | 配置说明 |
|---|---|
| **SDR 发射端** | 1× USRP B210 mini（BlackSDR 定制 FPGA、USB 3.0 `5000M`、内置 TCXO 无 GPSDO、双 TX 共享本振、最大瞬时带宽 `56 MHz`） |
| **主机与射频链路** | Ubuntu 24.04 Linux（24 核 x86_64、UHD 4.6.0、`/dev/shm` tmpfs ≥ 13 GB、CPU 核隔离）；射频屏蔽箱 + `≥40 dB` 固定衰减器 + DC Block（零空口辐射；常规增益 `85 dB`，宽带长跑 `89.75 dB`） |
| **软件接收机** | GNSS-SDR 0.0.19（离线 IQ 文件级验收，覆盖 11/16 信号） |
| **高精度硬件板卡** | Unicore UB482（`R3.00Build20655` 2019 固件、主射频口 `ANT1`；主验收板） |
| **消费级手机** | Xiaomi Mi 10（Android 13 + 配套 [GNSScope](https://github.com/addxemmm/gnsscope) 实时采集与轻量旁路探针） |

> 详细参数、增益扫频曲线与操作红线见 [`docs/handbook/HARDWARE_AND_SAFETY.md`](docs/handbook/HARDWARE_AND_SAFETY.md)。

### 已知限制与硬件边界

1. **单台 B210 共享发射本振（Shared TX LO / 56 MHz 带宽）**：`TX0` 与 `TX1` 共用同一颗 AD9361 本振，无法同时发射跨频段组合（如 `L1 1575.42 MHz + L5 1176.45 MHz` 相距 `398.97 MHz`，或 `L1+L2C`、`B1I+B2I/B3I`）。真双频同步发射需两台 B210 共用外部 `10 MHz + 1 PPS` 或双子板 USRP X310（规划里程碑 `M6`）。
2. **新一代信号与副频接收机覆盖边界**：
   - `GPS L1C`、`BeiDou B1C / B2a / B2b` 已通过自研编解码与相关峰回环自检（`SELF-CHECK ONLY`），但现有设备无接收链或授权，暂未完成真实接收机闭环（待 PocketSDR / UM980）；
   - `GPS L2C`、`Galileo E5b`、`BeiDou B2I / B3I`、`GLONASS G2` 均已通过 GNSS-SDR 离线验证，但单台 B210 无法为 UB482 提供主频同时伴随；
   - `GPS L5`、`Galileo E5a`、`BeiDou B2a` 在手机端需主频辅助才能捕获；
   - `QZSS L1 C/A` 已在东京 `Multi L1 (GPS+GAL+QZSS)` 合播下通过 UB482 静/动验证，但 UB482 与 Mi 10 均无 QZSS 单系统独立定位能力。
3. **接收机固件与商业 HAL 限制**：
   - UB482 2019 固件忽略 2019 年后入轨的 Galileo 新 PRN（如 `E16/E32`）且要求 ≥5 颗有效星出解（默认已调优至 `5.0 Msps / gal_max_sat=12`）；纯 `Galileo E1` 遮挡重捕受 I/NAV 30 s 页面周期下限约束（实测 `29–44 s`）；
   - Xiaomi Mi 10 商业高通 HAL 存在短时 GPS 冷启动受限情况；Wave 20 中 `GNSScope 1.3.1` 出现 0 Fix / 0 原始测量事件回归（单文件拉取 `0.066 s` 正常），仍在排查中。
4. **时钟基准与高采样率流式裕量**：参考台架 B210 未安装 GPSDO 或外部 `10 MHz + 1 PPS`，计量级授时/频偏实验需外接高稳基准；`20.46 / 25 Msps` 持续流依赖 USB 3.0 `5000M`、CPU 核隔离与 `≥13 GB` 空闲 `/dev/shm`（未配置内核 `isolcpus` 时 `1000 s+` 极限长跑可能偶发 1–2 次 underflow）。
5. **SDR 驱动实现范围**：目前仅 `uhd`（USRP B210）完成全栈硬件实测；`hackrf` 仅提供条件编译实现（`-DGNSS_TX_ENABLE_HACKRF=ON`）且未经过实机验收；`bladerf` / `pluto` / `limesdr` / `uhd_x310` 目前仅作为规划中的能力声明。

---

## 快速开始

### 1. 构建全部组件

```bash
git clone https://github.com/addxemmm/gnss-b210.git
cd gnss-b210

# Rust 信号合成引擎
cargo build --release

# C++ SDR 发射器（需要 libuhd-dev 与 CMake >= 3.20）
cmake -S cpp/gnss-tx -B cpp/build
cmake --build cpp/build -j$(nproc)

# Python 控制面依赖（推荐虚拟环境）
python3 -m venv backend/.venv
backend/.venv/bin/pip install -e "backend[dev]"

# Web 前端控制台（需要 Node.js >= 20）
npm --prefix web ci
npm --prefix web run build
```

### 2. 离线生成 IQ 并用 GNSS-SDR 验证（零射频发射）

```bash
# 生成 120 s GPS L1 C/A + Galileo E1 同频合路 IQ（开启 Klobuchar + Saastamoinen）
./target/release/gnss-sim \
  --rinex /path/to/brdc.rnx \
  --start 2026-12-01T09:00:00Z \
  --duration 120 \
  --fs 5000000 \
  --freq 1575420000 \
  --galileo --with-gps \
  --lat 39.9042 --lon 116.4074 --alt 50 \
  --iono klobuchar --tropo saastamoinen \
  --retime \
  --out /tmp/gnss_demo

# 使用 GNSS-SDR 进行文件级定位验收（只读 IQ，不发射 RF）
./scripts/validate_iq.sh /tmp/gnss_demo/rf.iq GPS_L1CA 5000000 \
  --lat 39.9042 --lon 116.4074 --alt 50
```

### 3. 启动 Web 控制台

```bash
# 启动 FastAPI 控制面（默认仅 dry-run；真发需显式导出 GNSS_ALLOW_TX=1）
cd backend
.venv/bin/uvicorn app.main:app --host 0.0.0.0 --port 8080
```

浏览器访问 `http://<host>:8080`，即可使用场景模板、Skyplot 星空图、轨迹导入与双机对比界面。

### 4. 一键运行全栈测试门禁

```bash
./scripts/check_all.sh
```

当前基线（Wave 19–20）：**Rust 322 passed** · **CTest 4/4** · **Backend 342 passed** · **Python 235 passed** · **Progress SSOT OK** · **Web 117 passed + build OK**。

更多 CLI 参数（多径、天际线遮蔽、干扰注入、C² 牵引、轨迹导入、安全发射、在线增益标定与故障排查）请参阅 [`docs/USAGE.md`](docs/USAGE.md)。

---

## 文档导航（中英双语独立文件）

| 主题 | 简体中文 | English |
|---|---|---|
| 项目总览 | [`README.md`](README.md) | [`README.en.md`](README.en.md) |
| 安装、CLI 与控制台使用指南 | [`docs/USAGE.md`](docs/USAGE.md) | [`docs/USAGE.en.md`](docs/USAGE.en.md) |
| 系统总体架构 | [`docs/handbook/ARCHITECTURE.md`](docs/handbook/ARCHITECTURE.md) | [`docs/handbook/ARCHITECTURE.en.md`](docs/handbook/ARCHITECTURE.en.md) |
| 信号引擎数学与电文手册 | [`docs/handbook/SIGNAL_ENGINE_GUIDE.md`](docs/handbook/SIGNAL_ENGINE_GUIDE.md) | [`docs/handbook/SIGNAL_ENGINE_GUIDE.en.md`](docs/handbook/SIGNAL_ENGINE_GUIDE.en.md) |
| SDR 发射抽象层与多设备能力 | [`docs/handbook/SDR_ABSTRACTION.md`](docs/handbook/SDR_ABSTRACTION.md) | [`docs/handbook/SDR_ABSTRACTION.en.md`](docs/handbook/SDR_ABSTRACTION.en.md) |
| 硬件档案与射频安全规范 | [`docs/handbook/HARDWARE_AND_SAFETY.md`](docs/handbook/HARDWARE_AND_SAFETY.md) | [`docs/handbook/HARDWARE_AND_SAFETY.en.md`](docs/handbook/HARDWARE_AND_SAFETY.en.md) |
| 构建部署、Storage v2 与 API 参考 | [`docs/handbook/OPS_STORAGE_API.md`](docs/handbook/OPS_STORAGE_API.md) | [`docs/handbook/OPS_STORAGE_API.en.md`](docs/handbook/OPS_STORAGE_API.en.md) |
| 测试与接收机验证 SOP | [`docs/testing/VALIDATION_SOP.md`](docs/testing/VALIDATION_SOP.md) | [`docs/testing/VALIDATION_SOP.en.md`](docs/testing/VALIDATION_SOP.en.md) |
| 文档总索引 | [`docs/INDEX.md`](docs/INDEX.md) | [`docs/INDEX.en.md`](docs/INDEX.en.md) |
| 贡献指南 | [`CONTRIBUTING.md`](CONTRIBUTING.md) | [`CONTRIBUTING.en.md`](CONTRIBUTING.en.md) |
| 安全与法规合规政策 | [`SECURITY.md`](SECURITY.md) | [`SECURITY.en.md`](SECURITY.en.md) |
| 版本与波次变更日志 | [`CHANGELOG.md`](CHANGELOG.md) | [`CHANGELOG.en.md`](CHANGELOG.en.md) |

追踪与实测档案（单份维护）：[`docs/tracking/PROGRESS_TABLE.md`](docs/tracking/PROGRESS_TABLE.md) · [`PROGRESS_TABLE.html`](docs/tracking/PROGRESS_TABLE.html) · [`BACKLOG.md`](docs/tracking/BACKLOG.md) · [`docs/testing/EVIDENCE_LOG.md`](docs/testing/EVIDENCE_LOG.md)。

---

## 目录结构

```text
gnss-b210/
├── .github/                  # GitHub Actions CI、Issue 与 PR 模板
├── crates/                   # Rust 信号核心（gnss-core / gnss-synth / gnss-cli）
├── cpp/gnss-tx/              # C++17 / UHD 发射器与 SdrSink 抽象（含可选 HackrfSink）
├── backend/                  # FastAPI 控制面、Storage v2、安全门禁与 API 测试
├── web/                      # React 18 + TS + Vite + Ant Design 5 仪器级控制台
├── python/                   # 验证探针、obs_quality、phone_sidecar、track_io、bench_suite
├── presets/                  # gnss-sdr/ 配置模板与 scenes/ 标准场景 JSON
├── deploy/                   # systemd 服务模板与部署脚本
├── scripts/                  # build / doctor / gnssctl / validate_iq / check_all 等脚本
└── docs/                     # 中英双语使用指南、技术手册、测试 SOP 与实测证据
```

---

## 关联项目与许可

- **配套 Android 探针**：[GNSScope](https://github.com/addxemmm/gnsscope)（只读 Android GNSS HAL / `GnssMeasurement` / AGC / NMEA 实时记录与 ADB 控制）。
- **开源协议**：本项目基于 [MIT License](LICENSE) 开源。
- **Clean-Room 致谢**：仅依据各星座官方 ICD 文档与公开协议规范独立实现，感谢 GNSS-SDR、UHD、RTKLIB 与 SigMF 等开源社区提供的标准与测试生态。
