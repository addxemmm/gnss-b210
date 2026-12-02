# 可执行开发与验证任务卡 (`BACKLOG.md`)

> **当前硬件资产边界（2026-12-02 · 基线 `b5a656b` · Wave 9 / GAL E1 独立定位收口）**：聚焦 **1× USRP B210 mini (`serial=2548123`, 单 TX LO / 56 MHz 瞬时带宽，与接收机同处屏蔽箱)** + **Unicore UB482 (`COM5 @ 115200` / TCP `5001` · `R3.00Build20655` 2019 固件 · 主验证板)** + **Xiaomi Mi 10 (`e03e3272` · 历史全场景已结项，当前任 `phone_sidecar.py` 轻量 RF 旁路探针)**。第二台 SDR / PocketSDR / UM980 未购置接入前，原 `M6` 长期保留；`iPhone SE 2` 与 Mi 10 支持重合，不单独纳管。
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
> - **UB482 配置红线**：严禁执行 `freset`、随意执行 `saveconfig` 或执行 `CONFIG SIGNALGROUP`；切换信号/重发前须做非破坏性 `reset` + `70 s` 预热；屏蔽箱链路稳定增益为 **`gain=85 dB`**（B1I 900 s 长跑 **`89.75 dB`**；宽带多星功率稀释亦须试 **`89.75 dB`**），近场安全基线默认 `45 dB`。
> - **严禁在未确认物理衰减连接（≥40 dB 传导/屏蔽）和 FPGA MD5 时开启真实发射（`--tx` / `tx=true`）。**

---

## 🎯 当前状态、设备协议全景矩阵与总计划（Wave 10 → Wave 11）

> **当前基线（2026-12-02 · Wave 10–11 收口）**：Rust `277` / Backend `239` / Python `108` / Web `58` + CTest 全绿 · 服务器 `NO_TX` / `/dev/shm 16G`。
> - **Wave 7b–9 核心突破**：
>   1. **`M8-3c` (`96e0f52`)**：修复多星座每系统独立 `--retime` 网格，离线 20.46 Msps 宽带 GNSS-SDR **3/3 PASS**（`BDS_B1I 12.6 m`、`GPS_L1CA 9.4 m`、`GAL_E1 11.2 m`）。
>   2. **`M9-1` GLO 900 s (`e84f5db`)**：**UB482 GLONASS G1 900 s (`10 Msps`, `25 m/s`) `uf=0` PASS**（900/900 历元、`P95 6.67 m / 3D 10.31 m`、速度 `0.14 m/s`）—— GPS/B1I/GLO 900 s 高速全部 `uf=0` PASS。
>   3. **`M9-2a` (`864b9d7`)**：**东京 `Multi L1 (GPS+GAL+QZSS)` 静+动真机 PASS**（`used=13`、`ephem GPS=8+GAL=3+QZS=3`、动态 `P95 1.85 m / 3D 19.22 m`，`dual_rx_report` Overall PASS），同步修复 `receiver_probe.py` GGA 大地水准面高差（`h = H + N`，东京 `N = 36.83 m`）。
>   4. **UB482 纯 Galileo E1 独立定位打通 (`b5a656b`)**：推翻 Wave 8 误判！实证旧无法定位源于 **≥5 星 PVT 门槛 + 2019 固件忽略 `E16/E32` + 原默认 `2.5 Msps / gal_max_sat=8` 瓶颈**；默认升至 `5.0 Msps / gal_max_sat=12` 后，**北京静态 6 星 `3D 3.3 m` (`uf=0`) PASS（4/4 主星座静态全部打通！）**，北京动态 7 星 `P50 0.97 m / 3D P95 23.22 m`（收敛后 389 历元 **`P95 1.31 m`**，因首 25 历元 5 星 `HDOP 7.8` 保持 `partial`）。
>   5. **`M10` Web UI/UX (`7178ddb`..`3965d36`)**：8 个一键场景模板、链路模式持久化、`climb_m`、`/dev/shm` + 实时 `UF`、`LiveLogDrawer`、地图实时光标、`Jobs` 抽屉预览、`Console.tsx` 1241→388 行、Web 53 单测通过。
> - **本次深挖发现的剩余核心技术根因（指导 Wave 10–11）**：
>   1. **TX 5/20.46 Msps 仍偶发 Underflow（`tx_engine.cpp:159` + `iq_file.cpp`）**：① `tx_engine.cpp:159` 把 `send_frame_size` 设为 `"2040"`，而 UHD 中该参数单位是**字节**并非样本（`2040` samples × 4 B + CHDR = `8192` bytes），误填 2040 字节导致 USB3 每次仅发 ~506 样本（包频暴增 4 倍、内核缓冲缩水 4 倍）；② `FollowDir::read()` 直接跑在 UHD 实时发送线程内，每次读都在调 `stat(next_path)`，切块还 `pthread_create`，且 `tx_engine.cpp:282` 用 `std::endl` 同步冲刷 stdout。改为 **`send_frame_size=8192` + 后台独立读盘线程 + 16–32 MB 有界环形缓冲** 即可根治 `5–20.46 Msps` 欠载。
>   2. **宽带 `Multi Wideband` 在 UB482 仅见 `OBSVMA=5` / 0 PVT**：除 `uf=8` 外，28 通道（8 BDS + 8 GPS + 6×2 GAL）共享 `agc_target_rms` 使单星功率相比单系统**稀释约 `4.5 dB`**，而 `gain=85 dB` 本就贴近屏蔽箱 UB482 解调门限；压零 `uf` 后必须实测 **`gain=89.75 dB`**（正好补齐稀释损耗）+ 适配 2019 固件的信道配额。
>   3. **台架并发误杀与串口恢复**：Wave 8 曾出现另一会话抢占 B210、`quick/stop` 误停他人会话，以及 `COM5` 静默/TCP 5001 残留占用问题，需要控制面 `409` 会话锁与台架一键预检脚本。

> **Wave 10–11 收口（2026-12-02）**：
>   - **`M9-1b` ✅**：`send_frame_size` 改按**字节**（8192 B）+ `FollowDir` 预读线程/3 s 环形缓冲/预打开下一块/单一回收线程 + tmpfs chunk 池 `fallocate` 预分配与 `--reuse-out` 原地复用 + TX/生成器 `taskset` 隔离 + live `num_send_frames=4096`。实测 **5 Msps 动态 `uf=0`**（matched 429 / P95 2.75 m）、**20.46 Msps 宽带 `uf=0`**（377 s，gain 89.75，UB482 `used=23 / HDOP 0.7 / ephem GPS12+BDS11+GAL6`，Mi 10 C/N0 45.4）。
>   - **`M9-3` ✅**：北京 GAL E1-only 动态 `uf=0`、matched 507、位移 1282.7 m、`P95 2.44 / 3D 21.92 m`、速度 0.78 m/s → **UB482 4/4 主星座静+动全满贯**。
>   - **`M11` ✅**：`/quick/start` 409（`session_active` + `force=true` 接管）、`/quick/stop?session_id=` 归属校验、`bench_preflight.py`、Web「北京·Galileo E1」模板与 409 接管确认。
>   - **`M4-2c` ✅（工具 + 建档）**：`box_link_cal.py` 箱内零拆线扫描（默认 dry-run，`--execute --confirm-shielded-bench`），`cal/box_link_2548123.json` + Markdown。

### 现有 3 台设备支持协议的全景闭环表（现状 `b5a656b`）

| 协议 / 能力 | 现有设备支持情况 | 当前状态 | 剩余闭环任务与路径 |
|---|---|---|---|
| **GPS L1 C/A** (1575.42) | GNSS-SDR / UB482 / Mi 10 | ✅ **全平台静+动+900s+遮挡+爬坡已闭环** | 已完结 |
| **BeiDou B1I** (1561.098) | GNSS-SDR / UB482 / Mi 10 | ✅ **全平台静+动+900s+遮挡+TTFF+宽带B1I已闭环** | 已完结 |
| **GLONASS G1 C/A** (1602.0) | GNSS-SDR / UB482 / Mi 10 | ✅ **静/走停/TTFF + 900 s 高速 (`uf=0`) 全闭环** | 已完结 |
| **Galileo E1** (1575.42) | GNSS-SDR / UB482 / Mi 10 | ✅ **UB482 静+动全 PASS**（动 `uf=0`、matched 507、`P95 2.44 / 3D 21.92 m`、速度 0.78 m/s、8 星） | 已完结（4/4 主星座全满贯） |
| **Multi L1 (GPS+GAL)** (1575.42) | GNSS-SDR / UB482 / Mi 10 | ✅ **离线+UB482 动态/遮挡 PASS** | 已完结 |
| **Multi L1 (GPS+GAL+QZSS)** (1575.42) | UB482 / Mi 10 | ✅ **东京静/动真机双 PASS**（静态 7.00 m / 动态 1.85 m，QZSS PRN34/35/36 全见） | 已完结（`uf=0` 已由 `M9-1b` 复核） |
| **Multi Wideband (B1I+L1+E1)** (1568.259) | 离线 3 链 / UB482 / Mi 10 旁路 | ✅ **`uf=0` + UB482 三星座 PVT**（`used=23`、HDOP 0.7、ephem GPS12+BDS11+GAL6、310 历元） | 已完结 |
| **L2C / B2I / B3I / E5b / G2** & **L5 / E5a / B2a** | GNSS-SDR PASS；单 B210 单 LO 不可与 L1 双发 | 🟡 硬件物理边界已实证（`G1→G2` 7 星，`B1I→B3I/B2I`、`L1→L2C` 0 观测） | **`M4-2c`**：箱内零拆线链路标定；真双发留 **`M6`** |
| **GPS L1C / BDS B1C / BDS B2b** | 无现有接收机/授权支持 | ✅ 代码 + 自研解码自检 PASS | **`M6`**（待 PocketSDR / UM980） |

### Wave 10 → Wave 11 执行顺序（Next Up）

1. ✅ **`[M9-1b · 已完成]`** 字节单位修复 + 异步环形缓冲 + tmpfs 页复用 + CPU 隔离；5 Msps 与 20.46 Msps 真发均 `uf=0`，UB482 宽带三星座 PVT 打通。
2. ✅ **`[M9-3 · 已完成]`** 北京 GAL E1-only 动态 `uf=0 / matched 507 / P95 2.44 m` → UB482 4/4 主星座静+动全满贯。
3. ✅ **`[M11 · 已完成]`** 409 会话互斥 + `session_id` 停发校验 + `bench_preflight.py` + Web GAL 模板与接管确认。
4. ✅ **`[M4-2c · 工具与建档完成]`** `box_link_cal.py` 箱内零拆线标定（`cal/box_link_2548123.{json,md}` 不入库）。
5. **`[M6 · P4 · 远期硬件扩展，未购置前暂缓]`** 双 LO / 第二台 SDR + PocketSDR / UM980。
6. 可选细化：`E1-C` `π` 极性 A/B、GAL 210–230 s 遮挡 / 900 s 高速、25 Msps/MCR 50 对比。

---

## ✅ 已完成 / 已收口基线（Wave 1–9 Archive Summary，勿重复返工）

| 阶段 / 卡片 | 状态 | 核心交付与实测结果（详情见 `EVIDENCE_LOG.md`） |
|---|---|---|
| **`M1` / `P0-0` / `P0-1`** | ✅ PASS | 仓库重构与 SSOT；控制面流式 `truth.csv` 拼接 + 0.1 s 对齐；GPS LNAV 历书 `δi = i0 - 0.30` 修复 |
| **`M2`** · Mi 10 全场景 | 🟡 **实质结项** | BDS/GAL/GLO 600 s + 走停 + 900 s + TTFF 3×10 **29/30=96.7%**；GPS HAL 限制作结项；Wave 6 起任 `phone_sidecar.py` 旁路探针 |
| **`M3` / `M4-1b` / `M5`** | ✅ PASS / 收口 | 4/16 主频可测（GPS 5.2 / B1I 4.2 / GLO 3.54 / GAL E1 3.3 m）；GNSS-SDR 9/11 @ 15 m/s + L5/B3I @ 8 m/s；Web SDR 门禁 + `HackrfSink` 条件编译 |
| **`M7` / `M8-1` / `M8-2`** | ✅ PASS | 增益门限 85/89.75 dB 标定；UB482 走停 3/3 + GPS/B1I 900 s `uf=0` + GPS/B1I/Multi L1 遮挡 `reacq 2.0 s` + 200 m 3D 爬坡 30/50 m/s + 副频交接边界终判 |
| **`M8-3b` / `M8-3c`** | ✅ **离线 3/3 PASS** | `replan_with_baseband_offset()` + `metadata_labels()` + `RinexNav::retimed_per_system()`；离线 20.46 Msps 宽带 GNSS-SDR **B1I 12.6 / GPS 9.4 / GAL 11.2 m 3/3 PASS** |
| **`M9-1`（10 Msps 段）** | ✅ **GLO 900 s PASS** | `tx_engine` 预调优后 GLO G1 900 s (`10 Msps`) **`uf=0`**（900 历元、P95 `6.67 m` / 3D `10.31 m`、速度 `0.14 m/s`）；`5/20.46 Msps` 残留转 `M9-1b` |
| **`M9-2a` & `GAL E1`** | ✅ **静 PASS / 动 PARTIAL** | 东京 `Multi L1` 静+动双 PASS（`P95 7.00 / 1.85 m`、`geoid_sep=36.83 m` 修复）；UB482 纯 GAL E1 (`5.0 Msps / gal_max_sat=12`) 北京静态 **`3.3 m` PASS**、动态收敛后 **`P95 1.31 m`**（动态转正归 `M9-3`） |
| **`M10-1/2/3`** · Web UI/UX | ✅ **PASS（Web 53 单测）** | 8 场景模板、链路模式持久化、`climb_m`、`/dev/shm` + 实时 `UF`、`LiveLogDrawer`、地图实时光标、`Jobs` 预览、`Console.tsx` 1241→388 行 |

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

### `M6` · 硬件扩展阶段（P4 · 未购置新硬件前暂缓）

1. **第二台 SDR / 共时钟双 LO**：真双频同发 **`L1+L5`** / **`E1+E5a`** / **`B1I+B2a`**，以及 **`B1I+B3I`** / **`B1I+B2I`** / **`G1+G2`** / **`L1+L2C`** / **`E1+E5b`** 实测 UB482 与 Mi 10。
2. **新接收机（PocketSDR / Unicore UM980 / Septentrio）**：对已完成自检的 **`GPS L1C`**、**`BeiDou B1C`**、**`BeiDou B2a`**、**`BeiDou B2b`** 以及独立 **`QZSS L1 C/A`** 做外部接收机端到端静态与动态 PVT 验证。
