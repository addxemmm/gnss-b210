# 可执行开发与验证任务卡 (`BACKLOG.md`)

> **当前硬件资产边界（2026-12-23 · 基线 `a64bc5d` · Wave 19–20 归档 & 双语开源发布）**：聚焦 **1× USRP B210 mini (`serial=2548123`, 单 TX LO / 56 MHz 瞬时带宽，与接收机同处屏蔽箱)** + **Unicore UB482 (`COM5 @ 115200` / TCP `5001` · `R3.00Build20655` 2019 固件 · 主验证板)** + **Xiaomi Mi 10 (`e03e3272` · 历史全场景已结项，当前任 `phone_sidecar.py` 轻量 RF 旁路探针 · `GNSScope 1.3.1`)**。第二台 SDR / PocketSDR / UM980 未购置接入前，原 `M6` 长期保留；`iPhone SE 2` 与 Mi 10 支持重合，不单独纳管。
>
> ### 🔁 任意 Agent 收尾强制同步协议（Done-Means-Documented & Synced）
> **不论使用 Antigravity / oh-my-pi (`omp`) / OpenCode / DeepSeek / Claude Code / Codex，每完成一项功能开发、Bug 修复或真机实测，收尾前必须同步完成以下 5 步，否则不算完成**（改动与技术手册同步映射见 [`../AGENT_GUIDE.md`](../AGENT_GUIDE.md)）：
> 1. **确认硬件安全**：若启动过任何发射，调用 `POST /api/v1/quick/stop`，确认服务器 `pgrep -a gnss-tx` 为空（`NO_TX`）。
> 2. **补全技术文档与证据**：按 [`../AGENT_GUIDE.md`](../AGENT_GUIDE.md) 映射表补全受影响的 `handbook/*.md` / `testing/VALIDATION_SOP.md` / `presets/README.md`，并将实测数据、采样率、误差、`underflows` 与根因记入 [`../testing/EVIDENCE_LOG.md`](../testing/EVIDENCE_LOG.md)。
> 3. **更新进度数据源**：更新 [`status.json`](status.json)（信号状态/备注、`test_counts`、里程碑、`changelog`、**`next_up`**、`git_baseline`），随后执行 `python python/render_progress.py` 与 `python python/render_progress.py --check` 自动刷新 [`PROGRESS_TABLE.html`](PROGRESS_TABLE.html) 与 [`PROGRESS_TABLE.md`](PROGRESS_TABLE.md)。
> 4. **更新本任务书**：在 `BACKLOG.md` 勾选已完成任务卡、写入最新实测数值，并刷新下方 **「🎯 当前状态与立即可执行的下一步（Next Up）」**（若本地存在未入库的 `AGENTS.md`，一并更新其当前基线指针）。
> 5. **校验、汇报与双端推送**：跑通对应单测，在回复中列出本次同步的文档清单，并按 Conventional Commits 提交至 `main`、推送 `origin main`（GitHub）与 `deploy main`（Linux 服务器）。
>
> **止损与安全铁律**：
> - 同一项实测/编译错误**连续失败 2 次**或与预判矛盾时，**立即停止发射、保存原始日志并向用户汇报根因**，禁止盲目改写核心协议或重复试错。
> - **BlackSDR B210 mini FPGA 红线**：`/usr/share/uhd/images/usrp_b210_fpga.bin` MD5 必须恒为 `f8a3511c7a2a5d13ed07a494b49c874e`，严禁运行 `uhd_images_downloader` 或升级 `uhd-host`。
> - **UB482 配置红线**：严禁执行 `freset`、随意执行 `saveconfig` 或执行 `CONFIG SIGNALGROUP`；切换信号/重发前须做非破坏性 `reset` + `70 s` 预热；屏蔽箱链路稳定增益为 **`gain=85 dB`**（B1I 900 s 长跑 **`89.75 dB`**；宽带多星功率稀释亦须试 **`89.75 dB`**），近场安全基线默认 `45 dB`。
> - **严禁在未确认物理衰减连接（≥40 dB 传导/屏蔽）和 FPGA MD5 时开启真实发射（`--tx` / `tx=true`）。**

---

## 🎯 当前状态、设备协议全景矩阵与总计划（Wave 12 收口 → Wave 13）

> **当前基线（2026-12-03 · `df5c26b`）**：Rust `277` / Backend `255` / Python `112` / Web `59` + CTest `3/3` 全绿（`scripts/check_all.sh` 9/9 PASS）· 服务器 `NO_TX` / `/dev/shm 16G` · `PROGRESS_TABLE.html` 已区分「接收端不支持」与「发送端受限 / 单LO受限」。
> - **Wave 12 核心突破（`df5c26b` 已合并收口）**：
>   1. **`M12-1` ✅（不中断在线调增益 & 箱内线性扫频）**：`SdrSink::set_tx_gain()` + `--control-file`（100 ms `GainControl` 线程，热路径零文件调用）+ `POST /api/v1/quick/gain`（原子写/409 归属/审计/停发清理）；`box_link_cal.py` 单会话 85→50 dB 扫频 4 频段全程 **`uf=0 / stalls=0`**，真实起锁门限 **60 dB**、C/N0 斜率 **0.55–1.00 dB/dB**。
>   2. **`M12-2` ✅（宽带动态 & GAL 900 s / 遮挡满贯）**：宽带 20.46 Msps 北京动态 **`uf=0`**、matched **571**、位移 1337.6 m、**`P95 4.00 / 3D 11.35 m`**、`ephem GPS16+BDS10+GAL5`；GAL 900 s 高速 **`uf=0`**、matched **1025**、22.2 km、**`P95 1.95 / 3D 12.13 m`**、速度 0.32 m/s；GAL 210–230 s 遮挡位置门禁全过，`reacq=29–44 s`（I/NAV 30 s 固有下限，正式定论 GAL-only 建议 `reacq ≤ 60 s`）。
>   3. **`M12-3` ✅（台架产品化）**：`GET /api/v1/bench/preflight` + `GET /api/v1/bench/truth/{run|job}/{id}`（≤300 点，防穿越）；Web 顶栏「台架体检」胶囊、发射中在线调增益滑块、`STALL` 徽标、宽带三维动态预设（89.75 dB + 13 GB shm 拦截）、Jobs `TruthSpark` 迷你图（10 个预设，59 Vitest）。
>   4. **`M12-4` ✅（全栈门禁）**：`scripts/check_all.sh`（`--skip-web` / `--quick`），9 阶段全绿。

### 现有 3 台设备支持协议的全景闭环表（现状 `df5c26b`）

| 协议 / 能力 | 现有设备支持情况 | 当前状态 | 剩余闭环任务与路径 |
|---|---|---|---|
| **GPS L1 C/A** (1575.42) | GNSS-SDR / UB482 / Mi 10 | ✅ **全平台静+动+900s+遮挡+爬坡已闭环** | 已完结 |
| **BeiDou B1I** (1561.098) | GNSS-SDR / UB482 / Mi 10 | ✅ **全平台静+动+900s+遮挡+TTFF+宽带B1I已闭环** | 已完结 |
| **GLONASS G1 C/A** (1602.0) | GNSS-SDR / UB482 / Mi 10 | ✅ **静/走停/TTFF + 900 s 高速 (`uf=0`) 全闭环** | `M13-2` 可选评估 GNAV 字 6–15 历书 |
| **Galileo E1** (1575.42) | GNSS-SDR / UB482 / Mi 10 | ✅ **三平台静+动+900s (1.95 m)+遮挡 (reacq 29–44 s) 全档案齐套** | `M13-2` 可选验证 E1-C `π` 相偏置离线 A/B |
| **Multi L1 (GPS+GAL)** (1575.42) | GNSS-SDR / UB482 / Mi 10 | ✅ **离线+UB482 动态/遮挡 PASS** | 已完结 |
| **Multi L1 (GPS+GAL+QZSS)** (1575.42) | UB482 / Mi 10 | ✅ **东京静/动真机双 PASS**（静态 7.00 m / 动态 1.85 m / 5M `uf=0` `2.75 m`，PRN34/35/36 全见） | 已完结 |
| **Multi Wideband (B1I+L1+E1)** (1568.259) | 离线 3 链 / UB482 / Mi 10 旁路 | ✅ **20.46 Msps 静+动双 PASS (`uf=0`)**（静 `used=23`；动 `matched=571 / P95 4.00 / 3D 11.35 m`；`M13-3` 在线调增益 `uf=0` `2.83 m` PASS；33 块 961 s 精度 `6.18 m`、`uf=5` 裕量见证据） | `M13-1/2` ✅；`M13-3` PARTIAL 归档；下一步 **`M13-4`** |
| **L2C / B2I / B3I / E5b / G2** & **L5 / E5a / B2a** | GNSS-SDR PASS；单 B210 单 LO 不可与 L1 双发 | 🟡 硬件物理边界已实证（`G1→G2` 7 星，`B1I→B3I/B2I`、`L1→L2C` 0 观测） | 真双发长期留 **`M6`**；日常看板标为「发送端受限 / 单LO受限」 |
| **GPS L1C / BDS B1C / BDS B2b** | 无现有接收机/授权支持 | ✅ 代码 + 自研解码自检 PASS | **`M6`**（接收端不支持，待 PocketSDR / UM980） |

### Wave 14–17 深化演进顺序（Next Up · AGY 规划审查 + `omp` 执行验证 · 详情见 [`WAVE14_17_ROADMAP.md`](WAVE14_17_ROADMAP.md)）

1. **`[M14-1 · P0 · ✅ 已完成 2026-12-04 · 纯软件 NO_TX]`** **Rust `gnss-synth` 热循环 2.3–2.7× 提速与并行几何/直写（`omp` 执行 + AGY 审查）**：`rng.rs` 改 ZIGNOR Ziggurat 快正态采样、`synth.rs` 改 1 ms `f32` 蓄积/12 倍频 LUT/持久线程池/Unix `pwrite` 直写、`plan.rs` 改毫秒级并行几何；30 s `20.46M` `/dev/shm` `26.50→11.1 s`（磁盘 `9.30 s`, **2.5×**），`25M` `/dev/shm` `31.25→13.5 s`（磁盘 `10.68 s`, **2.7×**），输出 SHA 与 AGC 逐位不变，GNSS-SDR 5/5 PASS，`cargo test` **281 passed**。
2. **`[M14-2 · P1 · ✅ 已完成 2026-12-04 · 纯软件 NO_TX]`** **C++ `gnss-tx` UHD RT 线程优先级与启动超时分离（`omp` 执行 + AGY 审查）**：启用 `uhd::set_thread_priority_safe(1.0F, true)` 并分离 `startup_timeouts`（`--start-delay + 2.0 s` 窗口）与稳态 `send_timeouts`，补齐 `test_tx_stats`；`-Wall -Wextra` 0 警告、CTest 4/4 PASS、`test_quick_telemetry/gain` 13 passed、`NO_TX`（RT 实机日志与 `startup_timeouts` 首行待 `M14-3` 复核）。
3. **`[M14-3 · P0 · 🟡 PARTIAL 收口 2026-12-04 · 授权屏蔽箱真发 + Phase 1 加固]`** **`25 Msps` 转正突破 + Round 2 RT 退化定位与防呆加固**：`14-3C` 达成 **`25 Msps / MCR 50 MHz` `333.63 s uf=0 / 3D 1.5 m / used=13`**（仅 `OBSVMA_max=14 < 16`）；`14-3B` Round 1 跑满 `1005.97 s / 36 块`（`matched=785 / P95 3.23 m`, `uf=2`）；Round 2 实测揭示仅主发送线程开 `RTPRIO=99` 抢占 USB 线程导致退化（`3B uf 2→24`）。已落地 `gnss-tx --realtime` 默认关闭、`install.sh` 自动 `restart`、`bench_preflight` `usb3_5000m` 硬阻断，待后续有条件开启内核 `isolcpus` 后再追 20.46M `uf==0`。
4. **`[M15-1 · P1 · ✅ 已完成 2026-12-04 · NO_TX 纯软件 + GNSS-SDR 4/4 PASS]`** **可选 Klobuchar 电离层 + Saastamoinen 对流层物理模型**：新增 `atmo.rs`，`code_delay` 加电离层/对流层、`carrier_delay` 减电离层（默认全 `off` 逐位不变），写入 LNAV SF4 Page 18 与 `manifest.json`；Rust **`300 passed`**，GNSS-SDR 4/4 PASS 且 6 位小数末 10% 3D 收敛至 **`1.57 m` (GPS)** / **`0.63 m` (GAL)**。
5. **`[Phase 2 / M17-UI · P1 · ✅ 已完成 2026-12-04 · NO_TX]`** **Web UI 专业仪器控制台大改版 & 后端 `M15-1` 透传 / `/bench/skyplot`**：深/浅双主题与等宽遥测字体、顶部硬件安全光带（FPGA/USB3 5000M/shm/Ctrl+Shift+X 急停）、`SkyplotCard` + `RfBandBar`、4 工作区导航 + 8 页 `React.lazy` & `manualChunks` 拆包（`index.js` `2.62 MB → 118.26 kB`）、`RfTunePanel` `M15-1` 控面、`/quick/start` 与 `jobs.py` 透传 `iono_model`/`tropo_model`，以及 `GET /bench/skyplot`；Backend **279 passed** / Web **67 passed**。
6. **`[M15-2 · P1 · ✅ 已完成 2026-12-04 · NO_TX]`** **城市峡谷遮蔽、2-Ray 多径与可控干扰注入**：新增 `crates/gnss-synth/src/impairments.rs` 与 `--elev-cn0-model` / `--mask-sector` / `--multipath` / `--jammer`，默认 `off` SHA-256 逐位一致；Rust **`312 passed`**（0 警告），GNSS-SDR 90 s 18 dB 带限干扰窗 A/B 压低 C/N0 至 `36.4 dB-Hz` 且出窗恢复 PASS，`clipped=0`（下一步接 **`M15-3`** 屏蔽箱双机实测）。
7. **`[M16-1 / M16-2 · P1 · ✅/🟡 收口 2026-12-04 · NO_TX + ADB]`** **小米 10 `GNSScope 1.3.0` + UB482 `#OBSVMA`/`#BESTVELA` 残差工具链**：`GNSScope 1.3.0`（`CLEAR_AIDING` + gated `GnssMeasurementsEvent`/AGC）已签名编译并装入 `e03e3272` 且通过无重启清辅助/tag/`MEASURE status=1` 自检（实机 `measurement`/`agc_db` 待 **`M16-3`** 有信号窗口补采）；`phone_sidecar.py`（13 passed）与 `obs_quality.py` + `receiver_probe --bestvel`（21 passed，Python 合计 **150 passed**）已完成，实测回放 `m14_3b/3c_ub482.nmea` 通过。
8. **`[M17-1 / M17-2 · P2 · ✅ 已完成 2026-12-04 · NO_TX]`** **Web 物理损伤控面、Dual-RX 三曲线叠绘与 `bench_suite.py` 自动回归**：后端 `quick.py`/`jobs.py` 透传 `M15-2` 损伤与 422 校验 + `GET /api/v1/bench/dual-rx`（Backend **`316 passed`**）；前端折叠损伤卡、3 曲线 `TruthSpark` 与 Storage Dual-RX 卡（Web **`87 passed`**，0 TS 错误，`index.js` `125.64 kB`）；`python/bench_suite.py` 默认 `--dry-run`、强制 `--confirm-shielded-bench`、2 次连败止损与 HTML/MD/`dual_rx_latest.json` 报告（Python **`167 passed`**）。
9. **`[M16-3 · P1 · ✅ 已完成 2026-12-18 · 授权屏蔽箱双机实测 + Wave 18 复算]`** **小米 10 `GNSScope 1.3.0` 宽带全 3D Fix + 原始观测/AGC + UB482 `#OBSVMA`/`#BESTVELA` 残差与 `/bench/dual-rx` 上线**：`M16-3A`（20.46M 宽带）Mi 10 冷启动 `36.3 s` 3D Fix、`used=19/27`（首试 `26/28`）、三大星历全解、`131` 测量历元、`agc=-15.77 dB`，UB482 `3D 2.59 m`、`v_h_rms=0.018 m/s`、修复星钟/ISB 后伪距 **`0.310 m`** / 多普勒 **`0.0290 m/s`**；`M16-3B`（10 m/s 动态牵引）UB482 `P95=3.393 m / psr=0.284 m`、Mi 10 `P95=8.469 m` 并上传真实 `dual_rx_latest.json` 点亮 `/bench/dual-rx`。
10. **`[Wave 18 · P0 · ✅ 已完成 2026-12-18 · NO_TX]`** **代码质量与架构瘦身 4 路收口**：移除 `echarts` 缩减 Web 体积 `38%`（`2.71 → 1.68 MB`、Vitest **98**）、拆解 `plan.rs`/`lib.rs`（`rf.iq` SHA-256 逐位一致，Rust **312** / `bench_wideband_throughput` `14.34×`）、拆分 `quick.py` 并清零 `ruff`（Backend **321**）+ 加固 `usb3_5000m`、升级 `phone_sidecar.py` 单会话按需 `adb pull`（`<1 s`，Python **176**）。
11. **`[Wave 19 · P1 · ✅ 已完成 2026-12-18 · NO_TX]`** **功能丰富度跃迁 4 路并行收口**：Rust 引擎新增 `--multipath-sv`、`--horizon-profile`（360° 回绕）、C² 平滑 `--spoof-ramp`（默认 SHA-256 逐位一致，90 s GNSS-SDR `+100.95 m` 牵引不断锁，Rust **`322 passed`**）；Python/Backend 新增 `track_io.py`、`scenario_dsl.py` 与 `POST /tracks/import` + `GET /tracks/dual-rx.kml`（Python **`235 passed`** / Backend **`342 passed`**）；Web 新增离线 GPX/KML/NMEA 导入、损伤一键预设、Dual-RX 对比表与 KML 导出（Web **`117 passed`**）；`gnsscope 1.3.1` 拆出 3 个模块并签名构建 APK（ADB 安装待 `e03e3272` 授权）。
12. **`[M15-3 · P1 · 🟡 PARTIAL 已实测归档 2026-12-18]`** **Wave 20 · 屏蔽箱双机物理损伤对抗基准（`M15-3A/B/C` + `W20-4 --spoof-ramp`）**：4 轮授权真发全部 `uf=0 / stalls=0 / NO_TX`，UB482 定量数据完整 PASS（大气 A/B 伪距 `0.236 → 0.154 m`、`#BESTVELA 0.014 m/s`；城市峡谷滚降 `−2.66 dB`；两级干扰 `+12/+22 dB` 192/192 不断锁；`C² --spoof-ramp 75:45:120:0:0` 平滑牵引 `+121.98 m`、峰值 `4.999 m/s`、`#BESTVELA 0.010 m/s`）；**遗留待办**：排查 Mi 10 (`GNSScope 1.3.1`) 全 4 轮 `0 fix / 0 measurement`（`MEASURE status=1` 无事件，`eph=false`；单文件 pull `0.066 s` 已验），以及修复 `obs_quality.py --rinex` `_wrap_tk` 仅回绕 1 周的问题。
13. **`[M6 · P4 · 远期硬件扩展，未购置前暂缓]`** 双 LO / 第二台 SDR + UM980 / 10 MHz GPSDO / 程控衰减器。

#### Wave 13 收口摘要（`M13-1 ✅` · `M13-2 ✅` · `M13-3 🟡 PARTIAL` · `M13-4 ✅` · 基线 `e86b855`）

1. **`[M13-1 · ✅]`** 宽带默认统一至 `20.46 Msps / MCR 40.92 MHz / 89.75 dB`，`TruthSpark.tsx` 接入 `Jobs`/`Storage`，`telemetry.ts` 补齐 `sourceStalls`/`gainOnline`（`713e153`）。
2. **`[M13-2 · ✅]`** `E1-C π` 离线 6/6 + UB482 4 臂 C/N0 等价（暂留 `0.0` 待 `M6`）；`GNAV` 字 6–15 确认为 `nA=0/C=0` 合规空占位；`25 Msps / MCR 50` UB482 `3D 5.45 m` PASS 但 30 s 合成 `30.94 s` 暂作短时档（`71311ee`）。
3. **`[M13-3 · 🟡 PARTIAL]`** `3B` 在线调增益 `uf=0` 全 PASS（`P95 2.83 m`）；`3A`（`P95 3.85 / Up 18.70 m`）与 `3C` 961 s / 33 块 `shm` 循环（`P95 6.18 m / 20.19 km`、`stalls=0`）精度PASS，因 30 s 合成占 `29.25–29.83 s` 现 `uf=1/5` 已转 **`M14-1`~`M14-3`** 闭环（`dc98948`）。
4. **`[M13-4 · ✅]`** 新增 `test_repo_consistency.py`（+8 校验）、加固 `scripts/check_all.sh`（`--log`/跨平台探测）、`gnav.rs` 字 6–15 占位回归测试，服务器 9/9 全绿（`e86b855`）。

---

## ✅ 已完成 / 已收口基线（Wave 1–11 Archive Summary，勿重复返工）

| 阶段 / 卡片 | 状态 | 核心交付与实测结果（详情见 `EVIDENCE_LOG.md`） |
|---|---|---|
| **`M1` / `P0-0` / `P0-1`** | ✅ PASS | 仓库重构与 SSOT；控制面流式 `truth.csv` 拼接 + 0.1 s 对齐；GPS LNAV 历书 `δi = i0 - 0.30` 修复 |
| **`M2`** · Mi 10 全场景 | 🟡 **实质结项** | BDS/GAL/GLO 600 s + 走停 + 900 s + TTFF 3×10 **29/30=96.7%**；GPS HAL 限制作结项；Wave 6 起任 `phone_sidecar.py` 旁路探针 |
| **`M3` / `M4-1b` / `M5`** | ✅ PASS / 收口 | 4/16 主频可测（GPS 5.2 / B1I 4.2 / GLO 3.54 / GAL E1 3.3 m）；GNSS-SDR 9/11 @ 15 m/s + L5/B3I @ 8 m/s；Web SDR 门禁 + `HackrfSink` 条件编译 |
| **`M7` / `M8-1` / `M8-2`** | ✅ PASS | 增益门限 85/89.75 dB 标定；UB482 走停 3/3 + GPS/B1I 900 s `uf=0` + GPS/B1I/Multi L1 遮挡 `reacq 2.0 s` + 200 m 3D 爬坡 30/50 m/s + 副频交接边界终判 |
| **`M8-3b` / `M8-3c`** | ✅ **离线 3/3 PASS** | `replan_with_baseband_offset()` + `metadata_labels()` + `RinexNav::retimed_per_system()`；离线 20.46 Msps 宽带 GNSS-SDR **B1I 12.6 / GPS 9.4 / GAL 11.2 m 3/3 PASS** |
| **`M9-1` / `M9-1b` / `M9-2a` / `M9-3`** | ✅ **全 PASS** | `GLO 900 s uf=0`；东京 `Multi L1` 静/动及 5M `uf=0` PASS；`send_frame_size=8192 B` + `FollowDir` 预读环形缓冲 + tmpfs 页复用 + CPU 隔离 → **20.46 Msps 宽带 `uf=0` (`used=23 / HDOP 0.7`)**；北京 `GAL E1` 动态 `uf=0 / P95 2.44 m`（**UB482 4/4 主星座满贯**） |
| **`M10` / `M11` / `M4-2c`** | ✅ **PASS / 建档** | 9 场景模板 + `/dev/shm` & `uf` 遥测 + 地图光标 + `Console.tsx` 388 行；`/quick/start` 409 会话锁 + `session_id` 停发校验 + `bench_preflight.py`；`box_link_cal.py` 建档；`PROGRESS_TABLE` 区分 `rx` vs `tx` 限制（`e60e3fc`） |

---

## 📋 Wave 10 → Wave 11 可执行任务书（Task Cards）

### `M9-1b` · 修复 TX `send_frame_size` 单位 Bug 与 `FollowDir` 异步环形缓冲（✅ 已完成 2026-12-02）

- **问题根因（100% 定位）**：
  1. [`cpp/gnss-tx/src/tx_engine.cpp:159`](../../cpp/gnss-tx/src/tx_engine.cpp#L159) 设置 `stream_args.args["send_frame_size"] = "2040"`。在 UHD 4.6 中，`send_frame_size` 的单位是 **Bytes（字节）** 而非 samples（`2040 samples × 4 B + CHDR 16 B ≈ 8192 bytes` 才是 USB3 最大帧）。误设 `2040` 字节导致每次传输缩小到 ~506 samples：在 `20.46 Msps` 下 USB3 分包请求暴增至 ~40,000 pkt/s 且内核缓冲缩水 4 倍，是 `uf=8–16` 与 `5 Msps uf=1–3` 的直接根源。
  2. [`cpp/gnss-tx/src/iq_file.cpp:175-185, 208-224`](../../cpp/gnss-tx/src/iq_file.cpp#L175-L224) 与 `tx_engine.cpp:282`：`FollowDir::read()` 运行在 UHD 实时发送线程上，每次循环（~1250 次/s）当 `chunk_N+1` 尚未写完时都会反复调 `std::filesystem::exists(next_path)` (`stat()` 系统调用)，分块切换还现场 `unlink_threads_.emplace_back` 创建线程，且每秒通过 `std::endl` 同步冲刷 stdout。
  3. **宽带 `Multi Wideband` 在 UB482 未锁定的射频功率原因**：28 通道（8 BDS + 8 GPS + 6×2 GAL）共享 [`synth.rs:336-338`](../../crates/gnss-synth/src/synth.rs#L336-L338) `agc_target_rms`，单星有效功率比单系统低 **`~4.5 dB`**；在屏蔽箱 + 40 dB 衰减下，`gain=85 dB` 本就贴近 UB482 捕获门限，稀释后需要实测 **`gain=89.75 dB`**（与 B1I 900 s 相同）。
- **目标文件**：
  - `cpp/gnss-tx/src/{tx_engine.cpp,iq_file.hpp,iq_file.cpp,options.hpp,options.cpp}` + `cpp/gnss-tx/tests/`
  - `backend/app/services/defaults.py`（若实测需调优宽带默认 `fs` / `gain` / `gal_max_sat`）
- **技术与实现要求**：
  1. 将 UHD `send_frame_size` 默认改为 `"8192"`（或更精确的 `"8176"` / 可配 CLI `--send-frame-size` 与 `--num-send-frames`，并确保单次 `send()` 缓冲长度与之匹配、绝不混用 bytes/samples）。
  2. 将 `FollowDir` 拆为 **后台专用预读线程 + 固定容量 SPSC 环形缓冲（如 `16–32 MB`，对应 20.46 Msps 约 `0.2–0.4 s` 抗抖动余量）**：
     - 读盘线程负责等待 chunk、预打开下一块、把样本写入环形缓冲并投递单一可复用回收工作队列删除已耗尽的旧块；
     - UHD TX 主线程只做无锁/低锁环形缓冲拷贝，**严禁出现 `stat()` / `open()` / `std::thread` 构造**；
     - 将进度输出从 `std::endl` 改为 `'\n'` 或独立控制，避免标准输出管道短暂阻塞卡住 TX。
  3. 补充确定性 CTest（覆盖 20–30 MB 跨多 chunk 高速消费 + partial sample 边界 + EOF/stop 无死锁析构）。
- **验证要求与 PASS 门禁（必须真发验证）**：
  1. `ctest` 全绿，服务器重新 `./scripts/build.sh` 且 FPGA MD5 保持 `f8a3511c7a2a5d13ed07a494b49c874e`。
  2. **5 Msps 回归验证**：`Multi L1 (GPS+GAL+QZSS)` 或 `GAL E1` 400 s 路线真发实测 **`underflows = 0`**（消灭 Wave 8 的 `uf=1–3`）。
  3. **20.46 Msps 宽带闭环**：以 `fs=20_460_000`、`MCR=40_920_000`、`gain=89.75 dB`（若 `20.46M` 稳则同步测 `25M/MCR 50` 对比）发射 `Multi Wideband (BDS+GPS+GAL)` 240 s 静态/动态，目标 **`underflows = 0`**，UB482 同步出现 BDS + GPS（+ GAL）`#OBSVMA` 与 `SOL_COMPUTED` 定位，并同时采集 `phone_sidecar.py`。
- **止损**：若 `20.46 Msps` `uf` 降到 `0` 后 `gain=89.75 dB` 连续 2 轮（`reset + 70 s` 预热）UB482 仍无法同时出 PVT，抓 `OBSVMA/GSV` 原日志判断单信道信号功率配比并停止重试。

---

### `M9-3` · UB482 Galileo E1 动态转正 FULL PASS（✅ 已完成 2026-12-02）

- **目标与背景**：`b5a656b` 已用 `5.0 Msps / gal_max_sat=12` 让 UB482 北京 Galileo E1 静态 `3.3 m` PASS、动态收敛后 `P95=1.31 m`（仅因首 25 历元 5 星 `HDOP=7.8` 导致全段 `P95_h=23.06 m` 暂记 `partial`）。
- **前置**：用户已对死机的 UB482 `COM5` 做过物理断电重插，确认 `COM5` `VERSIONA` 正常且无残留 `ub482_cli_win.py` 占用 TCP 5001；先完成 **`M9-1b`** 使 `5.0 Msps` `uf=0`。
- **实施与验收**：
  1. 北京坐标（`39.9042, 116.4074, 50`），选择 2019 前 Galileo 可见星 ≥6–7 颗的时段（`gal_max_sat=12`、`5.0 Msps / MCR 40 MHz`、`gain=85 dB`、`loop=true`、`stream_storage=shm`）；
  2. 将动态路线起点停留（`route_hold_s` / 预热采样锚点）设至 **`120 s`**，确保起跑前已有 ≥6 颗完成 30 s I/NAV、HDOP `< 2.0` 再开始运动；
  3. **PASS 门禁**：`uf=0`、`matched ≥ 200`、全段 `P95_h ≤ 15 m`、`P95_3D ≤ 30 m`、`speed_rmse ≤ 1.5 m/s`；通过后更新 `status.json` `gal_e1.ub482.dynamic = "pass"` 并重渲染 `PROGRESS_TABLE`（**UB482 4/4 主星座静+动全绿！**）；
  4. **可选加测**：Galileo E1 `210–230 s` 隧道遮挡重捕（`reacq_s <= 15 s`）与 900 s 高速长稳（补齐 4/4 长稳档案）。

---

### `M11` · 工程运维防错加固与细节收口（✅ 已完成 2026-12-02）

1. **后端多 Agent 会话互斥保护 (`backend/app/api/quick.py`, `services/quick.py`)**：
   - 修复 Wave 8 多会话抢占 B210/误杀痛点：当已有活跃发射/生成会话时，`POST /api/v1/quick/start` **默认返回 `409 Conflict`**（携带当前 `session.id`/`signal`/`started_at`），仅显式传 `force=true` 时允许强切；`POST /api/v1/quick/stop` 支持可选 `session_id` 参数做归属校验，避免“停掉别人的发射”。
2. **一键台架健康预检脚本 (`python/bench_preflight.py`)**：
   - 自动检查：服务器 `doctor.sh` + FPGA MD5 + `uhd_find_devices` (`2548123`) + `NO_TX` + `/dev/shm >= 13 GB` + 是否有残余 TCP `:5001` 占用进程 + 本地 UB482 `COM5` `#VERSIONA` 连通性 + Mi 10 ADB 在线状态，输出 JSON 与人类可读阻塞项与恢复建议（如提示物理断电 `COM5`）。
3. **Web 小体验补全 (`web/src/`)**：
   - 在 `presets.ts` 增加 **「北京 · Galileo E1 (5M/12星)」** 一键模板；前端接收 `409 Conflict` 时弹出明确确认框询问「是否强制接管当前发射会话（`force=true`）」。
4. **可选 ICD 细节 A/B 核验 (`crates/gnss-synth/src/plan.rs:768`)**：
   - 离线验证 `E1-C` 载波相位偏置设为 `π`（`E1-B - E1-C` 反相导频）对 GNSS-SDR `GAL_E1` 相关峰/跟踪环的影响；仅在离线与 UB482 均等价或更优时合入，否则保持原状记录结论。

---

### `M4-2c` · 屏蔽箱内零拆线多频链路标定（✅ 工具 + 建档 2026-12-02）

- **背景**：用户已确认 B210 + UB482 + Mi 10 共处屏蔽箱内，**不拆箱接 `TX0 → RX0` 回环**（`loopback_cal.py` 保留代码备用）。
- **设计方案（`python/box_link_cal.py` + `tests/test_box_link_cal.py`）**：
  - 不更改硬件连线，直接沿用当前屏蔽箱固定耦合拓扑，按频段与增益档位（如 GPS L1 / BDS B1I / GAL E1 / GLO G1 × `80 / 85 / 89.75 dB`）自动短采 UB482 `OBSVMA/GSV` 与 Mi 10 `phone_sidecar.py`，统计：
    1. 各频段真实起锁增益门限与 C/N0 线性响应斜率；
    2. UB482 与 Mi 10 相对等效路径损耗差值（dB）与时钟频偏估计（`/clock` drift / `ppb`）；
    3. 输出结构化校准档案到 `cal/box_link_<serial>.json`（不入库）及 Markdown 汇总表。

---

## 📋 Wave 12 可执行任务书（平台产品化与极限验收收官）

### `M12-1` · 不中断发射的在线动态增益控制与箱内 `85→50 dB` 线性标定（✅ 已完成 2026-12-03）

> **结果**：`SdrSink::set_tx_gain()` + `--control-file`（100 ms 独立线程，热路径零文件调用）+ `POST /api/v1/quick/gain`（原子写/审计/409 归属）已落地；箱内 4 频段 × `85→50 dB` 单会话扫频全程 **`uf=0` / `stalls=0`**，真实起锁门限 **60 dB**，C/N0 斜率 **0.55–1.00 dB/dB**（详见 `EVIDENCE_LOG.md` §-0.02 与 `cal/box_link_2548123.{json,md}`，产物不入库）。

- **问题背景（`M4-2c` 首轮实测揭示）**：
  - `box_link_cal.py` 首轮用“停发→换增益→重起流”测 `80 / 85 / 89.75 dB`，发现两项瓶颈：① `80 dB` 以上 UB482 C/N0 已处于饱和平台（GPS 44.0 / BDS 46.0 dB-Hz，斜率 `0 dB/dB`）；② 每次重起流都要求 UB482 从零重捕获，90 s 窗内呈现「隔档成功」随机失配。
  - 若能在**不停发射的情况下实时修改 TX 增益**，先在 `85 dB` 完成 `reset + 70 s` 稳定跟踪，再以不重启会话的方式逐级降增益（`85 → 80 → 75 → 70 → 65 → 60 → 55 → 50 dB`，每档 15–20 s），即可一次扫出真实起锁/失锁门限与完整 C/N0 线性斜率曲线。
- **目标文件**：
  - `cpp/gnss-tx/src/{sdr_sink.hpp,tx_engine.hpp,tx_engine.cpp,options.hpp,options.cpp}` + `cpp/gnss-tx/tests/`
  - `backend/app/api/quick.py` + `backend/app/services/quick.py` + `backend/tests/`
  - `python/box_link_cal.py` + `python/tests/test_box_link_cal.py`
- **技术与实现要求**：
  1. **C++ `SdrSink` & `--control-file`**：
     - 在 `SdrSink` 新增 `virtual bool set_tx_gain(double gain_db)`（默认返回 `false`），`UhdB210Sink::set_tx_gain(double)` 将 `gain_db` 钳位在 `[0.0, 89.75]`，调用 `usrp_->set_tx_gain(clamped, opts_.channel)` 并打印 `[control] set_tx_gain=<val> dB`。
     - `options` 增加 `--control-file <path>`；`UhdB210Sink::run()` 启动轻量监听（或由后台管理循环以 ~100 ms 检查控制文件并将最新目标写入 `std::atomic<double>`），**严格保证 UHD `send()` 热循环内不做文件 `stat()/open()` 系统调用**，在包发送间隔或异步线程外安全刷新增益，确保 `underflows=0`。
  2. **Backend `POST /api/v1/quick/gain`**：
     - 请求体 `{ "gain": float (0..89.75), "session_id"?: str }`；校验活跃运行会话与 `session_id` 归属（不匹配返回 409 `session_mismatch`），将 `gain=<val>` 原子写入该会话 `--control-file` 路径，同步更新内存 `session["gain"]`（使 `/quick/status` 立即反映新增益）并写入 `logs/tx_audit.ndjson`。停发时自动清理控制文件。
  3. **`box_link_cal.py` 单会话降增益模式**：
     - 首档（`85 dB`）仅起流 1 次并执行 `reset + 70 s` 预热稳定；后续 `80 → 75 → 70 → 65 → 60 → 55 → 50 dB` 通过 `POST /api/v1/quick/gain`（支持 `--sweep-gains` 自定义）免重启切换，每档采样 15 s 统计平均/最大 C/N0、跟踪星数与失锁门限；覆盖 GPS L1 / BDS B1I / GAL E1 / GLO G1 4 频段，更新 `cal/box_link_2548123.{json,md}`。
- **验证要求与 PASS 门禁**：
  1. 新增 CTest（控制文件解析/钳位）与 Backend `pytest`（`POST /quick/gain` 参数校验、409 session 归属、写入控制文件与审计日志）；
  2. 真机发射：GPS L1 与 GAL E1 执行单会话 `85→50 dB` 降增益扫频时 **`underflows = 0`**，UB482 C/N0 随增益阶梯线性下降且全 4 频段产出真实起锁/失锁门限与非零斜率（仅 1 次 `reset + 70 s` 预热）。
- **止损**：若实时 `usrp_->set_tx_gain()` 引发 TX `underflows > 0` 或连续 2 轮发现 B210 调增益导致瞬时失锁无法测量，停止并保留 `tx.log` 与 NMEA 日志分析（可改只在 chunk 切换边界应用）。

---

### `M12-2` · 宽带 20.46 Msps 动态 & Galileo E1 遮挡 / 900 s 满贯收官（✅ 已完成 2026-12-03）

> **结果**：宽带 20.46 Msps 北京动态 **PASS**（`uf=0`、matched 571、位移 1337.6 m、`P95 4.00 / 3D 11.35 m`、`ephem GPS16+BDS10+GAL5`）。
> GAL 遮挡两轮（44 / 29 s）位置门禁全过，`reacq` 未达 15 s（I/NAV 30 s 物理下限），按 2 次止损定结论：GAL-only 建议 `reacq ≤ 60 s`；**GAL 900 s 高速 PASS**（`uf=0`、matched 1025、22.2 km、P95 1.95 / 3D 12.13 m、速度 0.32 m/s）。可选加测（`E1-C π` 与 `25 Msps`）转入 **`M13-2`**。详见 `EVIDENCE_LOG.md` §-0.01。

- **目标与背景**：
  - `M9-1b` 已证明 `Multi Wideband (B1I+L1+E1)` 静态 20.46 Msps `uf=0`（UB482 `used=23 / HDOP 0.7`）；`M9-3` 已证明 `GAL E1` 动态转正 PASS。现只差**宽带动态路线真机**与 **Galileo E1 210–230 s 遮挡 / 900 s 高速长稳**，即可令现有 3 台设备支持的全部协议与全场景档案 100% 满贯。
- **目标文件**：
  - `docs/testing/EVIDENCE_LOG.md`、`docs/tracking/{status.json,BACKLOG.md,PROGRESS_TABLE.*}`
  - 可选：`crates/gnss-synth/src/plan.rs`（仅当 `E1-C π` 离线与 UB482 A/B 明确等价/更优时）
- **实施与 PASS 门禁**：
  1. **宽带三星座北京动态路线**：`Multi Wideband (BDS+GPS+GAL)`，北京坐标（`39.9042, 116.4074, 50`，路径直线 >1000 m，建议加 120 s `route_hold_s` 保证 GAL I/NAV 一起收敛），`fs=20_460_000 / MCR 40_920_000 / gain=89.75 dB / loop=true / stream_storage=shm`，同步跑 `phone_sidecar.py` 与 `dual_rx_report.py`；
     - 门禁：`uf=0`、`matched ≥ 200`、`displacement ≥ 800 m`、`P95_h ≤ 15 m`、`P95_3D ≤ 30 m`、`speed_rmse ≤ 1.5 m/s`，且 `#OBSVMA`/`#EPHEMA` 同步含 BDS + GPS + GAL。
  2. **Galileo E1 隧道遮挡 + 900 s 高速长稳**：
     - 遮挡：`北京 GAL E1` (`5 Msps / gal_max_sat=12 / route_hold_s=120 / outage_windows=[{start_s:210,end_s:230}]`) → `uf=0`、出窗 `reacq_s ≤ 15 s`、post-outage `P95_h ≤ 15 m`；
     - 900 s 高速：内罗毕或北京 25 m/s 高速 `900 s`（配 `route_hold_s=120` 与预选 ≥6 有效星 UTC 时段） → `uf=0`、`matched ≥ 700`、全段 `P95_h ≤ 15 m / P95_3D ≤ 30 m`。
  3. **可选加测（不阻塞 PASS）**：`25 Msps / MCR 50 MHz` 宽带与 `20.46 Msps` `uf` 稳定性对比；离线测试 `crates/gnss-synth/src/plan.rs:768` 将 `E1-C` 相位偏置改为 `π` 后 GNSS-SDR 相关峰/跟踪是否等价（未优于现实现则保持 `0.0` 原状并记入 `EVIDENCE_LOG.md`）。
- **止损**：若 `Multi Wideband` 20.46 Msps 动态连续 2 轮发生 `uf > 0` 或 GAL 900 s 因 `/dev/shm` 不足回落磁盘，先跑 `bench_preflight.py` 检查 `/dev/shm` 与 CPU 绑定并停止复现。

---

### `M12-3` · Web 控制台台架体检、在线增益联动与 Runs 轨迹复盘（✅ 已完成 2026-12-03）

> **结果**：`backend/app/api/bench.py` 新增 `GET /api/v1/bench/preflight` 与 `GET /api/v1/bench/truth/{run|job}/{id}`（≤300 点、白名单 + 防路径穿越，`test_bench_api.py` 8 项通过）；Web 顶栏新增「台架体检」胶囊与弹窗、`RfTunePanel` 发射中在线调增益滑块、`LaunchDock` `STALL` 徽标、`presets.ts` 第 10 项「宽带三维动态 (20.46M)」（89.75 dB + 13 GB shm 拦截）、`Jobs.tsx` `TruthSpark` 迷你轨迹（59 Vitest + build OK）。（注：`runs/live_*` 的前端列表轨迹入口在 `M13-1` 接入 `Storage.tsx`。）

- **目标文件**：
  - `backend/app/api/bench.py`（或挂于 `devices.py` / `quick.py`）+ `backend/app/main.py` + `backend/tests/`
  - `web/src/lib/{api.ts,presets.ts}` + `web/src/components/console/*` + `web/src/components/JobsDrawer.tsx`（或对应 Runs/Preview 组件）+ `web/src/lib/__tests__/`
- **技术与实现要求**：
  1. **台架预检 API 化 (`GET /api/v1/bench/preflight`)**：复用 `bench_preflight` 核心检查（`FPGA MD5`、`uhd_find_devices`、`NO_TX`、`/dev/shm` 空闲空间、活跃 session 与 `/quick/status`），本地 COM5/ADB 未接服务端时安全标注 `local_only / unknown`，供 Web 顶栏「台架体检」状态胶囊一键触发与展示详情弹窗。
  2. **在线动态增益联动**：当处于发射运行态（`running`）时，`RfTunePanel` 实时增益调节支持直接下发 `POST /api/v1/quick/gain`（带当前 `session_id`），同时在发射态遥测条展示实时 **`underflows` + `source_stalls` + `tx_rate_msps`**（需后端 `quick.py` 解析 `tx.log` 新增字段并暴露给 `/quick/status`）。
  3. **宽带三星座预设（屏蔽箱 89.75 dB）**：在 `presets.ts` 补齐「宽带三维融合动态 (B1I+GPS+GAL 20.46M)」或升级既有宽带预设，在 `shield_box` 链路模式下自动匹配 `gain=89.75 dB` 与 `route_hold_s=120`，并在 `/dev/shm` 低于 13 GB 时置灰给出明确余量提示。
  4. **Runs / Jobs 轨迹与日志复盘增强**：对已有 `runs/live_<id>/` 或离线任务 `truth.csv`，后端提供轻量抽样端点（例如最多 300 点经纬高/速度 JSON）供前端抽屉直接在 Leaflet / SVG 迷你地图回显轨迹与查看 `uf` / 耗时摘要。
- **验证要求与 PASS 门禁**：
  - Backend `pytest` 全部通过（含 `/bench/preflight`、`/quick/gain`、`source_stalls` 解析与轨迹抽样单测）；
  - Web `npm test && npm run build` 零告警/零报错通过（保持 `NO_TX` 纯软件交付）。

---

### `M12-4` · 全栈一键门禁脚本与仓库一致性自检（✅ 已完成 2026-12-03）

> **结果**：`scripts/check_all.sh`（支持 `--skip-web` / `--quick`，LF + `chmod +x`）已落地并在 Linux 服务器 9 阶段全绿通过（Rust fmt/clippy/test + CTest 3/3 + Backend 255 + Python 112 + `render_progress --check` + Web 59 + build）。

- **目标文件**：`scripts/check_all.sh` + `docs/handbook/OPS_STORAGE_API.md`
- **技术与实现要求**：
  1. 新增 `scripts/check_all.sh`（支持 `--skip-web` / `--quick`），按序执行并汇总退出码：
     - `cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test`
     - `ctest --test-dir cpp/build --output-on-failure`（若存在构建目录）
     - `pytest`（优先 `backend/.venv/bin/pytest`，否则 `python -m pytest`）与 `python -m pytest python/tests -q`
     - `python python/render_progress.py --check`
     - `npm --prefix web test && npm --prefix web run build`
  2. 验证脚本在 Linux 与 Git Bash/MSYS 下可执行（LF 换行，`chmod +x`）。

---

## 📋 Wave 13 可执行任务书（一致性收口、算法 A/B 与宽带复合长稳）

> **双 Agent 协作分工**：由 **Antigravity (AGY)** 负责任务规划、代码/实测审查、文档与 SSOT 同步及最终提交推送；由 **oh-my-pi (`omp`)** 在 `gnss-b210/`（`--add-dir ..`）承担实现、构建与离线/真机动态验证（禁止未授权真发）。

### `M13-1` · 配置漂移收口与 Storage Live 轨迹预览（✅ 已完成 2026-12-03 · `omp` 执行 + AGY 审查）

> **结果（NO_TX）**：`defaults.py` / `presets.ts` / `multiband_wideband.json` 对齐至 `20.46 Msps / 40.92 MHz / 89.75 dB`；`cleanup.py` 暴露 `has_truth` 且 `bench.py` 兼容 `job/out/truth.csv`；抽取 `TruthSpark.tsx` 接入 `Jobs.tsx` 与 `Storage.tsx`（含 `canShowTruth` 拦截 `stray` 并校验 `has_truth`）；`telemetry.ts` 补齐 `sourceStalls`/`gainOnline` 与 `[control]` 分类。

- **问题背景（Wave 12 审校发现）**：
  1. `backend/app/services/defaults.py` 中 `SIGNAL_PROFILES["Multi Wideband (BDS+GPS+GAL)"]` 仍保留 `fs=25_000_000.0 / mcr_hz=50_000_000 / gain=85.0`，`presets.ts` 的 `wideband_b1i_l1_e1` 与 `presets/scenes/multiband_wideband.json` 亦仍以未过零欠载验算的 `25 Msps / 85 dB` 为主，而 `M9-1b` 与 `M12-2` 实际闭环基线为 **`20.46 Msps / MCR 40.92 MHz / gain=89.75 dB`**；
  2. `web/src/lib/signalReadiness.ts:36` 对 `Multi Wideband` 提示仍写「待 20.46/25 Msps uf=0」，需更新为已闭环提示；
  3. `backend/app/api/bench.py` 已实现 `/api/v1/bench/truth/run/{id}`，但 `web/src/pages/Storage.tsx` 中的 `live` 运行记录尚未挂载 `TruthSpark` 迷你轨迹；
  4. `web/src/lib/telemetry.ts` 尚未解析 `stalls=` 与 `[control] set_tx_gain=`，需与后端 `_parse_tx_telemetry` 对齐。
- **目标文件**：
  - `backend/app/services/defaults.py` + `presets/scenes/multiband_wideband.json`
  - `web/src/lib/{presets.ts,signalReadiness.ts,telemetry.ts}` + `web/src/components/common/TruthSpark.tsx` + `web/src/pages/{Jobs.tsx,Storage.tsx}` + `web/src/lib/__tests__/`
- **技术与实现要求**：
  1. 将 `SIGNAL_PROFILES["Multi Wideband (BDS+GPS+GAL)"]` 默认 `fs` 更新为 `20_460_000.0`、`mcr_hz=40_920_000`、`gain=89.75`（`wideband_b1i_l1_e1` 静态预设与 `multiband_wideband.json` 同步以 `20.46M / 40.92M / 89.75 dB` 为主，保留 25M 说明于 note/optional），更新相关 `backend/tests/` 与 `scenarioPresets.test.ts` 断言；
  2. 更新 `signalReadiness.ts` `Multi Wideband` 描述，体现 `20.46 Msps 静+动 uf=0 PASS`；
  3. 抽取公共 `web/src/components/common/TruthSpark.tsx`（避免在 `Jobs.tsx` 与 `Storage.tsx` 复制 SVG 代码），在 `Storage.tsx` 的运行记录表为有 `truth.csv` 的 `job`/`live` 条目提供轨迹预览（`live` 传 `kind='run'`、`dir` 为 run id；`job` 传 `kind='job'`）；
  4. 扩展 `telemetry.ts` `parseTxLogLine()` 与 `classifyLogLine()` 支持 `sourceStalls`、`gainOnline` 与 `[control]` 行识别，补齐 Vitest 单测。
- **PASS 门禁（NO_TX）**：`scripts/check_all.sh` 全绿（9/9 阶段，无新增 warning），无硬件发射。

### `M13-2` · Rust 算法边界与极限速率摸底（P1 · ✅ 已完成 2026-12-03）

- **目标文件**：`crates/gnss-synth/src/plan.rs`、`crates/gnss-core/src/gnav.rs`、`docs/testing/EVIDENCE_LOG.md`、`docs/handbook/{HARDWARE_AND_SAFETY,SIGNAL_ENGINE_GUIDE}.md`、`presets/scenes/multiband_wideband.json`
- **最终闭环结论**：
  1. **`E1-C π` 离线 + UB482 A/B ✅**：离线 `2.5 / 5.0 / 20.46 Msps` GNSS-SDR **6/6 PASS**（`RMS(diff)` 与 `2·A·√11` 偏差 `<0.1%`）；UB482 `5.0 Msps` 纯 GAL 4 臂（`A2/A3 0.0` vs `B1/B2 π`）公共 PRN C/N0 等价无退化（`π 48.0–49.0` vs `0.0 46.8–48.4 dB-Hz`），因 160 s 单文件冷启窗口均未获合法 GAL-only 3D PVT PASS，**Wave 13 保留 `plan.rs:768 = 0.0` 以保护已闭环基线**，留待 `M6` 相干 B+C 接收机。
  2. **`25 Msps / MCR 50 MHz` 宽带极限摸底 ✅**：实测 `MCR=50 MHz` / `stream_storage=shm`（`13.7 / 15.55 GB`）全通，UB482 `used=18 / 3D 5.45 m` PASS；但独立 30 s 块生成耗时 **`30.936 s`（`96.9%` 实时）**，`204 s uf=0`、`282 s uf=6 / source_stalls=5`（`90 s` 预读池耗尽），正式定论 **`25 Msps` 仅作短时（≤180–200 s）演示档，`20.46 Msps / MCR 40.92 MHz` 维持为可持续宽带天花板**。
  3. **GLONASS GNAV 字 6–15 历书评估 ✅**：核对 ICD 5.1（Table 4.1/4.9/4.11），确认 `gnav.rs` 位序映射正确、字 6–15 当前 `nA=0/C=0` 合规可忽略，全量实现成本高且无现成独立解码器，**Wave 13 不实现**（后续按需在 `M13-4` 补 1 条回归测试）。

### `M13-3` · 宽带三星座复合压力验收（P2 · 🟡 部分完成 PARTIAL 2026-12-03）

- **前提与实测执行**：`bench_preflight.py` 8/8 OK，`stream_storage=shm`，`MCR=40.92 MHz`，`source_stalls=0`。
- **三项实测结果（详情见 `EVIDENCE_LOG.md §-0.03`）**：
  1. **3B 在线调增益回归 (`live_20261203_082321_3236cf`, 289 s) ✅ PASS**：`uf=0 / stalls=0`、`matched=253`、`P95_h 2.83 m / 3D 16.67 m`、两次 `POST /quick/gain` (`75 / 85 dB`) HTTP 200 + `[control]` + `tx_audit.ndjson` 齐全，0 失锁。
  2. **3A 动态 + `210:230` 遮挡 + `200 m` 爬坡 (`live_20261203_081431_22b43e`, 431 s) 🟡 PARTIAL**：`--replay` 精度全过（`matched=225 / P95_h 3.85 m / 3D 19.19 m / Up 18.70 m`），但 `uf=1`（`t≈72 s`）引发 `t≈70→234 s` 早发失锁（遮挡窗未纯隔离）。
  3. **3C `900 s` / 33 块 `/dev/shm` 循环 (`live_20261203_082910_43e35a`, 961 s) 🟡 PARTIAL**：33 块 `--reuse-out`、`shm`、`stalls=0` 与精度全过（`matched=789 / 20189.5 m / P95_h 6.18 m / 3D 17.41 m`），但 `uf=5`（`419 s` 速率降至 `20.043 Msps`）导致 `385→503 s` 中断 118 s；2 次止损收口，长流 `uf=0` 优化（`gnss-sim` 合成提速 + RT 调度）转入 Wave 14。

### `M13-4` · 全仓配置/进度一致性门禁强化（P2 · ✅ 已完成 2026-12-03 · 纯软件 NO_TX）

- **目标文件**：`python/tests/test_repo_consistency.py`、`scripts/check_all.sh`、`crates/gnss-core/src/gnav.rs`、`docs/testing/VALIDATION_SOP.md`
- **最终闭环交付**：
  1. 新增 `test_repo_consistency.py`（8 条纯标准库+pytest 校验，涵盖 `status.json` 结构/16 信号/`render_progress` 枚举与同步、`presets/scenes/*.json`、`defaults.py`/`multiband_wideband.json`/`presets.ts` 宽带三方 20.46M/89.75 dB 对齐及 `docs/INDEX.md` 相对链接）。
  2. 加固 `scripts/check_all.sh`：新增 `--log <file>`（`tee` + `${PIPESTATUS[0]}` 保留真实退出码）、跨平台 Python 探活与 `import fastapi, pytest` 门禁探测；`gnav.rs` 新增 `almanac_placeholder_strings_are_empty_and_ignored_by_icd` 锁定字 6–15 `nA=0/C=0` + Hamming 契约。
  3. **Wave 13 收口总评**：`M13-1 ✅`、`M13-2 ✅`、`M13-3 🟡 PARTIAL`（3B ✅ PASS；3A/3C 精度 PASS / 长流 `uf=1/5` 转 Wave 14）、`M13-4 ✅`。

### `M14-1` · Rust `gnss-synth` 热循环 2.3–2.7× 提速与并行直写（P0 · ✅ 已完成 2026-12-04 · 纯软件 `NO_TX`）

- **目标文件**：`crates/gnss-synth/src/{rng.rs,synth.rs,plan.rs,lib.rs}`、`docs/handbook/SIGNAL_ENGINE_GUIDE.md`、`docs/testing/EVIDENCE_LOG.md`
- **最终闭环交付（详数见 `EVIDENCE_LOG.md §-0.04`）**：ZIGNOR Ziggurat 确定性采样 + 1 ms 内 `f32` NCO/累加 + `[f32; 12]` LUT + 持久线程池 + Unix `write_all_at` (`pwrite`) + `plan.rs` 并行几何（`MAX_PLAN_THREADS=8`）；实测 30 s 宽带 `20.46M` 磁盘 `9.30 s` / `shm 11.1 s`（**2.4–2.5×**），`25M` 磁盘 `10.68 s` / `shm 13.5 s`（**2.3–2.7×**），输出 SHA 逐字节等价，GNSS-SDR 5/5 PASS，`cargo test` **281 passed**。

### `M14-2` · C++ `gnss-tx` UHD RT 优先级与启动超时分离（P1 · ✅ 已完成 2026-12-04 · 纯软件 `NO_TX`）

- **目标文件**：`cpp/gnss-tx/src/{sdr_sink.hpp,sdr_sink.cpp,tx_engine.cpp}`、`cpp/gnss-tx/CMakeLists.txt`、`cpp/gnss-tx/tests/test_tx_stats.cpp`、`docs/handbook/{SDR_ABSTRACTION,HARDWARE_AND_SAFETY}.md`
- **最终闭环交付**：`tx_engine.cpp` 启用 `uhd::set_thread_priority_safe(1.0F, true)`、通过 `is_startup_timeout_window` / `record_send_timeout` 分离 `--start-delay + 2.0 s` 窗口内 `startup_timeouts` 与稳态 `send_timeouts` 并在摘要打印 `startup_timeouts=<n>`；新增 `test_tx_stats.cpp`（CTest 4/4 PASS、`-Wall -Wextra` 0 警告、`test_quick_{telemetry,gain}` 13 passed、`NO_TX`；实机 RT 首行日志待 `M14-3` 复核）。

### `M14-3` · 宽带 `20.46M` 3A/3C 零欠载复测 & `25 Msps` 转正（P0 · 🟡 PARTIAL 收口 2026-12-04 · 含 Phase 1 加固）

- **Round 1 & Round 2 实测与根因定论（`EVIDENCE_LOG.md §-0.05 / §-0.06`）**：`14-3C` 已破 **`25 Msps / MCR 50 MHz` `333.63 s` `uf=0`（`25.000 Msps / 3D 1.5 m / used=13`**, `OBSVMA_max=14`）；`14-3B` Round 1 跑满 `1005.97 s / 36 块` 且全段高精度（`matched=785 / P95 3.23 m`, `uf=2`）；Round 2 开启 `RTPRIO=99` 反证仅主线程提权会抢占 UHD USB 线程导致欠载恶化（`3B uf 2→24`），触发 2 次止损。
- **Phase 1 加固落地**：`gnss-tx` 默认普通优先级并新增 `--realtime`（`0.5F`）可选项（CTest 4/4 PASS, 0 警告）；`deploy/install.sh` 改为 `enable` + `restart`；`bench_preflight.py` 新增 `usb3_5000m` 硬阻断（Python 121 passed）。`20.46M` 长稳绝对 `uf=0` 留待主机内核 `isolcpus` 调优后复测。

### `M15-1` · Klobuchar 电离层 + Saastamoinen 对流层物理模型（P1 · ✅ 已完成 2026-12-04 · `NO_TX`）

- **目标文件**：`crates/gnss-core/src/{atmo.rs,lib.rs,rinex.rs,lnav.rs}`、`crates/gnss-synth/src/{plan.rs,lib.rs}`、`crates/gnss-cli/src/main.rs`、`docs/handbook/{SIGNAL_ENGINE_GUIDE,ARCHITECTURE}.md`
- **最终交付（详数见 `EVIDENCE_LOG.md §-0.06.2`）**：实现 IS-GPS-200 Klobuchar + Saastamoinen、`code_delay`/`carrier_delay` 反向色散、`off` 逐位等价、LNAV SF4 Page 18 昼间回落参数广播、`--iono`/`--tropo` CLI 与 `manifest.json` `atmosphere` 字段；Rust **`300 passed`**，GNSS-SDR 120 s A/B 4/4 PASS（GPS 末 10% 3D `10.59 → 1.57 m`，GAL `10.66 → 0.63 m`），并查明旧脚本 `E −34.2 m` 源自 INFO 日志 3 位小数截断。

> `Wave 15–17`（Phase 2 Web UI 大改版、`M15-2..3`、`M16-1..3`、`M17-1..2`）详细任务卡与验收门禁见 [`WAVE14_17_ROADMAP.md`](WAVE14_17_ROADMAP.md)。

---

### `M6` · 硬件扩展阶段（P4 · 未购置新硬件前暂缓）

1. **第二台 SDR / 共时钟双 LO**：真双频同发 **`L1+L5`** / **`E1+E5a`** / **`B1I+B2a`**，以及 **`B1I+B3I`** / **`B1I+B2I`** / **`G1+G2`** / **`L1+L2C`** / **`E1+E5b`** 实测 UB482 与 Mi 10。
2. **新接收机（PocketSDR / Unicore UM980 / Septentrio）**：对已完成自检的 **`GPS L1C`**、**`BeiDou B1C`**、**`BeiDou B2a`**、**`BeiDou B2b`** 以及独立 **`QZSS L1 C/A`** 做外部接收机端到端静态与动态 PVT 验证。
