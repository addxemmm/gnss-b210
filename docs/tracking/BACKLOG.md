# 可执行开发与验证任务卡 (`BACKLOG.md`)

> **当前硬件资产边界（2026-12-01 · 基线 `9592a98` · Wave 7a 收口）**：聚焦 **1× USRP B210 mini (`serial=2548123`, 单 TX LO / 56 MHz 瞬时带宽)** + **Unicore UB482 (`COM5 @ 115200` · 主静态/动态验收板)** + **Xiaomi Mi 10 (`e03e3272` · 历史全场景已结项，当前任 `phone_sidecar.py` 轻量 RF 旁路探针)**。第二台 SDR / PocketSDR / UM980 未购置接入前，原 `M6` 长期保留；`iPhone SE 2` 与 Mi 10 支持重合，不单独纳管。
>
> ### 🔁 任意 Agent 收尾强制同步协议（Done-Means-Documented & Synced）
> **不论使用 Antigravity / OpenCode / DeepSeek / Claude Code / Codex，每完成一项功能开发、Bug 修复或真机实测，收尾前必须同步完成以下 5 步，否则不算完成**（改动与技术手册同步映射见 [`../AGENT_GUIDE.md`](../AGENT_GUIDE.md)）：
> 1. **确认硬件安全**：若启动过任何发射，调用 `POST /api/v1/quick/stop`，确认服务器 `pgrep -a gnss-tx` 为空（`NO_TX`）。
> 2. **补全技术文档与证据**：按 [`../AGENT_GUIDE.md`](../AGENT_GUIDE.md) 映射表补全受影响的 `handbook/*.md` / `testing/VALIDATION_SOP.md` / `presets/README.md`，并将实测数据、采样率、误差、`underflows` 与根因记入 [`../testing/EVIDENCE_LOG.md`](../testing/EVIDENCE_LOG.md)。
> 3. **更新进度数据源**：更新 [`status.json`](status.json)（信号状态/备注、`test_counts`、里程碑、`changelog`、**`next_up`**、`git_baseline`），随后执行 `python python/render_progress.py` 与 `python python/render_progress.py --check` 自动刷新 [`PROGRESS_TABLE.html`](PROGRESS_TABLE.html) 与 [`PROGRESS_TABLE.md`](PROGRESS_TABLE.md)。
> 4. **更新本任务书**：在 `BACKLOG.md` 勾选已完成任务卡、写入最新实测数值，并刷新下方 **「🎯 当前状态与立即可执行的下一步（Next Up）」**（若本地存在未入库的 `AGENTS.md`，一并更新其当前基线指针）。
> 5. **校验、汇报与双端推送**：跑通对应单测，在回复中列出本次同步的文档清单，并按 Conventional Commits 提交至 `main`、推送 `origin main`（GitHub）与 `deploy main`（Linux 服务器）。
>
> **止损与安全铁律**：
> - 同一项实测/编译错误**连续失败 2 次**或与预判矛盾时，**立即停止发射、保存原始日志并向用户汇报根因**，禁止盲目改写核心协议或重复试错。
> - **BlackSDR B210 mini FPGA 红线**：`/usr/share/uhd/images/usrp_b210_fpga.bin` MD5 必须恒为 `f8a3511c7a2a5d13ed07a494b49c874e`，严禁运行 `uhd_images_downloader` 或升级 `uhd-host`。
> - **UB482 配置红线**：严禁执行 `freset`、随意执行 `saveconfig` 或执行 `CONFIG SIGNALGROUP`；切换信号/重发前须做非破坏性 `reset` + `70 s` 预热；现屏蔽箱/≥40 dB 衰减链稳定增益为 **`gain=85 dB`**（B1I 900 s 长跑 **`89.75 dB`**），代码默认 `45 dB` 在现物理链路不可用。
> - **严禁在未确认物理衰减连接（≥40 dB 传导/屏蔽）和 FPGA MD5 时开启真实发射（`--tx` / `tx=true`）。**

---

## 🎯 当前状态、设备协议全景矩阵与总计划（Wave 7b → Wave 9）

> **当前基线（2026-12-02 · `e84f5db` + Wave 8 收口）**：Rust `277` / Backend `233` / Python `93` / Web `53` + CTest 全绿 · 服务器 `NO_TX` / `/dev/shm 16G`。
> - **Wave 7a (`8890a51` / `9592a98`) 完成项**：修复宽带 `replan_with_baseband_offset()`（±7.161 MHz 写入 `MsStep.dphase`）与 `metadata_labels()`（`BDS+GPS+Galileo` / `B1I+L1 C/A+E1`）；新增 3 项确定性 Rust 单测；离线复混频 `BDS_B1I` 在 `10.23 / 4.092 Msps` 均 PASS（8 星，3D `11.6 / 11.7 m`）。
> - **Wave 7a 遗留阻塞的二次复盘根因（100% 定位）**：`GPS_L1CA` 出现 8 星跟踪但 PVT 差 `4.9–7.3 km`、`GAL_E1` 6 星跟踪 `0 PVT` 的直接原因是 [`crates/gnss-cli/src/main.rs`](../../crates/gnss-cli/src/main.rs#L403-L439) 与 [`crates/gnss-core/src/rinex.rs`](../../crates/gnss-core/src/rinex.rs#L268-L362) 中 `--retime` 全文件共用一个 `target`！宽带模式下匹配到 `args.beidou` 选择 `(lsb=8.0, offset=-14.0)`（BDT 网格 `tow = 8k + 14`），导致 **B1I 对齐 0 s 残差 ✅**，而 `8k+14` 永远不可能整除 GPS `16 s`（固定差 `2 s/6 s` → 约 `7.7 km` 轨道误差）或 Galileo `60 s`（最大差 `30 s` → ~100 km 误差 0 PVT）；该单一网格问题同样在非宽带 `Multi L1 (GPS+GAL)` 非 240 s 倍数时刻引入 GPS 隐性误差。

### 现有 3 台设备支持协议的全景闭环表（目标：单 B210 可达协议 100% 闭环）

| 协议 / 能力 | 现有设备支持情况 | 当前状态 | 剩余闭环任务与路径 |
|---|---|---|---|
| **GPS L1 C/A** (1575.42) | GNSS-SDR / UB482 / Mi 10 | ✅ **全平台静+动+900s+遮挡+爬坡已闭环**（Mi 10 以 HAL 结项） | 已完结（后续仅参与 `Multi L1` / 宽带） |
| **BeiDou B1I** (1561.098) | GNSS-SDR / UB482 / Mi 10 | ✅ **全平台静+动+900s+遮挡+TTFF+宽带B1I已闭环** | 参与 `M8-3c` 宽带三系统 |
| **GLONASS G1 C/A** (1602.0) | GNSS-SDR / UB482 / Mi 10 | ✅ **静/走停/TTFF + 900 s 高速 (`uf=0`) 全闭环**（`M9-1` 2026-12-01 收口） | 已完结 |
| **Galileo E1** (1575.42) | GNSS-SDR / UB482 / Mi 10 | 🟡 **UB482 独立定位已打通（静态 PASS / 动态 PARTIAL）**：根因是 UB482 PVT ≥5 星门槛 + 2019 固件忽略 `E16/E32` + 原默认 `2.5 Msps / gal_max_sat=8` 瓶颈；调为 `5.0 Msps / gal_max_sat=12` 后北京静态 6 星 **3D `3.3 m` PASS** (`uf=0`)，动态 7 星 **P50 `0.97 m` / 3D P95 `23.22 m` (`uf=0`)**，收敛后 389 历元 **`P95 1.31 m`**（首 25 历元 5 星 `HDOP 7.8` 致全段 `P95_h 23.06 m`） | 静态+动态主链路闭环；后续待 2019 前星数充足时段或 20.46M 降欠载后再测全段 `<15 m` |
| **Multi L1 (GPS+GAL)** (1575.42) | GNSS-SDR / UB482 / Mi 10 | ✅ 离线+UB482 动态/遮挡 PASS；`M8-3c` 每星座独立网格已根治 | 已完结 |
| **Multi L1 (GPS+GAL+QZSS)** (1575.42) | UB482 / Mi 10 | ✅ **东京真机闭环**：静态 `matched 174 / P95 h 7.00 m / 3D 14.01 m`；动态 `matched 327 / P95 1.85 / 3D 19.22`，UB482 同轮 `ephem GPS=8 + GAL=3 + QZS=3`、`used 13` | 已完结（`M9-2a`） |
| **QZSS L1 C/A 单系统** (1575.42) | UB482 / Mi 10 (`eph=0`) | 🟡 单系统两台硬件仍无独立定位；**合播路线已闭环**（`#OBSVMA` PRN34/35/36 + 持续 PVT） | 单系统归 `M6` |
| **Multi Wideband (B1I+L1+E1)** (1568.259) | 离线 3 链 / UB482 / Mi 10 旁路 | 🟡 `M8-3b` 已通 B1I (`11.6 m`)；GPS/GAL 阻塞于 `--retime` 单网格冲突 | **`M8-3c` + `M9-1`**：修网格 → 过离线 3/3 → `20.46/25 Msps uf=0` 真发 |
| **GPS L2C / BDS B2I / BDS B3I / GAL E5b / GLO G2** | GNSS-SDR PASS；UB482 需双 LO 同发或伴随；Mi 10 不支持 | 🟡 **Wave 6 实证单 B210 单发/gain 85 交接 0 观测**（仅 `G1→G2` 曾出 7 星） | **`M4-2b`**：完成 B210 全 8 频段物理回环校准；双发真机归 **`M6`** |
| **GPS L5 / GAL E5a / BDS B2a** (1176.45) | GNSS-SDR PASS；UB482 不支持；Mi 10 需 L1+L5 双 LO 辅助 | 🟡 GNSS-SDR 已测（L5/E5a）；单 B210 共 LO 物理无法与 L1 同发 | **`M4-2b`**：1176.45 MHz 物理回环校准；双机验证归 **`M6`** |
| **GPS L1C / BDS B1C / BDS B2b** | 仅代码 + 自研解码自检 PASS | ⛔ 现有 3 台物理设备均无授权/硬件支持 | **`M6`**（待 PocketSDR / UM980） |

### Wave 7b → Wave 9 执行顺序（Next Up）

1. ✅ **`[M8-3c · 已完成 96e0f52]`** 每星座独立 `--retime` 网格；离线三链 3/3（B1I 12.6 / GPS 9.4 / GAL 11.2 m）。
2. 🟡 **`[M9-1 · 部分完成 f69832e/ab8cad4/622beb3]`** GLO G1 900 s（10 Msps）`uf=0` PASS；**残留**：5 Msps 动态 `uf=1–3`、宽带 `20.46 Msps uf=8–16` 且 UB482 无可解 PVT，需继续治理（本卡保持 P0）。
3. ✅ **`[M9-2 · 已完成 2026-12-02]`** 东京 `Multi L1 (GPS+GAL+QZSS)` 静态+动态真机闭环（QZSS PRN34/35/36 + PVT）；后续复盘推翻 Wave 8 `GAL-only` 误判，确认默认升至 `5.0 Msps / gal_max_sat=12` 后 UB482 独立定位已打通（北京静态 `3.3 m` PASS / 动态收敛后 `P95 1.31 m` `partial`）。
4. **`[M4-2b · P2 · 等待方法确认]`** 用户确认台架为「USRP 与接收机同在屏蔽箱」，不做 `TX0 → ≥40 dB + DC Block → RX0` 回环；dry-run 与安全锁已验证，`--execute` 未执行。需重新定义箱内链路校准方法后再收官。
5. ✅ **`[M10-1 / M10-2 / M10-3 · 已交付 7178ddb]`** 一键实验场景模板、链路增益模式开关、`climb_m` + 剖面预览、`Multi L1` QZSS 控件修复、`/dev/shm` 与实时 `underflows` 遥测、自动轮询日志抽屉、地图实时轨迹光标、`Console.tsx` 模块拆解与 1080p 视觉精修（Web 53 单测 + build 通过）。
6. **`[M6 · P4 · 远期硬件扩展，未购置前暂缓]`** 双 LO / 第二台 SDR + PocketSDR / UM980。

---

## ✅ 已完成 / 已收口基线（Wave 1–7a Archive Summary，勿重复返工）

| 阶段 / 卡片 | 状态 | 核心交付与实测结果（详情见 `EVIDENCE_LOG.md`） |
|---|---|---|
| **`M1`** · 工程重构与 SSOT | ✅ PASS | `GNSS/` 4 目录精简、`presets/{gnss-sdr,scenes}` 分离、`status.json -> render_progress.py -> PROGRESS_TABLE.{html,md}`、`docs/AGENT_GUIDE.md` |
| **`P0-0` / `P0-0b`** · 控制面流式真值 | ✅ PASS | 多 chunk `truth.csv` 连续拼接（边界 UTC 去重 + 换行修复）、路线 0.1 s 对齐、`stream_storage=shm|disk` 暴露、`LIVE_TX_CAP_S=1800 s` |
| **`P0-1`** · GPS LNAV 历书 `δi` | ✅ 编码已修 | `crates/gnss-core/src/lnav.rs` 修复 16-bit `δi = i0 - 0.30`；Rust `269+` passed |
| **`M2`** · Mi 10 静/动/900s/TTFF | 🟡 **实质结项** | **BDS/GAL/GLO 三信号全场景闭环**（600 s + 走停 + 900 s + TTFF `3×10` **29/30=96.7%**）；GPS L1 150 s 短采证实 `eph/alm=true` 但高通 HAL `el=0/used=false`，以历史 600 s 结项；Wave 6 起转为 `phone_sidecar.py` 轻量 RF 旁路探针 |
| **`M3-1 ~ M3-5`** · UB482 静态与审计 | ✅ **3/16 主频 + 审计完成** | `receiver_probe.py ub482`；✅ GPS L1 `5.2 m`、✅ BDS B1I `4.2 m`、✅ GLO G1 `3.54 m`；`G1→G2` 13.7 s gap 带起 **7 星 G2**；Part B ICD 审计 E1/QZSS 无位级违规；**`CONFIG SIGNALGROUP` 永久禁用** |
| **`M4-1b`** · GNSS-SDR 动态验收 | ✅ **9/11 @ 15 m/s** | 平滑轨迹修复后 BDS B1I (`78.4 m`) / GAL E5A (`22.2 m`) / GPS L2C (`40.8 m`) PASS；GPS L5 (`26.2 m`) & BDS B3I (`21.6 m`) 在 8 m/s 下亦 PASS |
| **`M5-1` & `M5-2`** · 平台工程化 | ✅ **PASS** | `M5-1` Web 多 SDR 能力门禁/磁盘告警（11+ Vitest + build OK）；`M5-2` C++ `HackrfSink` 条件编译与 `sc16→sc8` CTest 完成，`uhd` 零回归 |
| **`M7-1`** · 同频多星座合播 (`1575.42 MHz`) | ✅ **PASS（离线双链）** | Rust/CLI/Backend/Web 全链路（`Multi L1 (GPS+GAL)` & `Multi L1 (GPS+GAL+QZSS)`）；120 s 复合 IQ 过 GNSS-SDR `GPS_L1CA` (`33.5 m`) & `GAL_E1` (`30.7 m`) 双链 |
| **`M7` (`M7-2`)** · UB482 增益/动态/合播/副频 | ✅ **PASS（收口）** | 增益扫描实证 `45–80 dB` 零观测 → **`85 dB` 稳定 / `89.75 dB` B1I 900 s**；城市走停 **3/3 PASS** (`P95 3.40/6.31/6.16 m`)；900 s 高速 GPS/B1I 各 `18.1 km` (`P95 1.53/2.86 m`, `uf=0`)；`Multi L1` 带起 GAL E1 (`used=15`, `GAGSV 3`)；`B1I→B3I/B2I`、`L1→L2C` 在 `85 dB` 下副频 0 观测（判单 B210/UB482 副频不可用） |
| **`M8-1` & `M8-2`** · 遮挡重捕、爬坡与双机报告 | ✅ **PASS** | 离线 `--outage 90:105` 重捕 `4732` 历元 (`31.4 m`)；真机 UB482 GPS / B1I / Multi L1 `210–230 s` 遮挡均 **`reacq_s=2.0 s`** (`uf=0`)；200 m 平滑三维爬坡 30/50 m/s `Up P95 9.38/8.20 m` (`uf=0`)；`dual_rx_report.py` 产出 B1I/Multi L1 双机对比（Mi 10 旁路实收 45.3–45.6 dB-Hz） |
| **`M4-2a`** · 回环校准工具与安全锁 | ✅ **PASS（离线+单测）** | `python/loopback_cal.py`（8 频段 dry-run、`--confirm-attenuated-loopback` 锁、纯 Python FFT/ppm）+ 3 mock/offline 单测 |
| **`M8-3b`** · 宽带偏移规划 + B1I 验证 (`8890a51`) | 🟡 **B1I PASS / L1 待 `M8-3c`** | `replan_with_baseband_offset()` + `metadata_labels()` + 3 项确定性单测；离线复混频 `BDS_B1I` PASS (`11.6/11.7 m`)；GPS/GAL 定位偏差已锁定为 `--retime` 单网格冲突 |
| **`UI-1`** · 任务台信号真值联动 | ✅ **PASS（Web 19 单测）** | `lib/signalScope.ts` 分离「正在发射 / 下次发射」；星座瓦片「发射中」标记 + 信号下拉严格过滤；RfTunePanel 增加 `45/85/89.75 dB` 增益预设 |
| **`M10-1/2/3`** · 任务台工作流、遥测与拆解 | ✅ **PASS（Web 53 单测）** | 8 个一键场景；localStorage 链路模式（85/89.75 ↔ 45）；`climb_m` + 距离/耗时/高程摘要；QZSS 东京坐标 + 25 Msps；`/quick/status` 增补 `shm_free_gb`/`underflows`/`tx_rate_msps`（+5 pytest）；顶栏 shm 胶囊、LaunchDock UF、LiveLogDrawer、地图运动光标；`Console.tsx` 1241→388 行 |

---

## 📋 Wave 7b → Wave 9 可执行任务书（Task Cards）

### `M8-3c` · 修复多星座 `--retime` 每系统独立网格并闭环宽带三链 + 真发（P0 · 当前最高优）

- **问题根因（100% 确认）**：
  - `crates/gnss-cli/src/main.rs:403-439` 为整个 `RinexNav` 计算唯一一个 `target: GpsTime` 后调用 `RinexNav::retimed_to(target)`（`crates/gnss-core/src/rinex.rs:268-362`）。
  - 宽带模式 (`--beidou --galileo --with-gps --wideband-b1i-l1 --retime`) 先匹配 `args.beidou` 选择 `(lsb=8.0, offset=-14.0)`，即 `target.tow = 8*k + 14`。
  - 由于 `14 % 8 = 6 != 0`，`8*k + 14` 永远不能被 GPS LNAV `16 s` 或 Galileo I/NAV `60 s` 整除！结果 `solve_geometry()` 使用未整除的 `eph.toe`，而电文打包时 `subframe2_data()` (`lnav.rs:198`) 强制量化到 `16 s`（误差 `2 s × 3.87 km/s ≈ 7.7 km`，与实测 `4.9–7.3 km` 吻合），Galileo `build_word()` 更对齐 `60 s` GST 网格（最大差 `30 s ≈ 100 km`，导致 6 星跟踪 `0 PVT`）。此外非宽带 `Multi L1`（`main.rs:418`）用 `lsb=60 s` 也在非 240 s 倍数 `--start` 时对 GPS 引入最多 8 s 隐性误差。
- **目标文件**：
  - `crates/gnss-core/src/{rinex.rs,beidou.rs,glonass.rs,galileo.rs}`
  - `crates/gnss-cli/src/main.rs`
- **技术与实现要求**：
  1. 新增统一网格对齐辅助函数 `align_time_to_grid(anchor: GpsTime, lsb_s: f64, bdt_offset_s: f64) -> GpsTime`（`crates/gnss-core/src/rinex.rs` 公共 helper，严禁各分支重复计算）。
  2. 在 `RinexNav` 提供每星座独立对齐接口（如 `retimed_per_system(anchor, gps_lsb_s, bds_lsb_s)` 或结构化 `RetimeGrids`），各星座对齐各自真实电文 `toe/toc/tb` LSB：
     - **GPS / QZSS**：LNAV 用 `16 s @ GPST`，CNAV/CNAV-2（`gps_l5/l2c/l1c`）用 `300 s @ GPST`；
     - **Galileo**：I/NAV（E1/E5b）用 `60 s @ GST`，F/NAV（E5a）用 `60 s @ GST`；
     - **BeiDou**：D1（B1I/B2I/B3I）用 `8 s @ BDT (-14 s)`，B-CNAV1/2/3（B1C/B2a/B2b）用 `300 s @ BDT (-14 s)`；
     - **GLONASS**：GNAV 用 `900 s @ GLOT`（保持原 `glonass::retimed_to(target, leap_seconds)` 语义）。
     - **注意**：对 `RinexNav::select_channels` / `best_*` 来说，同星座全部卫星的 `toe` 仍落在同一个对齐点上，仅不同星座间相差 ≤8–30 s 静态历元微平移，`retimed_to()` 已同步平移 `M0/omega0/i0/af0` 与 `omega_ref_tow`，故轨道几何与广播电文在任意时刻仍保持 **0.000 s 量化残差**。
  3. 保留原 `RinexNav::retimed_to(target)` 兼容现有单元测试，或作为统一底层调用。
- **验证要求与 PASS 门禁**：
  1. **Rust 单测（`cargo fmt / clippy / test`）**：新增断言测试证明任意非整除 `--start`（例如 `2026-12-01T00:00:03Z`）下，宽带与 `Multi L1` 调用 `retimed_per_system` 后：GPS `eph.toe.tow % 16.0 == 0`、Galileo `eph.toe.tow % 60.0 == 0`、BeiDou `(eph.toe.tow - 14.0).rem_euclid(8.0) == 0`，全部量化残差 `< 1e-9 s`。
  2. **离线 GNSS-SDR 三链复测（ZERO RF TX）**：生成 120 s `20.46 Msps` 宽带 IQ（`--wideband-b1i-l1 --retime`），复混频 ±7.161 MHz 并经标准抗混叠 FIR 抽取后，`BDS_B1I`、`GPS_L1CA`、`GAL_E1` **3/3 出 PVT 且 3D 误差 ≤ 100 m**（测完删 `/tmp` 大 IQ）。
  3. **真机收发验收（须在 `M9-1` 实现 `20.46 Msps uf=0` 后进行）**：屏蔽箱 `gain=85 dB`、`loop=true`、UB482 `reset + 70 s` 预热 + `phone_sidecar.py` 旁路；**`uf=0`** 下 UB482 同步输出 BDS + GPS（及 GAL），Mi 10 旁路实收三星座 C/N0 抬升。
- **止损**：若离线 GNSS-SDR GPS/GAL 在网格修复后任意一链仍错误，先用 Python 对抽取后 IQ 直接做单一星座伪距残差自检，**严禁直接真发**。
- **2026-12-01 闭环**：`retimed_per_system()` 已修；离线 120 s/20.46 Msps 复混频后 `BDS_B1I` 3D `12.6 m`、`GPS_L1CA` `9.4 m`、`GAL_E1` `11.2 m`，**3/3 PASS**；离线门禁已满足，可进入 M9-1 真发。

---

### `M9-1` · `10–25 Msps` 实时流零欠载调优、GLO 900 s 真发闭环与链路增益策略治理（P1）

- **目标文件**：
  - `cpp/gnss-tx/src/{tx_engine.hpp,tx_engine.cpp,options.hpp,options.cpp}`
  - `crates/gnss-synth/src/synth.rs`（增加最大工作线程上限参数/环境变量如 `GNSS_SYNTH_THREADS`）
  - `backend/app/services/{quick.py,defaults.py}`、`backend/tests/`
- **技术路径与实现要求**：
  1. **TX 端零欠载改造（C++）**：
     - UHD 传输缓冲优化：显式支持并调优 `stream_args`（`send_frame_size=16384` 或 USB3 实测最优、`num_send_frames=256/512`）与较大内存送样缓冲；
     - `FollowDir` 跨块无缝衔接：提前预打开下一编号 `.iq` chunk 文件句柄并在后台完成首段 prefill，避免切块瞬间阻塞 `tx_stream->send()` 触发 `U`（GLO 900 s 10 Msps 70 s 切块点正好曾出 `uf=4`）；
     - 将 CTest 覆盖非硬件逻辑的帧缓冲/preopen 逻辑。
  2. **CPU 竞争隔离（Rust + 后端）**：流式持续生成模式下限制 `gnss-sim` `MAX_WORKERS`（如留 2–4 核给 UHD TX 线程，或后端以可控并发/nice 启动子进程），防止 `20.46/25 Msps` 生成抢占导致 TX 欠载。
  3. **真实收发验收**：
     - **UB482 GLO G1 900 s 高速 (`10 Msps`, `25 m/s`)**：`stream_storage=shm`，**`underflows=0`**，UB482 `P95 h ≤ 15 m`、`3D ≤ 30 m`、速度 RMSE `≤ 1.5 m/s`；
     - **宽带 `20.46 Msps`（及探索 `25 Msps`）≥180 s 持续流**：确认 **`underflows=0`**；若物理 USB3/主机在 `25 Msps` 下仍边界抖动而 `20.46 Msps / MCR 40.92 MHz` 稳定 `uf=0`，则将后端 `Multi Wideband` 默认流档锁定为 `20.46 Msps / MCR 40.92 MHz`（`MCR 40.92 MHz` 同时完美满足 20.46 Msps 整数分频）。
  4. **增益链路策略治理**：不破坏无衰减近场防饱和默认（`45 dB`），在后端配置/preset 中清晰暴露两种 RF 链路模式（`shield_box` `85 dB / B1I 900s 89.75 dB` vs `near_field` `45 dB`），供 Web 控制台持久化切换。
- **2026-12-01 进展**：TX 预打开/帧缓冲 + 12 线程生成已落地，CTest 通过；GLO G1 900 s（10 Msps）真发 **`uf=0`**、900/900 历元、P95 6.67 m / 3D 10.31 m / 速度 0.14 m/s → PASS；宽带 20.46 Msps 三轮 `uf=15/44/8`，Mi 10 旁路见 BDS+GPS+GAL（C/N0 40–46.6），但 UB482 仍无 PVT，按止损保留。

---

### `M9-2` · 当前设备剩余协议真发收官（东京 QZSS 合播 + UB482 GAL-only 对照）（✅ 已完成 2026-12-02）

- **`M9-2a` · 东京场景 `Multi L1 (GPS+GAL+QZSS)` 真实收发验证**：✅ **PASS**
  - 东京 `35.6762, 139.6503, 40`、`1575.42 MHz`、`5.0 Msps / 40 MHz`、`gain=85 dB`、`loop=true`、`reset + 70 s` 预热。
  - dry-run：QZSS 6 颗可见（194/196/199/200 仰角 40.5–64.7°）；strict 与 `--qzss-ignore-health` **通道集完全相同**（strict 触发台架兜底 `using 6`），本场景不需要该开关。
  - 静态 180 s（`s_042228`）：`matched 174`、P50 2.32 m、**P95 7.00 m / 3D 14.01 m**、速度 0.011 m/s；`#OBSVMA` QZSS PRN 34/35/36 = 170/174/128；Mi 10 旁路 **GPS 8 / GAL 4 / QZS 3**（C/N0 45.5）。
  - 动态 `urban_stop_and_go` 400 s（`s_011625` 收口）：`used 13 / HDOP 0.9`，`ephem GPS=8 + GAL=3 + QZS=3`，**matched 327**、位移 1061.8 m、**P95 1.85 m / 3D 19.22 m**、速度 0.74 m/s；`dual_rx_report.py` Overall **PASS**。
  - 未达项：`underflows` 静态 2 / 动态 1（两次尝试均 1），归 `M9-1`。
- **`M9-2b` · UB482 `Galileo E1 only` 动态对照**：✅ **终判完成**
  - 5.0 Msps：跟踪 4 星、`GALEPHEMA=4`、`$GAGSV` GAL=4、C/N0 max 47.0，但 `BESTPOSA=INSUFFICIENT_OBS/NONE (svs=4, soln=0)` → **无 PVT**。
  - 20.46 Msps：`uf=16`，`OBSVMA=0`、`GALEPHEMA=0`。
  - 结项：`GAL E1 在 UB482 上可独立跟踪/解星历，但定位必须由 GPS（合播）带起`；`status.json` `gal_e1.ub482.dynamic = fail`（伴随依赖），合播路径已由 `M9-2a` 证明稳定。

---

### `M4-2b` · B210 TX→RX 全 8 频段传导回环物理校准（P2 · 等待方法确认，未执行）

- **前置硬条件**：用户亲手确认 **`B210 TX0 → ≥40 dB 固定衰减 + DC Block → B210 RX0`** + FPGA MD5 校验通过 (`f8a3511c7a2a5d13ed07a494b49c874e`)；先 `--dry-run` 再执行：
  ```bash
  python python/loopback_cal.py --execute --confirm-attenuated-loopback --out-json cal/b210_2548123.json
  ```
- **2026-12-02 状态**：已跑默认 dry-run（8 频段：1176.45 / 1207.14 / 1227.60 / 1246.0 / 1268.52 / 1561.098 / 1575.42 / 1602.0 MHz，`fs 2 Msps`、`tx 35 / rx 35 / att 20`）；`--execute` 未带确认时 **REFUSED exit=2**（未触碰 USRP）。用户说明现台架为「USRP 与接收机同在屏蔽箱」，**不做 TX0→RX0 物理回环** → 本卡保持 `pending`，需另行定义箱内链路校准方法（整链观测 ≠ 射频端口校准）。
- **意义**：对单台 B210 共本振或无对应硬件接收机覆盖的频段，完成真实 B210 射频端口输出功率平坦度（dBFS）、SNR 与 TCXO 频偏（ppm）物理实测闭环（`cal/*.json` 按红线不入库，结论写入 `EVIDENCE_LOG.md` 与 `HARDWARE_AND_SAFETY.md`）。

---

### `M10` · Web 控制台界面美化、人机交互优化与全功能调优（✅ 已交付 2026-12-01 · `7178ddb`）

> **交付摘要**：8 个一键场景模板；localStorage 持久化链路模式（屏蔽箱 85/89.75 dB ↔ 近场 45 dB，切信号保持）；`climb_m` 透传与总距离/耗时/高程摘要；QZSS 健康位放宽到 `signal.includes('QZSS')` + 东京一键坐标；25 Msps 默认档与宽带中心/采样率/`/dev/shm` 校验统一收敛到 `deviceCapabilities.ts`；`/quick/status` 增补 `shm_free_gb`、`underflows`、`tx_rate_msps`（仅读 `tx.log` 末 40 行）+ 5 项 pytest；顶栏 `/dev/shm` 胶囊、`LaunchDock` `UF: 0/N`、1.5 s 轮询 `LiveLogDrawer`、地图运动光标与速率/海拔 HUD；`Console.tsx` 1241→388 行（hooks + 4 个子组件），Jobs 产物抽屉内联预览；Dashboard 仅保留系统自检（FPGA/USB/磁盘/门禁），不展示测试台设备清单；Web 53 单测 + build 全绿。

#### `M10-1` · 任务台工作流提效、快捷场景模板与参数闭环
- **现存痛点**：切换实验场景需要重复手工填写坐标/信号/增益/`climb_m`/遮挡窗；更换信号会调用 `applyProfile` 把增益重置回 `45 dB`（在屏蔽箱链路上误操作即 0 观测）；`RoutePanel.tsx` 缺少后端已支持的 `climb_m`；`RfTunePanel.tsx` 只在 `QZSS L1 C/A` 才显示 `--qzss-ignore-health`，选 `Multi L1 (GPS+GAL+QZSS)` 时找不到该开关；`Console.tsx` 默认弹窗下拉缺 `25 Msps`。
- **目标文件**：`web/src/pages/Console.tsx`、`web/src/components/console/{RoutePanel,RfTunePanel,SignalPickerCard}.tsx`、`web/src/lib/{api,deviceCapabilities,presets}.ts`（可新建 `presets.ts`）。
- **实现要求**：
  1. **一键场景模板条（Scenario Quick-Presets）**：在任务台顶部或信号卡下方提供精炼的快捷模板切换（如「内罗毕·城市走停」「北京·B1I」「东京·QZSS 合播」「莫斯科·GLO」「900s 高速巡航」「隧道遮挡 210:230」「200m 平滑爬坡」「宽带 B1I+L1+E1」），点击即原子化填充 WGS84 坐标/路线参数/信号/`climb_m`/`outage_windows`（保留手动撤销/编辑权）。
  2. **持久链路增益模式（RF Link Mode）**：增加「屏蔽箱传导 (`85 dB` / B1I 长跑 `89.75 dB`)」vs「近场直连 (`45 dB`)」全局偏好切换；切换信号时遵循当前链路模式，防止回落 `45 dB` 造成零观测误会，同时保留滑块和 `45/85/89.75` 快捷按钮。
  3. **路线 `climb_m` 与剖面**：在 `RoutePanel.tsx` 高级运动参数区接入 `climb_m`（-5000..5000 m，步进 10 m）并透传 `/api/v1/quick/start`；路线预览区补充简洁的总距离 / 预计耗时 / 高程变化摘要。
  4. **QZSS 与宽带校验闭环**：`RfTunePanel.tsx` 中将 `isQzss` 放宽为 `signal.includes('QZSS')`，并给出「东京一键坐标 (`35.6762, 139.6503`)」辅助按钮；选 `Multi Wideband` 时按 `deviceCapabilities.ts` 统一提示中心 `1568.259 MHz`、`20.46/25 Msps` 与 `/dev/shm >= 13 GB`；默认值弹窗补全 `25 Msps (MCR 50)` 与 `20.46 Msps`。

#### `M10-2` · 实时发射遥测、/dev/shm 状态护航、实时日志抽屉与地图运动回显
- **现存痛点**：用户发射 `10/20.46/25 Msps` 期间只能在事后查服务器 `tx.log` 看是否 `underflow`；顶栏只显示磁盘容量看不到 `/dev/shm` 余量；弹窗看日志会打断地图与参数视角；动态发射中地图静止看不出仿真车此刻跑到哪一段。
- **目标文件**：`backend/app/api/quick.py` & `services/quick.py`、`web/src/{App.tsx,styles.css,lib/api.ts}`、`web/src/components/console/{LaunchDock.tsx,ConsoleMap.tsx,LiveLogDrawer.tsx}`。
- **实现要求**：
  1. **后端轻量遥测扩展**：`GET /api/v1/quick/status` 增补 `shm_free_gb` 与当前会话 `underflows` / `tx_rate_msps`（实时解析最新 `tx.log` 中的 underflow 计数或末行状态，保持 O(1) 轻量；仅加可选字段，零破坏现有契约）。
  2. **顶栏与发射坞可视化告警**：`App.tsx` 顶栏新增 `/dev/shm` 容量胶囊（`< 13 GB` 橙色预警提示高速流将回落磁盘）；`LaunchDock.tsx` 发射中实时显示 `UF: 0`（绿色）或 `UF: N`（红/橙告警），同步保留 `SHM tmpfs / 磁盘 tmp` 徽标。
  3. **自动轮询实时日志抽屉（LiveLogDrawer）**：把静态 `Modal` 升级为可折叠侧抽屉/底部面板，支持 `1.5 s` 自动跟随刷新开关、关键字筛选、`ERROR/WARN/UNDERFLOW` 彩色高亮与一键复制。
  4. **地图仿真轨迹实时位置指示**：当 `mode === 'route'` 且正在发射时，按 `tx_elapsed` 与 `route_hold_s` + `previewMotion` 时间轴在 `ConsoleMap.tsx` 上平滑插值绘制当前运动点光标及实时速率/海拔小徽标。

#### `M10-3` · 视觉系统精修、`Console.tsx` 模块化拆解与跨页联调闭环
- **现存痛点**：`Console.tsx` 高达 1241 行且右侧栏堆叠三块卡片在小屏/1080p 下出现套娃滚动条；16 信号卡片缺乏硬件就绪标签（哪些 UB482 可直接用、哪些需离线/待 M6）；`Jobs` 页缺少直接摘要预览。
- **目标文件**：`web/src/{pages/Console.tsx,pages/Dashboard.tsx,pages/Jobs.tsx,theme.ts,styles.css}`、`web/src/components/console/*`、`web/src/lib/__tests__/*`。
- **实现要求**：
  1. **工程布局与滚动优化**：合理梳理左右分栏与右侧 `Flex/Sticky` 布局——把右侧高密度参数收拢至固定顶卡（信号+模式）+ 自适应中部 Tab 区（定位点/运动 · 仿真时间 · 射频/遮挡）+ 吸底固定 `LaunchDock`，确保 **1366×768 / 1920×1080 标准桌面视口下无需整页纵向乱滚、且无右侧多重嵌套滚动条**。
  2. **精炼工程控制台视觉与微交互**：统一卡片圆角/边框/留白、`tabular-nums` 等宽数字、发射状态呼吸动效与禁用原因可读 Tooltip；在 `SignalPickerCard` 下拉选项中按设备适配度标出清晰微标签（如 `主真机已通` / `合播支持` / `离线/自检`）。
  3. **`Console.tsx` 瘦身**：抽取场景默认值同步/模板应用/会话管理为干净 custom hooks 或纯 helper，单一页面文件降至 `<= 450` 行且零逻辑重复。
  4. **运维页体验增强**：`Dashboard.tsx` 新增 B210 / UB482 / Mi 10 测试台链接提示与 FPGA 备份/安全检查摘要；`Jobs.tsx` 抽屉直接预览 `manifest.json` / `truth.csv` 关键行而不用先下载。
  5. **测试与构建门禁**：`npm --prefix web test`（含新增 `presets`/`telemetry`/`climb_m`/`qzss` 单测）+ `npm --prefix web run build` 零报错；对应后端新增字段补全 pytest 断言。
- **交付验证（2026-12-01）**：`npm --prefix web test` **53 passed**（新增 presets / linkMode / climb_m / QZSS / telemetry / geo 共 34 条）；`npm run build` OK；`Console.tsx` **388 行**；后端 `tests/test_quick_telemetry.py` 5 条通过；`/quick/status` 旧字段契约不变（新字段可选）。

---

### `M6` · 硬件扩展阶段（P4 · 未购置新硬件前暂缓）

1. **第二台 SDR / 共时钟双 LO**：真双频同发 **`L1+L5`** / **`E1+E5a`** / **`B1I+B2a`**，以及 **`B1I+B3I`** / **`B1I+B2I`** / **`G1+G2`** / **`L1+L2C`** / **`E1+E5b`** 实测 UB482 与 Mi 10。
2. **新接收机（PocketSDR / Unicore UM980 / Septentrio）**：对已完成自检的 **`GPS L1C`**、**`BeiDou B1C`**、**`BeiDou B2a`**、**`BeiDou B2b`** 做外部接收机端到端静态与动态 PVT 验证。
