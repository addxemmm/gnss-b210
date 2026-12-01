# 可执行开发与验证任务卡 (`BACKLOG.md`)

> **当前硬件资产边界（2026-11-30 · Wave 6 完成）**：聚焦 **1× USRP B210 mini (`serial=2548123`)** + **Xiaomi Mi 10 (`e03e3272` · 当前定位为旁路 RF 探针 `phone_sidecar.py`)** + **Unicore UB482 (`COM5 @ 115200` · 主动态验收板)**。第二台 SDR / PocketSDR / UM980 未购置接入前，原 `M6` 长期保留；`iPhone SE 2` 支持范围与 Mi 10 重合，不单独纳管。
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

## 🎯 当前状态与立即可执行的下一步（Next Up · Wave 7）

> **当前基线（2026-12-01 · Wave 7 M8-3b 部分）**：Rust `276` / Backend `317` / Python `91` / Web `19` + CTest 全绿 · 服务器 `NO_TX` / `/dev/shm 16G`。
> - **UB482 主动态与进阶实测**：GPS L1 / BDS B1I / GLO G1 城市走停 **3/3 PASS**；GPS & B1I 900 s 高速 (`18.1 km`) **PASS** (`uf=0`)；`Multi L1 (GPS+GAL)` 带起 GAL E1 (`GAGSV 3`、`used=15`)；GPS / B1I / Multi L1 210–230 s 隧道遮挡 **3/3 PASS** (`reacq_s=2.0 s`)；200 m 平滑三维爬坡 30/50 m/s **PASS** (`Up P95 9.38/8.20 m`, `uf=0`)；`B1I→B3I/B2I`、`L1→L2C` 在 `gain=85` 下副频仍 **0 观测**，单 B210/UB482 副频能力正式判不可用。
> - **Wave 6 遗留缺口（已精确诊断根因）**：
>   1. **`M8-3` 宽带 `B1I + GPS L1 + GAL E1` 0 捕获（代码逻辑 Bug 已定位！）**：复盘确认 `crates/gnss-synth/src/lib.rs:641` 在 `plan_channel()` **之后** 才赋值 `channel.baseband_offset_hz = channel.carrier_hz - cfg.rf_freq`，导致 `MsStep.dphase/phase0` 全部按 `0 Hz`（实际射频 `1568.259 MHz`）规划，Wave 6 FFT 看到的 `-7.03 / +6.35 MHz` 能量群只是 Galileo E1 CBOC(6,1) 自身旁瓣而非搬移后的 ±7.161 MHz 双群！另 `lib.rs:678` 把宽带 `meta.json` 误标为 `BeiDou B1I`。
>   2. **高采样率 TX Underflow（`10–25 Msps`）**：GLO 900 s (`10 Msps`) 位置 PASS 但 r1/r2 出现 `uf=13/4`；宽带 `25 / 20.46 Msps` 出现 `uf=8/3`。
>   3. **Nairobi QZSS 不可见误测**：Wave 6 用内罗毕测 `GPS+GAL+QZSS` 时无健康可见 QZSS，应改用东京 (`35.6762, 139.6503, 40`)。
> - **Wave 7 M8-3b 进展（2026-12-01）**：✅ 频偏规划顺序已修为 `replan_with_baseband_offset()`（复用 `plan_channel`，无复制逻辑），`MsStep.dphase` 已含 ±7.161 MHz；✅ 元数据改为 `BDS+GPS+Galileo` / `B1I+L1 C/A+E1`；✅ 新增 3 项确定性单测；✅ BDS_B1I 复混频链 PASS（10.23/4.092 Msps，3D 11.6/11.7 m）；⛔ GPS_L1CA 与 GAL_E1 组合链仍无有效 PVT（GPS 8 星跟踪但 3D 4.9–7.3 km；GAL 6 星跟踪 0 PVT），按止损未开真发，M9-1 暂缓。

**Wave 7 推荐执行顺序（先离线修核心 Bug，再上真机验证）**：
1. **`[M8-3b · P0]`** 修复 `crates/gnss-synth/src/lib.rs` 宽带 `baseband_offset_hz` 规划顺序与 `meta.json` 标签，补 Rust FFT/相位斜率单测，先用离线 GNSS-SDR ±7.161 MHz 下变频**三链全部出 PVT** 后，再结合 `M9-1` 做 UB482 + Mi 10 旁路实测。
2. **`[M9-1 · P1]`** 消除 `10–25 Msps` 实时流式 TX Underflow（`cpp/gnss-tx` UHD 送样缓冲/线程调度、`backend/app/services/quick.py` 切块衔接与 `MAX_WORKERS` CPU 竞争），把 GLO G1 900 s 压到 `uf=0` 并为 `20.46/25 Msps` 宽带真发铺路，同时厘清 `45 dB` 代码默认与 `85 dB` 屏蔽箱实测配置策略。
3. **`[M9-2 · P1]`** 单 B210 定向补测与控制台收口：东京 `Multi L1 (GPS+GAL+QZSS)` 实测 + 可选 UB482 `GAL-only` 动态对照 + Web 控制台接入 `climb_m` 三维爬坡与 `Multi Wideband` UX 提示。
4. **`[M4-2b · P2 · 需人工接线]`** 用户亲手确认 `TX0 → ≥40 dB 固定衰减 + DC Block → RX0` 后，运行 `python/loopback_cal.py --execute --confirm-attenuated-loopback --out-json cal/b210_2548123.json`。
5. **`[M6 · P4 · 硬件扩展，当前暂缓]`** 双 LO / 第二台 SDR（`L1+L5`/`E1+E5a`/`B1I+B2a`/`B1I+B3I`/`G1+G2`/`L1+L2C`）及 PocketSDR / UM980（`L1C`/`B1C`/`B2a`/`B2b`）。

---

## ✅ 已完成 / 已收口基线（Wave 1–6 Archive Summary，勿重复返工）

| 阶段 / 卡片 | 状态 | 核心交付与实测结果（详情见 `EVIDENCE_LOG.md`） |
|---|---|---|
| **`M1`** · 工程重构与 SSOT | ✅ PASS | `GNSS/` 4 目录精简、`presets/{gnss-sdr,scenes}` 分离、`status.json -> render_progress.py -> PROGRESS_TABLE.{html,md}`、`docs/AGENT_GUIDE.md` |
| **`P0-0` / `P0-0b`** · 控制面流式真值 | ✅ PASS | 多 chunk `truth.csv` 连续拼接（边界 UTC 去重 + 换行修复）、路线 0.1 s 对齐、`stream_storage=shm|disk` 暴露、`LIVE_TX_CAP_S=1800 s` |
| **`P0-1`** · GPS LNAV 历书 `δi` | ✅ 编码已修 | `crates/gnss-core/src/lnav.rs` 修复 16-bit `δi = i0 - 0.30`；Rust `269+` passed |
| **`M2`** · Mi 10 静/动/900s/TTFF | 🟡 **实质结项** | **BDS/GAL/GLO 三信号全场景闭环**（600 s + 走停 + 900 s + TTFF `3×10` **29/30=96.7%**）；GPS L1 150 s 短采证实 `eph/alm=true` 但高通 HAL `el=0/used=false`，以历史 600 s 结项；Wave 6 起切换为 `phone_sidecar.py` 轻量 RF 旁路探针 |
| **`M3-1 ~ M3-5`** · UB482 静态与审计 | ✅ **3/16 主频 + 审计完成** | `receiver_probe.py ub482`；✅ GPS L1 `5.2 m`、✅ BDS B1I `4.2 m`、✅ GLO G1 `3.54 m`；`G1→G2` 13.7 s gap 带起 **7 星 G2**；Part B ICD 审计 E1/QZSS 无位级违规；**`CONFIG SIGNALGROUP` 永久禁用** |
| **`M4-1b`** · GNSS-SDR 动态验收 | ✅ **9/11 @ 15 m/s** | 平滑轨迹修复后 BDS B1I (`78.4 m`) / GAL E5A (`22.2 m`) / GPS L2C (`40.8 m`) PASS；GPS L5 (`26.2 m`) & BDS B3I (`21.6 m`) 在 8 m/s 下亦 PASS |
| **`M5-1` & `M5-2`** · 平台工程化 | ✅ **PASS** | `M5-1` Web 多 SDR 能力门禁/磁盘告警（11+ Vitest + build OK）；`M5-2` C++ `HackrfSink` 条件编译与 `sc16→sc8` CTest 完成，`uhd` 零回归 |
| **`M7-1`** · 同频多星座合播 (`1575.42 MHz`) | ✅ **PASS（离线双链）** | Rust/CLI/Backend/Web 全链路（`Multi L1 (GPS+GAL)` & `Multi L1 (GPS+GAL+QZSS)`）；120 s 复合 IQ 过 GNSS-SDR `GPS_L1CA` (`33.5 m`) & `GAL_E1` (`30.7 m`) 双链 |
| **`M7` (`M7-2`)** · UB482 增益/动态/合播/副频 | ✅ **PASS（收口）** | 增益扫描实证 `45–80 dB` 零观测 → **`85 dB` 稳定 / `89.75 dB` B1I 900 s**；城市走停 **3/3 PASS** (`P95 3.40/6.31/6.16 m`)；900 s 高速 GPS/B1I 各 `18.1 km` (`P95 1.53/2.86 m`, `uf=0`)；`Multi L1` 带起 GAL E1 (`used=15`, `GAGSV 3`)；`B1I→B3I/B2I`、`L1→L2C` 在 `85 dB` 下副频 0 观测（判单 B210/UB482 副频不可用） |
| **`M8-1` & `M8-2`** · 遮挡重捕、爬坡与双机报告 | ✅ **PASS** | 离线 `--outage 90:105` 重捕 `4732` 历元 (`31.4 m`)；真机 UB482 GPS / B1I / Multi L1 `210–230 s` 遮挡均 **`reacq_s=2.0 s`** (`uf=0`)；200 m 平滑三维爬坡 30/50 m/s `Up P95 9.38/8.20 m` (`uf=0`)；`dual_rx_report.py` 产出 B1I/Multi L1 双机对比（Mi 10 旁路实收 45.3–45.6 dB-Hz） |
| **`M4-2a`** · 回环校准工具与安全锁 | ✅ **PASS（离线+单测）** | `python/loopback_cal.py`（8 频段 dry-run、`--confirm-attenuated-loopback` 锁、纯 Python FFT/ppm）+ 3 mock/offline 单测 |
| **`UI-1`** · 任务台信号真值联动 | ✅ **PASS（Web 19 单测）** | `lib/signalScope.ts` 分离「正在发射 / 下次发射」；星座瓦片「发射中」标记 + 信号下拉严格过滤；RfTunePanel 增加 `45/85/89.75 dB` 增益预设 |

---

## 📋 Wave 7+ 可执行任务书（Task Cards）

### `M8-3b` · 修复宽带 `B1I + GPS L1 + GAL E1` 基带搬移缺陷并完成三链与真机闭环（P0 · 当前最高优）

- **问题根因（已确认）**：
  1. `crates/gnss-synth/src/lib.rs:640-642` 在调用 `build_channels` / `build_galileo_channels` / `build_beidou_channels` **之后** 才修改 `channel.baseband_offset_hz = channel.carrier_hz - cfg.rf_freq`，而 `plan_channel()`（`crates/gnss-synth/src/plan.rs:2054, 2060`）在各 `build_*_channels` 内部早已执行完毕且不再重跑；`synth.rs` 也从不读取 `channel.baseband_offset_hz`。结果所有 22 个通道的 `MsStep.dphase/phase0` 都被按 `0 Hz`（实际射频 `1568.259 MHz`）合成！
  2. `crates/gnss-synth/src/lib.rs:678-689` 元数据分支中 `cfg.beidou` 先于宽带判断匹配，导致 `rf.sigmf-meta` / `meta.json` 把宽带合播误标为 `("BeiDou", "B1I")`。
- **目标文件**：
  - `crates/gnss-synth/src/lib.rs`
  - `crates/gnss-synth/src/plan.rs`（必要时抽公共重算/传入 `baseband_offset_hz` helper，禁止复制粘贴）
  - `backend/app/services/{quick.py,jobs.py}`（确认 `--wideband-b1i-l1` 与 `stream_storage`）
- **分步实施**：
  1. **修复频偏规划顺序**：在 `lib.rs` 合成入口引入清晰 helper，或者把 `rf_freq` / `baseband_offset_hz` 在 `plan_channel()` 之前（或通过统一 `apply_baseband_offset(&mut channel, offset_hz, rx_path_or_step_dt)`）生效，确保 `step.phase0` 与 `step.dphase` 准确包含 `carrier_hz - 1_568_259_000.0`（B1I 为 `-7_161_000 Hz`，GPS/GAL 为 `+7_161_000 Hz`）。同时修复 `lib.rs:678` 宽带模式的 `(constellation, signal_label)` 为 `("BDS+GPS+Galileo", "B1I+L1 C/A+E1")`。
  2. **补充确定性 Rust 单测**（绝对不能用模糊条件）：
     - 检验宽带模式下 B1I 通道首毫秒 `step.dphase` 对应 `-7.161 MHz`（±Doppler）、GPS/GAL 通道对应 `+7.161 MHz`（`baseband_offset_hz != 0` 且已反映到 `MsStep`）；
     - 短合成测试（如 `40 ms`、`fs=20.46 Msps`）验证将 IQ 下变频 `-7.161 MHz` 对 B1I 码相关峰值 z-score 显著、下变频 `+7.161 MHz` 对 GPS L1 C/A & GAL E1 相关峰值 z-score 显著，而在 `0 Hz` 对三者相关峰均无主峰；
     - 校验宽带 `meta.json` 正确输出 `BDS+GPS+Galileo` / `B1I+L1 C/A+E1`。
  3. **离线 GNSS-SDR 三链复测（ZERO RF TX，必须先于真发）**：
     - 在 Linux 服务器生成 `120 s` 宽带 IQ（`--fs 20460000 --freq 1568259000 --beidou --galileo --with-gps --wideband-b1i-l1 --retime --out /tmp/wb_fix`）。
     - 用 Python/NumPy 复混频 `exp(+j*2*pi*7.161e6*t)`（移回 B1I 到 0 Hz）抽取到 `4.092 Msps`（5:1），跑 `scripts/validate_iq.sh --signal BDS_B1I --fs 4092000`。
     - 用复混频 `exp(-j*2*pi*7.161e6*t)`（移回 L1/E1 到 0 Hz）分别跑 `GPS_L1CA` 与 `GAL_E1`（如抽取或以对应配置运行 `validate_iq.sh`）。
     - 完成后**删除 `/tmp/wb_fix` 大文件**。
  4. **真机对比验证（在 `M9-1` 将 `20.46/25 Msps` 压到 `uf=0` 后执行）**：
     - 屏蔽箱 `gain=85 dB`、`reset + 70 s` 预热，`loop=true` 发射 `Multi Wideband (BDS+GPS+GAL)`（先 `20.46 Msps / MCR 40.92`，稳定后再探 `25 Msps / MCR 50`）；
     - 同时采集 UB482 `COM5` 与 Mi 10 `phone_sidecar.py`。
- **PASS 门禁**：
  - `cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test` 全绿；
  - **离线三链闭环**：GNSS-SDR 在 `BDS_B1I`、`GPS_L1CA`、`GAL_E1` **3/3 出 PVT**（3D 误差 ≤ `100 m`）；
  - **真机**：`underflows=0` 下 UB482 同时解出 BDS B1I + GPS L1（+ 可观测 GAL E1），Mi 10 旁路同时见 BDS + GPS + GAL。
- **止损**：若离线 GNSS-SDR 三链任意一链复混频后仍 0 捕获，立即停止并用 Python 对复混频文件做直接 PRN 相关排查下变频/FIR 抽取参数，**严禁直接开 RF TX**。
- **2026-12-01 进展**：频偏规划与 meta 已修复；`cargo fmt/clippy/test` 全绿（Rust `276`）。BDS_B1I 链在 `10.23 Msps` 与 `4.092 Msps` 复混频后均 PASS（8 星，3D `11.6/11.7 m`）；GPS_L1CA 仍出现 8 星跟踪但 PVT 错误（`3D 4878/7277 m`），GAL_E1 6 星跟踪但 0 PVT。已按止损**未开真发**，下一步排查 L1 群与 GAL/B1I 混叠或抽取链。

---

### `M9-1` · 高采样率 TX 零欠载调优（`10–25 Msps` `uf=0`）与增益策略治理（P1）

- **背景问题**：
  1. **Wave 6 `10 Msps`（GLO 900 s）**：位置精度 PASS (`P95 2.96 m`)，但两轮分别产生 `underflows=13` 与 `4`；
  2. **Wave 6 `20.46 / 25 Msps`（宽带）**：产生 `underflows=3` 与 `8`；
  3. **增益默认一致性问题**：代码 `DEFAULT_DOC` / `signal_profiles` 为保守基线设 `gain=45 dB`，但现屏蔽箱 + ≥40 dB 衰减链实测 **`45–80 dB` 全 0 观测**，必须用 **`85 dB`（B1I 900 s `89.75 dB`）**。
- **目标文件**：
  - `cpp/gnss-tx/src/{tx_engine.hpp,tx_engine.cpp,options.hpp,options.cpp}`
  - `crates/gnss-synth/src/synth.rs`（必要时限制并发合成线程或提供实时降载开关，避免跟 `gnss-tx` 抢 CPU）
  - `backend/app/services/{quick.py,defaults.py}` & `backend/tests/`
- **分步实施**：
  1. **定位 10–25 Msps underflow 瓶颈**：在服务器抓取 `tx.log` / `generate.log` 时间戳对照，排查：
     - UHD `stream_args` (`send_frame_size`, `num_send_frames`, `spp`) 与 `send()` 单次块大小；
     - `FollowDir` 跨分块切换时 `ifstream` 打开新文件、首包预读/双缓冲是否停顿，以及后台 `gnss-sim` `MAX_WORKERS=12` 是否在高波特流发射期间占满核数引发 `tx` 线程调度抖动（可验证 `nice`/`taskset` 或在流式模式下限制 `gnss-sim` 线程数）；
     - 检查 `/api/v1/quick/start` 在 25 Msps 时的 `chunk_s`（目前 ~30 s / 3 GB）与 `LIVE_MAX_AHEAD` 在 16 GB `/dev/shm` 下是否触发磁盘回落。
  2. **优化与压力验证**：至少针对 `10 Msps` 与 `20.46 Msps` 跑通模拟读取压测；真发复测 GLO G1 900 s (`10 Msps`, 25 m/s) 及 宽带 `20.46 Msps`。
  3. **增益配置治理（不破坏安全默认）**：在后端 `signal_profiles` / `QUICK_PRESETS` 或前端 `RfTunePanel` 明确区分「通用低功率安全基线 (`45 dB`)」与「屏蔽箱/≥40 dB 衰减传导预设 (`85 dB` / B1I 长跑 `89.75 dB`)」，让任意 Agent 和用户不再踩 `45 dB` 零观测的坑。
- **PASS 门禁**：
  - GLO G1 900 s 高速 (`10 Msps`, 25 m/s) 实测 **`underflows=0`**，UB482 `P95 h ≤ 15 m`、`3D ≤ 30 m`、速度 RMSE `≤ 1.5 m/s`；
  - `20.46 Msps` 持续流 `≥180 s` 实测 **`underflows=0`**（如 `25 Msps` 稳定亦一并记录，若 USB3 物理瓶颈止于 20.46 Msps，则将宽带后端默认档设为 `20.46 Msps / MCR 40.92`）；
  - CTest、Backend pytest、Web Vitest 全绿。

---

### `M9-2` · 东京 QZSS 合播实测、UB482 GAL-only 动态对照与 Web 控制台完善（P1）

- **子项 A：东京场景 `Multi L1 (GPS+GAL+QZSS)` 实测（纠正 Wave 6 内罗毕误用）**
  - **要点**：QZSS 区域星座服务亚太/日本，内罗毕仰角与健康星均不足。请使用 **`35.6762, 139.6503, 40`（Tokyo）**，先 `--dry-run` / 检查星历中可见健康 QZSS PRN（不盲开 `--qzss-ignore-health`，仅在确认健康星正常参与解算后开启发射）。
  - **目标**：在 `Multi L1 (GPS+GAL+QZSS)`（1575.42 MHz, `5.0 Msps / 40 MHz`, `gain=85 dB`, `reset + 70 s` 预热）下验证 UB482 出现 `$GQGSV` / PRN 34/35 星历且持续 PVT 不掉锁，同时采集 Mi 10 `phone_sidecar.py`。
- **子项 B：UB482 `Galileo E1 only` 动态对照（可选收口）**
  - Wave 5/6 已证实 `Multi L1` 中 GPS 锁定后可带起 GAL E1 (`GAGSV 3`, `GALEPHEMA 4`)；可用 `gain=85 dB` + `5.0 / 20.46 Msps` 测一轮纯 GAL E1 动态（`urban_stop_and_go`），明确 `ub482.dynamic` 的终态（若仍 0 观测则按 2 次止损正式定性：`GAL E1 仅在 GPS+GAL 合播下可被 UB482 稳定跟踪`）。
- **子项 C：Web 控制台同步 Wave 6 能力（UI 补全）**
  - Wave 6 已在 `dynamic_trajectory.py`、`backend` API/quick 加入 **`climb_m`**（3D 平滑爬升）及 `Multi Wideband (BDS+GPS+GAL)`（`M8-3`）；检查并补全 `web/src/` 前端控制台：
    1. 一键任务台路线配置支持填写 `climb_m`（爬升高度 m，默认 0），并传给 `/quick/start`；
    2. 选中 `Multi Wideband` 时清晰提示中心频点 `1568.259 MHz`、`20.46/25 Msps` 采样率与 `/dev/shm` 余量要求（复用 `lib/deviceCapabilities.ts`，不写重复校验）；
    3. 补充对应的 Vitest 单测并跑通 `npm test && npm run build`。

---

### `M4-2b` · B210 TX→RX 全频段传导回环物理校准（P2 · 需用户亲手接线确认）

- **前置硬条件（缺一不可）**：
  1. 用户亲手确认物理接线为 **`B210 TX0 → ≥40 dB 固定衰减器 + DC Block → B210 RX0`**（**严禁直连！B210 TX 最大约 +20 dBm**）；
  2. 服务器 `NO_TX` 且 FPGA MD5 校验通过 (`f8a3511c7a2a5d13ed07a494b49c874e`)；
  3. 先运行默认 dry-run 检查计划表再执行。
- **执行命令**：
  ```bash
  python python/loopback_cal.py --execute --confirm-attenuated-loopback --out-json cal/b210_2548123.json
  ```
- **验收**：生成全 8 个中心频点（含 `1176.45`、`1561.098`、`1568.259`、`1575.42`、`1602.0 MHz` 等）实测相对增益平坦度（dBFS）、SNR 与 TCXO 频偏（ppm），将校准结论写入 `EVIDENCE_LOG.md` 与 `HARDWARE_AND_SAFETY.md`（`cal/*.json` 按红线不入库）。

---

### `M6` · 硬件扩展阶段（P4 · 未购置新硬件前暂缓）

1. **第二台 SDR / 共时钟双 LO**：真双频同发 **`L1+L5`** / **`E1+E5a`** / **`B1I+B2a`**，以及 **`B1I+B3I`** / **`B1I+B2I`** / **`G1+G2`** / **`L1+L2C`** / **`E1+E5b`** 实测 UB482 与 Mi 10。
2. **新接收机（PocketSDR / Unicore UM980 / Septentrio）**：对已完成自检的 **`GPS L1C`**、**`BeiDou B1C`**、**`BeiDou B2a`**、**`BeiDou B2b`** 做外部接收机端到端静态与动态 PVT 验证。
