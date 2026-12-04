# 总体架构 (`ARCHITECTURE.md`)

> 更新：2026-12-04（纳入 Wave 14 提速/部署加固与 Wave 15 `M15-1` 可选大气传播模型；工作区入口见 [`../../README.md`](../../README.md)，文档总图见 [`../INDEX.md`](../INDEX.md)）

## 1. 系统定位与工作区结构

### 1.1 工作区 4 目录分工（`GNSS/`）与接手入口
- `gnss-b210/`（本仓库）：仿真核心、控制面、Web 控制台、自动化测试与 4 层文档（`tracking/`、`handbook/`、`testing/`、`archive/`）。
- `../gnsscope/`：Xiaomi Mi 10 配套 Android App（GNSScope 1.2.0）源码。
- `../ub482/`：Unicore UB482 串口工具与中文手册（`UB482_User_Manual_CH_R41.pdf`）。
- `../reference-icds/`：官方 ICD 与参考设计 PDF（只读）。
- **人类 30 秒入口**：[`../tracking/PROGRESS_TABLE.html`](../tracking/PROGRESS_TABLE.html) → [`../../README.md`](../../README.md)；**AI Agent 入口**：[`../../AGENTS.md`](../../AGENTS.md)（本地）→ [`../INDEX.md`](../INDEX.md) → [`../tracking/BACKLOG.md`](../tracking/BACKLOG.md)。

### 1.2 系统链路与边界

本地 / 局域网使用的多星座 GNSS 场景模拟与硬件验证平台：

```
地图选点 / 路线规划 ─▶ 10 Hz 运动轨迹 ─▶ 场景编译 & 多线程信号合成 (Rust) ─▶ SDR 发射 (C++) ─▶ 接收机验证 (GNSS-SDR / Mi 10 / UB482)
```

核心设计约束：

- **个人自研 clean-room**：仅参考开源工具协议设计与 ICD 规范，不商用、不分发、不照搬参考源码。
- **无传统数据库**：全部配置、星历库、运行目录与审计日志均采用文件系统 + JSON / NDJSON / CSV / SigMF（Storage v2）。
- **坐标与时标**：系统内部一律采用 **WGS84 / ECEF** 与连续 **GPS 时标**；GCJ-02/BD-09 仅在前端地图显示边界转换；BDT/GST/GLOT 仅在各星座电文编码与轨道/时标适配边界转换。
- **默认单系统 + 同频/宽带合路**：常规信号按单系统发射；`1575.42 MHz` 下允许 `Multi L1 (GPS+GAL)` 与 `Multi L1 (GPS+GAL+QZSS)` 同频合路；支持 `Multi Wideband (BDS+GPS+GAL)`（`--wideband-b1i-l1`, `1568.259 MHz`, 离线三链 3/3 PASS 且 20.46 Msps `gain=89.75 dB` 真机静+动均 `uf=0` PASS），仍禁止跨越双 TX 共享本振 56 MHz 带宽的组合（如 L1+L5）。

---

## 2. 五层软件架构

| 层级 | 技术栈 | 核心目录 | 职责 |
|---|---|---|---|
| **L5 前端控制台** | React 18 + TS + Vite + Ant Design 5 + Leaflet | `web/src/` | 一键任务台（模块化 `components/console/*`）、高级场景/路线/运动/GNSS/星历/任务/存储清理/设置页 |
| **L4 控制面后端** | Python 3.12 + FastAPI + uvicorn + Pydantic | `backend/app/` | REST + WS API、Storage v2 路径解析、星历与路线 CRUD、持续流分段调度、TX 安全门禁与心跳 watchdog、存储清理 |
| **L3 信号与场景核心** | Rust Workspace | `crates/gnss-core`, `gnss-synth`, `gnss-cli` | RINEX 2/3 解析、星历重对齐 (`--retime` / `--retime-to`)、16 信号电文与扩频码、多线程 `sc16` IQ 合成、truth/SigMF/manifest |
| **L2 SDR 发射器** | C++17 + UHD 4.6.0 (`SdrSink`) | `cpp/gnss-tx/src/` | `--driver uhd` (`UhdB210Sink`) 定时起流、MCR 与序列号硬校验、EOF/异常 EOB 收尾、`--follow-dir` 专用预读线程 + 3 s 环形缓冲 + 预打开下一块 + 单一回收线程（消费完的块移入 `free/` 供后端复用）；UHD `send_frame_size` 以**字节**计（默认 8192 B ≈ 2040 sc16） |
| **L1 自动化验证** | Bash + Python + GNSS-SDR + ADB + Serial | `scripts/`, `python/` | `validate_iq.sh` 文件级验收、`phone_validate.py` + `receiver_probe.py` 实测判定、`render_progress.py` 进度 SSOT |

---

## 3. 核心模块清单

### 3.1 Rust 信号引擎 (`crates/`)

- **`crates/gnss-core`**：纯数学与协议核心（无 UHD/OS 绑定）
  - 时间与坐标：`time.rs`、`coords.rs`、`orbit.rs`、`rinex.rs`、`atmo.rs`（`M15-1` 可选 Klobuchar 电离层与 Saastamoinen 对流层模型）
  - GPS：`ca.rs`、`lnav.rs`、`gps_l2c_codes.rs`、`gps_l5_codes.rs`、`cnav.rs`、`l1c_codes.rs`、`l1c_tables.rs`、`cnav2.rs`、`cnav2_tables.rs`
  - Galileo：`galileo.rs`、`galileo_codes.rs`、`fnav.rs`
  - BeiDou：`beidou.rs`、`beidou_codes.rs`、`b1c_codes.rs`、`b2a_codes.rs`、`b2b_codes.rs`、`bcnav1*.rs`、`bcnav2*.rs`、`bcnav3*.rs`
  - GLONASS & QZSS：`glonass.rs`、`glonass_codes.rs`、`gnav.rs`（以及 `ca.rs`/LNAV 中的 QZSS 专用码与页面支持）
- **`crates/gnss-synth`**：通道规划、100 ms / 1 ms 分块多线程合成、ZIGNOR 快正态 + 12 倍频 LUT + `pwrite` 直写（`synth.rs`，含 `OutageWindow` 噪声连续遮挡压制与 `AtmoConfig` 码延迟/载波超前色散）、SigMF/truth 输出。
- **`crates/gnss-cli`**：`gnss-sim` 可执行文件入口（支持静态/CSV 轨迹、16 个单系统信号、`1575.42 MHz` `--galileo` / `--qzss` + `--with-gps` 同频合路、`--wideband-b1i-l1` 宽带合播、`--iono off|klobuchar`、`--tropo off|saastamoinen`、可重复 `--outage START_S:END_S`、`--qzss-ignore-health`、`--retime` / `--retime-to`、`--warmup`）。

### 3.2 C++ 发射引擎 (`cpp/gnss-tx/src/`)

- `options.hpp/.cpp`：CLI 解析与 `--driver` 校验（区分 active `uhd` 与 planned 驱动）。
- `sdr_sink.hpp/.cpp`：`SdrSink` 纯虚基类、`SdrDriverCapabilities` 与工厂 `create_sdr_sink()`。
- `tx_engine.hpp/.cpp`：`UhdB210Sink`（二次核验 `mboard_serial`、强制 `end_of_burst`、50 ms 异步事件排空）、`FollowDir` 目录流式读取与销毁时安全 `join()` 回收线程。
- `safety.hpp/.cpp`：`GNSS_ALLOW_TX=1` 与设备序列号白名单检查。

### 3.3 控制面 (`backend/app/`) 与前端 (`web/src/`)

- 控制面关键服务：`services/quick.py`（一键生成/300 s 或自适应分块持续流、分块裁剪 `outage_windows`、宽带 `Multi Wideband` 20.46 Msps / 89.75 dB 合播、3D `climb_m`、`iono_model`/`tropo_model` 与 `M15-2` 物理损伤参数透传及 Pydantic 422 校验、409 会话锁、`--control-file` 与 `POST /quick/gain` 在线调增益、`source_stalls`/`gain_online` 遥测）、`api/bench.py`（`/bench/preflight` 台架体检含 `usb3_5000m`、`GET /bench/truth/{run|job}/{id}` 轨迹抽样自动兼容 `job` 根目录与 `out/truth.csv`、`GET /bench/skyplot` 读取活跃流或 `manifest.json` 的卫星星空/RF 频段/大气元信息、`GET /bench/dual-rx` 双机对比摘要与 ≤300 点三曲线轨迹）、`services/jobs.py` / `api/jobs.py`（单次任务状态机与 `--wideband-b1i-l1` / `--iono` / `--tropo` / `M15-2` 物理损伤参数）、`services/sdr.py`（SDR 驱动注册表与能力推导）、`services/safety.py`（FPGA MD5 / TX 审计日志 `logs/tx_audit.ndjson`）、`services/cleanup.py`（按类别清理、正在运行会话保护与 `has_truth` 标记）、`paths.py`（Storage v2 解析）。
- 前端控制台（Phase 2 专业仪器工作台改版 + Wave 17 `M17-1`）：`pages/Console.tsx` + `components/console/*`（地图、信号选择含 `Multi L1` / `Multi Wideband`、运动分段编辑、发射/日志面板）以及 4 工作区导航整合 + 8 个 `React.lazy` 懒加载页面（`Scene`、`Motion`、`Gnss`、`Ephemeris`、`Jobs`、`Storage`、`Settings` 等，配合 `vite.config.ts` 路径级 `manualChunks` 将主入口 `index.js` 拆包至 `125.64 kB`）与共享组件 `components/common/TruthSpark.tsx`（`M17-1` 升级为统一视窗投影的 Truth 绿 / UB482 蓝 / Mi 10 琥珀三曲线叠加并配套图例；`Storage.tsx` 集成 Dual-RX 对比卡）。支持深色默认 / 持久化浅色双主题（`theme.ts` / `appStore.ts`）与 `tabular-nums` 等宽遥测字体；顶栏集成硬件安全光带（FPGA / USB3 `5000M`/`480M` / `/dev/shm` / TX 脉冲灯 / `Ctrl+Shift+X` 急停）；控制台通过 `getDevices()` 读取 `GET /api/v1/devices`，在 `lib/deviceCapabilities.ts` 校验频段/采样率/增益/TX 通道及 `parseOutageWindows` 遮挡窗口语法；`RfTunePanel` 提供 `45 / 85 / 89.75 dB` 增益预设、驱动信息、「遮挡窗口 (s)」输入框、`M15-1` 大气模型开关、默认折叠的 `ImpairmentsPanel`（`M15-2` 仰角衰减/扇区遮蔽/2-Ray 多径/干扰与前端校验）及发射中在线调增益滑块（`POST /quick/gain`），`ConsoleDetailTabs` `'sky'` 页签集成 `SkyplotCard`（SVG 极坐标星空图）与 `RfBandBar`（`lib/rfBand.ts` 频带标尺），`LaunchDock` 在 `session.stream_storage === "disk"` 时显示磁盘回落告警并展示 `UF`/`STALL` 遥测。
- **信号真值与切换（2026-11-30）**：`lib/signalScope.ts` 将「正在发射」与「下次发射配置」分离——状态栏、`SignalPickerCard`、`LaunchDock` 一律以 `QuickSession.signal/mode` 为准（刷新页面或从其它页启动后不会再误显示保存默认的 `GPS L1 C/A`）；进入 running 状态时按 `session.id` 同步一次选择器（之后的手动改动仅影响下一次发射），星座瓦片对正在发射的系统叠加绿色 `发射中` 标记；星座瓦片决定星座，下方信号下拉**只列出当前星座的信号**（可搜索），两者严格联动，避免在选好星座后仍混入其它星座信号；会话结束后显示「最近任务」并提供一键载入。
- **任务台工作流、实时遥测与台架联动（2026-12-01 M10 → 2026-12-03 M12-3 / M13-1）**：`pages/Console.tsx` 拆分为 `hooks/{useConsoleResources,useRoutePlan,useSimTime,useTxSettings,useQuickRunner}.ts` + `components/console/{ScenarioBar,ConsoleDetailTabs,ConsoleModals,LiveLogDrawer}.tsx`（页面 ≤450 行，右侧为固定信号卡 + 单滚动 Tab 区 + 吸底发射坞）；`lib/presets.ts` 提供 10 个一键场景（内罗毕走停 / 北京 B1I / 北京 GAL E1 / 东京 QZSS 合播 / 莫斯科 GLO / 900 s 高速 / 隧道遮挡 210:230 / 200 m 爬坡 / 宽带 B1I+L1+E1 20.46M / 宽带三维动态 20.46M），`lib/linkMode.ts` 用 localStorage 持久化「近场 45 dB ↔ 屏蔽箱 85/89.75 dB」并在切换信号时保持链路增益，`lib/quickPayload.ts` 统一构造 `climb_m` / `qzss_ignore_health` / `outage_windows`。顶栏提供 `/dev/shm` 余量胶囊（<13 GB 橙色预警）与「台架体检」胶囊弹窗（`GET /bench/preflight`），`LaunchDock` 显示 `UF: 0/N`、`STALL: N` 与实测 TX 速率，`LiveLogDrawer` 借助 `lib/telemetry.ts` 解析 `underflows`/`sourceStalls`/`gainOnline` 并以 1.5 s 轮询支持筛选/高亮/复制，`ConsoleMap` 在路线发射中按仿真时间平滑插值运动光标与速率/海拔 HUD，`Jobs.tsx` 与 `Storage.tsx`（含 `runs/live_*` 持续流记录）均通过共享 `TruthSpark` 回显 `truth.csv` 抽样轨迹；`SignalPickerCard` 下拉为每个信号标注「主真机已通 / 合播支持 / 离线自检」。
- 验证与校准工具（`python/`）：`receiver_probe.py`（含 GGA `h = H + N` 大地水准面高差换算、`--serial-chunk-s`、动态 P50/P95/Up/速度滞后诊断、`--expect-outage`、`--bestvel`）、`obs_quality.py`（`#OBSVMA` + `#BESTVELA` 残差评测）、`phone_sidecar.py`（免 reboot 轻量 RF 旁路，支持 `--tag`/`--clear-aiding`/`--raw-meas`）、`phone_validate.py`、`ttff_bench.py`、`ub482_handover.py`（`--gain`）、`dual_rx_report.py`（Mi 10 + UB482 双机报告）、`bench_preflight.py`（一键台架体检：doctor/FPGA/UHD/`usb3_5000m`/NO_TX/`/dev/shm`/COM5/TCP:5001/ADB）、`bench_suite.py`（`M17-2` 无人值守屏蔽箱回归套件，默认 `--dry-run`、`--execute --confirm-shielded-bench`、2 次连败止损与 HTML/MD/`dual_rx_latest.json` 报告）、`box_link_cal.py`（屏蔽箱内单会话降增益扫频，默认 dry-run，产物 `cal/box_link_<serial>.json` 不入库）、`loopback_cal.py`（同箱拓扑不适用，保留代码备用）。
- 后端 `app/api/bench.py`：`GET /bench/preflight`（服务端半体检，含 `usb3_5000m`）、`GET /bench/truth/{kind}/{id}`（≤300 点真值抽样，id 白名单 + 根目录逃逸校验）、`GET /bench/skyplot`（Phase 2 星空图与频段视图）与 `GET /bench/dual-rx`（`M17-1` 双机对比摘要与 ≤300 点三曲线抽样）；`cpp/gnss-tx` 新增 `GainControl` 监听线程与 `SdrSink::set_tx_gain()`（详见 [`SDR_ABSTRACTION.md`](SDR_ABSTRACTION.md) §6.1）。
