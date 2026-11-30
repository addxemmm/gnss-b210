# 可执行开发与验证任务卡 (`BACKLOG.md`)

> **当前硬件资产边界（2026-11-30 更新）**：聚焦 **1× USRP B210 mini** + **Xiaomi Mi 10 (`e03e3272`)** + **Unicore UB482 (`COM5`)** 全自动化测试台（Track A 纯软件任务 `M7-1` / `M8-1` / `M4-2a` 已全部交付并通过离线验证；第二台 SDR / PocketSDR / UM980 未接入前，原 `M6` 长期保留）。
>
> **当前待办主线（Track B · 全部依赖屏蔽箱/真机硬件接入，当前保持 `NO_TX`）**：
> - **`M7-2`（3 设备屏蔽箱真机验证）** → **`M8-2`（双机遮挡重捕实测 + `B1I+L1+E1` 宽带合播探索）** → **`M4-2b`（人工确认 ≥40 dB 衰减回环后测 B210 8 频段校准）**。
>
> ### 🔁 任意 Agent 收尾强制同步协议（Done-Means-Documented & Synced）
> **不论使用 Antigravity / OpenCode / DeepSeek / Claude Code / Codex，每完成一项功能开发、Bug 修复或真机实测，收尾前必须同步完成以下 5 步，否则不算完成**（改动与技术手册同步映射见 [`../AGENT_GUIDE.md`](../AGENT_GUIDE.md)）：
> 1. **确认硬件安全**：若启动过任何发射，调用 `POST /api/v1/quick/stop`，确认服务器 `pgrep -a gnss-tx` 为空（`NO_TX`）。
> 2. **补全技术文档与证据**：按 [`../AGENT_GUIDE.md`](../AGENT_GUIDE.md) 映射表补全受影响的 `handbook/*.md` / `testing/VALIDATION_SOP.md` / `presets/README.md`，并将实测数据、采样率、误差、`underflows` 与根因记入 [`../testing/EVIDENCE_LOG.md`](../testing/EVIDENCE_LOG.md)。
> 3. **更新进度数据源**：更新 [`status.json`](status.json)（信号状态/备注、`test_counts`、里程碑、`changelog`、**`next_up`**、`git_baseline`），随后执行 `python python/render_progress.py` 与 `python python/render_progress.py --check` 自动刷新 [`PROGRESS_TABLE.html`](PROGRESS_TABLE.html) 与 [`PROGRESS_TABLE.md`](PROGRESS_TABLE.md)。
> 4. **更新本任务书**：在 `BACKLOG.md` 勾选已完成任务卡、写入最新实测数值，并刷新下方 **「🎯 当前状态与立即可执行的下一步（Next Up）」**（若本地存在未入库的 `AGENTS.md`，一并更新其当前基线指针）。
> 5. **校验、汇报与双端推送**：跑通对应单测，在回复中列出本次同步的文档清单，并按 Conventional Commits 提交至 `main`、推送 `origin main`（GitHub）与 `deploy main`（Linux 服务器）。
>
> **止损规则**：同一项实测/编译错误**连续失败 2 次**或与预判矛盾时，**立即停止发射、保存原始日志并向用户汇报根因**，禁止盲目改写核心协议或重复试错。
> **严禁在未确认物理衰减连接（≥40 dB 传导/屏蔽）和 FPGA MD5 时开启真实发射（`--tx` / `tx=true`）。**

---

## 🎯 当前状态与立即可执行的下一步（Next Up）

> **当前基线（2026-11-30 · Wave 6）**：Rust `273` / Backend `317` / Python `91` / Web `19` + CTest 全绿 · UB482 动态 3/3（P95 GPS `3.40` / B1I `6.31` / GLO `6.16 m`）· 900 s 高速 GPS/B1I PASS（GLO 位置 PASS、`uf=4`）· B1I/Multi L1 遮挡 `reacq 2.0 s` · 200 m 爬坡 Up P95 `9.38/8.20 m` · 副频 B3I/B2I/L2C 均 0 观测 · 宽带 `B1I+GPS+GAL` 代码/离线 IQ 完成（22 星、`clipped 0`），真机 25/20.46 Msps 因 underflow 未锁定 · **`NO_TX`**。

1. **`[M7-2 · P1 · 剩余]`** UB482 动态 3/3、900 s 高速 GPS/B1I、`Multi L1` 带 E1 已完成；剩余 **副频交接**（`B1I→B3I/B2I`、`L1→L2C`）与 **GAL-only 动态**。
2. **`[M8-2 · P2 · 剩余]`** UB482 GPS 遮挡 210–230 s 已 PASS（丢锁 21 历元、`reacq 2.0 s`、post P95 `2.20 m`）；Mi 10 需改用 **B1I 或 Multi L1** 遮挡轮，生成 `dual_rx_report.py` 双机对比报告；可选 `B1I+L1+E1` 宽带合播。
3. **`[M4-2b · P2 · 物理衰减回环]`** 待用户亲手确认 `TX0 → ≥40 dB 衰减 + DC Block → RX0` 后，运行 `python/loopback_cal.py --execute --confirm-attenuated-loopback --out-json cal/b210_2548123.json`。

---

## ✅ 已完成 / 已收口基线（Archive Summary，勿重复返工）

| 阶段 / 卡片 | 状态 | 核心交付与实测结果（详情见 `EVIDENCE_LOG.md`） |
|---|---|---|
| **`M1`** · 工程重构与 SSOT | ✅ PASS | `GNSS/` 4 目录精简、`presets/{gnss-sdr,scenes}` 分离、`status.json -> render_progress.py -> PROGRESS_TABLE.{html,md}`、`docs/AGENT_GUIDE.md` |
| **`P0-0` / `P0-0b`** · 控制面流式真值 | ✅ PASS | 多 chunk `truth.csv` 连续拼接（边界 UTC 去重 + 换行修复）、路线 0.1 s 对齐、`stream_storage=shm|disk` 暴露、`LIVE_TX_CAP_S=1800 s`；后端服务器 `267 passed` |
| **`P0-1`** · GPS LNAV 历书 `δi` | ✅ 编码已修 | `crates/gnss-core/src/lnav.rs` 修复 16-bit `δi = i0 - 0.30`；Rust `269 passed` |
| **`M2`** · Mi 10 静/动/900s/TTFF | 🟡 **实质结项** | **BDS/GAL/GLO 三信号全场景闭环**（600 s + 走停 + 900 s + TTFF `3×10` **29/30=96.7%**）；GPS L1 150 s 短采证实 `eph/alm=true` 但高通 HAL `el=0/used=false`，保持 600 s 历史基线结项 |
| **`M3-1 ~ M3-4`** · UB482 主频 | ✅ **3/16 主频 PASS** | `receiver_probe.py ub482`；✅ GPS L1 `5.2 m`、✅ BDS B1I `4.2 m`、✅ **GLO G1 预热 55 s `3.54 m`**；**`CONFIG SIGNALGROUP` 永久禁用** |
| **`M3-5 Part A/B`** · 交接与离线审计 | ✅ **Part A/B 完成** | `ub482_handover.py` 实测 `G1→G2`（13.7 s gap）带起 **7 星 G2**；Part B 对照 ICD 审计 E1 CBOC/CS25/I-NAV 与 QZSS 均无位级违规 |
| **`M4-1b`** · GNSS-SDR 动态验收 | ✅ **9/11 @ 15 m/s** | 平滑轨迹修复后 BDS B1I (`78.4 m`) / GAL E5A (`22.2 m`) / GPS L2C (`40.8 m`) 通过；GPS L5 (`26.2 m`) & BDS B3I (`21.6 m`) 在 8 m/s 下亦通过（保留 15 m/s partial） |
| **`M5-1` & `M5-2`** · 平台工程化 | ✅ **PASS** | `M5-1` Web 多 SDR 能力门禁/磁盘告警（11 Vitest + build OK）；`M5-2` C++ `HackrfSink` 条件编译与 `sc16→sc8` CTest 完成，`uhd` 零回归 |
| **`M7-1`** · 同频多星座合播 (`1575.42 MHz`) | ✅ **PASS（离线双链）** | Rust/CLI/Backend/Web 全链路（`Multi L1 (GPS+GAL)` & `Multi L1 (GPS+GAL+QZSS)`）；120 s 复合 IQ 过 GNSS-SDR `GPS_L1CA` (`33.5 m`) & `GAL_E1` (`30.7 m`) 双链 |
| **`M8-1`** · 遮挡重捕 + 双机对比报告 | ✅ **PASS（离线实测）** | `--outage`（noise 连续 + 分块自动平移裁剪）+ Web 遮挡输入 + `dual_rx_report.py`；180 s `--outage 90:105` 验证停滞期 0 定位、出窗口重捕 `4732` 历元 (`31.4 m`) |
| **`M4-2a`** · 回环校准工具与安全锁 | ✅ **PASS（离线+单测）** | `python/loopback_cal.py`（8 频段 dry-run、`--confirm-attenuated-loopback` 硬件锁、纯 Python FFT/ppm 测算）+ 3 mock/offline 单测 |
| **`M7-2`** · 增益抽检 + UB482 动态 3/3 + Multi L1 带 E1 | ✅ **动态完成（真发）** | `gain=45/50/65/75/80` 零观测→**85 dB 稳定**（B1I 900 s `89.75 dB`）；GPS/B1I/GLO 城市动态 P95 `3.40/6.31/6.16 m`（3D `14.98/7.44/7.21 m`，速度 `0.85/0.72/0.84 m/s`）；900 s 高速 GPS `18.1 km/1.53 m`、B1I `18.1 km/2.86 m`，`uf=0`；Multi L1 `used=15`、GAL `GAGSV 3` 星、缓存 `GALEPHEMA=4` |
| **`M8-2`** · UB482 动态隧道遮挡 | ✅ **UB482 PASS（真发）** | GPS L1 `outage 210–230 s`：丢锁 **21** 历元、`reacq_s=2.0 s`、post P95 `2.20 m` / 3D `8.73 m`、`uf=0`；Mi 10 GPS 受 HAL 限制，双机轮次留待 B1I/GAL |
| **Wave 6** · 遮挡/900 s/爬坡/副频/宽带 | 🟡 **大部分 PASS，宽带真机止损** | B1I+Multi L1 遮挡均 `reacq 2.0 s`；爬坡 30/50 m/s Up P95 `9.38/8.20 m`、`uf=0`；GLO 900 s 位置 PASS 但 `uf=4`；`B1I→B3I/B2I`、`L1→L2C` 副频 0 观测；宽带 22 星离线 `clipped 0`，真机 25/20.46 Msps `uf=8/3` 未锁定 |
| **`UI-1`** · 任务台信号真值联动 | ✅ **PASS（web 19 单测）** | `lib/signalScope.ts` 分离「正在发射 / 下次发射」；状态栏 + 信号卡 + 发射坞以 `QuickSession.signal+mode` 为准；星座瓦片「发射中」标记 + 信号下拉仅列当前星座信号（与瓦片严格联动）；刷新/跨页启动不再误显示默认 `GPS L1 C/A` |

---

## Track A · 纯软件与离线进阶任务卡（✅ 2026-11-30 已全部完成）

### `M7-1` · 单台 B210 `1575.42 MHz` 同频多星座合播全链路（✅ 已验收）
- **已落地文件**：`crates/gnss-cli/src/main.rs`、`crates/gnss-synth/src/lib.rs`、`backend/app/{api/gnss.py,services/defaults.py,services/quick.py,services/jobs.py}`、`backend/tests/test_multiconst_outage.py`、`web/src/{lib/format.ts,lib/__tests__/format.test.ts}`。
- **实测结果**：120 s `GPS L1 + Galileo E1`（5.0 Msps, 14 颗星, `clipped 0`）在同一 IQ 上通过 `GPS_L1CA`（8 星, 3714 PVT, 3D 33.5 m）与 `GAL_E1`（6 星, 3708 PVT, 3D 30.7 m）。

---

### `M8-1` · 隧道遮挡重捕（`--outage`）仿真 + 双机对比报告生成器（✅ 已验收）
- **已落地文件**：`crates/gnss-synth/src/{synth.rs,lib.rs}`、`crates/gnss-cli/src/main.rs`、`backend/app/{models.py,api/quick.py,api/jobs.py,services/quick.py,services/jobs.py}`、`web/src/{lib/api.ts,lib/deviceCapabilities.ts,components/console/RfTunePanel.tsx,pages/Console.tsx,lib/__tests__/outage.test.ts}`、`python/{dual_rx_report.py,tests/test_dual_rx_report.py}`。
- **实测结果**：180 s `--outage 90:105` 在 `[91.5, 104.5] s` 内 0 次定位，离开遮挡后热重捕获恢复 `4732` 历元（末次 3D 31.4 m）；Rust/Backend/Web/Python 单测全绿。

---

### `M4-2a` · B210 TX→RX 全频段回环校准脚本与 mock 单测（✅ 已验收）
- **已落地文件**：`python/loopback_cal.py`、`python/tests/test_loopback_cal.py`（未带 `--confirm-attenuated-loopback` 时拒绝 `--execute`，纯 Python Parseval + 抛物线插值精确复现 ppm 与 `-6.02 dBFS` 电平）。

---

## Track B · 现有 3 设备屏蔽箱真机验证任务卡（B210 + Mi 10 + UB482）

### `M7-2` · `45 dB` 增益抽检 + UB482 动态路线 `3/3` + `GPS+GAL` 合播 & 副频交接（P1）
- **前置**：确认屏蔽箱关闭、Mi 10 (`e03e3272`) ADB 在线 + 飞行模式、UB482 (`COM5 @ 115200`) 就绪、服务器 `NO_TX` 且 `/dev/shm ≥ 12.5 GB`。
- **分步实施**：
  1. **`45 dB` 增益链路抽检**：用当前默认 `gain=45 dB` 发射 90 s `BeiDou B1I`，记录 Mi 10 与 UB482 实收 C/N0（若低于 40 dB-Hz 无法稳定 Fix，记录链路损耗并调回合适默认，同时记入 `HARDWARE_AND_SAFETY.md`）。
  2. **UB482 动态路线验收（冲刺 `3/3`）**：用 `receiver_probe.py ub482 --serial COM5 --truth <truth.csv>` 对 UB482 已通的 3 个主频（`GPS L1`、`BeiDou B1I`、`GLONASS G1` 先预热 60 s 后走完 `urban_stop_and_go` 或等效动态轨迹），把 `ub482.dynamic` 刷至 `pass`。
  3. **同频多星座合播实测 (`GPS L1 + GAL E1` / `+ QZSS`)**：观察合播在 **Mi 10** 上的多星座 Fix 与精度提升，同时查 **UB482** 在 GPS 已锁定时间/位置基准的前提下能否带出 Galileo E1 `OBSVMA`！
  4. **UB482 主→副频交接补测**：确认主频连续 `OBSVMA >= 4` 后，用 `ub482_handover.py` 补测 `b1i-b3i`、`b1i-b2i`、`l1-l2c`（**严禁 `CONFIG SIGNALGROUP`/`freset`/`saveconfig`**）。
- **量化验收门禁**：UB482 动态 3D 误差 ≤ `30 m`；全部数据写入 `EVIDENCE_LOG.md`、`status.json` 与 `PROGRESS_TABLE`。

---

### `M8-2` & `M4-2b` · 双机遮挡重捕实测 / 宽带合播探索 / B210 回环校准（P2）
- **`M8-2`**：1) 用 `--outage 120:150` 在屏蔽箱测 Mi 10 + UB482 的遮挡后热重捕时间，生成 `dual_rx_report.py` 双机对比报告；2) 可选探索：利用 B210 `56 MHz` 瞬时带宽，测试以 `1568.259 MHz`、`fs=25–30 Msps` 数字搬移同发 `BeiDou B1I (1561.098)` + `GPS L1 / GAL E1 (1575.42)`（频差仅 `14.322 MHz`）。
- **`M4-2b`**：待你亲手确认 `TX0 → ≥30–40 dB 固定衰减器 → RX0` 接好后，运行 `python/loopback_cal.py` 生成 `cal/b210_2548123.json`。
