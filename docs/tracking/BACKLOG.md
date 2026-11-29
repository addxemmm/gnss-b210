# 可执行开发与验证任务卡 (`BACKLOG.md`)

> **当前硬件资产边界（2026-11-29 确认）**：聚焦 **1× USRP B210 mini** + **Xiaomi Mi 10 (`e03e3272`)** + **Unicore UB482 (`COM5`)** 全自动化测试台（iPhone SE 2 支持范围与 Mi 10 高度重合且缺少 ADB 原始观测量/星历采集，不单独纳管；第二台 SDR / PocketSDR / UM980 未接入前，原 `M6` 长期保留）。
>
> **双轨执行总顺序**：
> - **Track A（纯软件/离线高价值，零射频立即可做）**：**`M7-1`（单 B210 `1575.42 MHz` 同频多星座合播全链路） → `M8-1`（`--outage` 隧道遮挡重捕 + `dual_rx_report.py` Mi 10/UB482 双机对比） → `M4-2a`（`loopback_cal.py` 与 mock 单测）**。
> - **Track B（现有 3 设备屏蔽箱真机验证）**：**`M7-2`（`45 dB` 增益抽检 + UB482 动态路线 `3/3` + `GPS+GAL` 合播测 UB482 E1 + `B1I→B3I/L1→L2C` 交接） → `M8-2`（Mi 10 + UB482 遮挡重捕实测 + `B1I+L1+E1` 宽带合播探索） → `M4-2b`（人工确认衰减回环后测 8 频段校准）**。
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

> **当前基线（2026-11-29 晚 · `8a0975d`+）**：Rust `269` / Backend `267` / Python `66` / Web `11` + CTest 全绿 · 代码 & 自检 **16/16** · GNSS-SDR **11/16** 静态 PASS + **9/11 @ 15 m/s** 动态 PASS（L5 / B3I 在 8 m/s 下亦 PASS）· Mi 10 BDS/GAL/GLO 静/动/900s/`3×10` TTFF **29/30 (96.7%)** 闭环、GPS 以 HAL 限制结项 · UB482 **3/16** 主频 PASS（GPS `5.2 m` / B1I `4.2 m` / GLO `3.54 m`）+ `G1→G2` 带起 7 星 G2 + Part B 离线 ICD 审计通过 · `M5-1` 与 `M5-2` 均已完成。

1. **`[M7-1 · P0 · 纯软件立即可做]`** 打通 **单台 B210 `1575.42 MHz` 同频多星座合播**（`GPS L1 + GAL E1`、`GPS L1 + GAL E1 + QZSS L1`）的 `gnss-cli`、后端控制面、Web 控制台组合预设与 GNSS-SDR 离线双链验收。
2. **`[M8-1 · P1 · 纯软件立即可做]`** 为 `gnss-synth` / `gnss-cli` 与控制面增加 **隧道遮挡窗口（`--outage start:end`）**，并开发 `python/dual_rx_report.py` 输出 **Mi 10 + UB482** 双机自动化对比报告。
3. **`[M7-2 · P1 · 屏蔽箱双机验收]`** 抽检 `45 dB` 新默认增益链路 C/N0；补齐 **UB482 动态路线验收**（GPS L1 / BDS B1I / GLO G1，对表 `truth.csv`）；验证 **`GPS+GAL` 合播**在 Mi 10 与 UB482 上的表现，并补测 UB482 `B1I→B3I/B2I` 与 `L1→L2C` 交接。
4. **`[M4-2 · P2 · 离线脚本 + 物理回环]`** 先写 `python/loopback_cal.py` + mock 单测；物理确认 `TX0 → ≥30–40 dB 衰减 → RX0` 后测 B210 全 8 频段平坦度与 TCXO 频偏。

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

---

## Track A · 纯软件与离线进阶任务卡（不依赖发射，立即可执行）

### `M7-1` · 单台 B210 `1575.42 MHz` 同频多星座合播全链路（P0 · 首项任务）
- **背景与价值**：单台 B210 虽然共 TX LO 无法跨 L1–L5（399 MHz），但 `GPS L1 C/A`、`Galileo E1`、`QZSS L1 C/A` 中心频点完全相同（均在 `1575.42 MHz`！`gnss-sim` 底层其实已经支持 `--galileo` / `--with-gps`，但后端 `quick.py` 与前端目前锁死了“每次只发一个单信号”，仅允许 `QZSS --with-gps`）。打通同频多星座合播后，可全面提升 **Mi 10 与 UB482** 多系统联合定位精度与可用星数，并验证 `GPS + GAL` 同频辅助能否带动 UB482 出 Galileo E1 观测！
- **涉及文件 / 符号**：
  - `crates/gnss-cli/src/main.rs`（核查 `--galileo` 与 `--with-gps` / `--qzss` 组合发射、功率归一化与 `truth.csv` 多星座行记录）
  - `backend/app/services/defaults.py`、`backend/app/services/quick.py`、`backend/app/models.py`（新增多星座合播信号档位，如 `L1 合播 (GPS + GAL)`、`L1 合播 (GPS + GAL + QZS)`，保持既有 16 个单信号 100% 向后兼容）
  - `backend/tests/test_multiconst.py`（新增单元测试）
  - `web/src/components/console/SignalPickerCard.tsx`、`web/src/pages/Console.tsx`
- **分步实施清单**：
  1. 检查并完善 `crates/gnss-cli/src/main.rs`：确认同时启用 `GPS L1 + Galileo E1`（或 `+ QZSS L1`）时各星座卫星上限合理、合成缩放按 `1/sqrt(N)` 无溢出削波、`truth.csv` 覆盖全部合播星座 PRN，补充 Rust 单元测试。
  2. 在 `backend/app/services/defaults.py` 与 `quick.py` 新增至少 2 项同频组合信号预设（`L1 合播 (GPS + GAL)`、`L1 合播 (GPS + GAL + QZS)`，频点 `1575.42 MHz`，推荐 `5.0 Msps`、`MCR 40 MHz`），保证 `GET /api/v1/gnss/capabilities` 正常暴露且后端 `pytest` 通过。
  3. 前端 `SignalPickerCard.tsx` / `Console.tsx` 正常分组展示合播档位并套用默认参数（`cd web && npm test && npm run build` 通过）。
  4. **离线双链验收**：在服务器 `ssh gnss-b210` 用 `gnss-sim` 生成 1 份 120 s `GPS L1 + GAL E1` 合播 IQ（测完删 `rf.iq`），分别跑 `scripts/validate_iq.sh --signal GPS_L1CA` 与 `--signal GAL_E1`，证明同一份 IQ 中双星座均可独立过 PVT（3D ≤ 50 m），写入 `EVIDENCE_LOG.md`。
- **止损规则**：若混合合成导致削波或 C/N0 下降 > 6 dB，先校准 `gnss-synth` 多系统合成权重并补单测再跑离线验证。

---

### `M8-1` · 隧道遮挡重捕（`--outage`）仿真 + 双机对比报告生成器（P1 · 纯离线代码）
- **目标与价值**：支持在轨迹中配置秒级信号消失窗口（模拟进隧道/高架桥遮挡），并用自动化报告把 **Mi 10 (`receiver_probe` JSON)** 与 **UB482 (`receiver_probe` JSON)** 的冷启动、稳态精度、遮挡后热重捕时间汇总对比。
- **涉及文件 / 符号**：
  - `crates/gnss-synth/` & `crates/gnss-cli/src/main.rs`（新增 `--outage <start_s:end_s>` 可重复参数；遮挡区间内仅保留热噪声，轨道与电文/TOW 持续演进，出窗口后载波/码/电文无缝连续恢复）
  - `backend/app/models.py`、`backend/app/services/quick.py`（透传可选 `outage_windows: list[[float, float]]`）
  - 新增 `python/dual_rx_report.py` 与 `python/tests/test_dual_rx_report.py`（解析 Mi 10 + UB482 JSON 输出，生成 Markdown + HTML 横向对比报告）
- **分步实施清单**：
  1. 在 Rust 合成循环接入 `outage_windows`，补 Rust 单测验证遮挡段仅剩热噪声、出遮挡后相关峰/电文无缝衔接。
  2. 后端透传 `outage_windows` 并补 Pytest 单测；GNSS-SDR 离线跑 1 条含 `120–145 s` 遮挡的轨迹验证失锁后可重捕。
  3. 开发 `python/dual_rx_report.py` 与单元测试，并同步 `SIGNAL_ENGINE_GUIDE.md`、`OPS_STORAGE_API.md`、`VALIDATION_SOP.md`。
- **验证命令与量化 PASS 门禁**：`cargo test`、`backend/.venv/bin/pytest -q`、`python -m pytest python/tests -q` 全绿。

---

### `M4-2a` · B210 TX→RX 全频段回环校准脚本与 mock 单测（P2 · 纯离线代码）
- 新增带 `--confirm-attenuated-loopback` 强安全锁的 `python/loopback_cal.py` 与 `python/tests/test_loopback_cal.py`（仅离线与 mock 验证，**未接衰减直连线前严禁运行真机模式**）。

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
