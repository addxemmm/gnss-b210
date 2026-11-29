# 可执行开发与验证任务卡 (`BACKLOG.md`)

> **当前硬件资产边界（2026-11-29 确认）**：仅围绕 **1× USRP B210 mini** + **Xiaomi Mi 10** + **iPhone SE 2** + **Unicore UB482** 开展工作（第二台 SDR / PocketSDR / UM980 未接入前，原 `M6` 长期保留）。
>
> **双轨执行总顺序**：
> - **Track A（纯软件/离线高价值，零射频立即可做）**：**`M7-1`（单 B210 `1575.42 MHz` 同频多星座合播全链路） → `M7-2a`（iPhone SE 2 通用 `gpx_validate.py` 与单测） → `M8-1`（`--outage` 隧道遮挡重捕 + `multi_rx_report.py` 三机对比） → `M4-2a`（`loopback_cal.py` 与 mock 单测）**。
> - **Track B（现有 4 设备屏蔽箱真机验证）**：**`M7-2b`（`45 dB` 增益抽检 + iPhone SE 2 五星座 & 合播首测） → `M7-3`（UB482 动态路线验收 + `GPS+GAL` 合播带 E1 + `B1I→B3I/L1→L2C` 交接） → `M8-2`（三机同箱遮挡重捕 + `B1I+L1+E1` 宽带合播探索） → `M4-2b`（人工确认衰减回环后测 8 频段校准）**。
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

> **当前基线（2026-11-29 晚 · `5f74f66`+）**：Rust `269` / Backend `267` / Python `66` / Web `11` + CTest 全绿 · 代码 & 自检 **16/16** · GNSS-SDR **11/16** 静态 PASS + **9/11 @ 15 m/s** 动态 PASS（L5 / B3I 在 8 m/s 下亦 PASS）· Mi 10 BDS/GAL/GLO 静/动/900s/`3×10` TTFF **29/30 (96.7%)** 闭环、GPS 以 HAL 限制结项 · UB482 **3/16** 主频 PASS（GPS `5.2 m` / B1I `4.2 m` / GLO `3.54 m`）+ `G1→G2` 带起 7 星 G2 + Part B 离线 ICD 审计通过 · `M5-1` 与 `M5-2` 均已完成。

1. **`[M7-1 · P0 · 纯软件立即可做]`** 打通 **单台 B210 `1575.42 MHz` 同频多星座合播**（`GPS L1 + GAL E1`、`GPS L1 + GAL E1 + QZSS L1`、`GPS L1 + QZSS L1`）的后端控制面、Web 控制台多星座选择器与 GNSS-SDR 离线同步验证。
2. **`[M7-2 · P0 · 脚本先做 + iPhone SE 2 屏蔽箱首测]`** 先离线写出 `python/gpx_validate.py` 与单测；进屏蔽箱后先抽检 `45 dB` 增益链路 C/N0，再用 **iPhone SE 2** 对 `GPS L1 / GAL E1 / BDS B1I / GLO G1 / QZSS L1` 及同频合播完成独立 GPX 验收（顺带绕开 Mi 10 高通 HAL 限制重验 GPS L1）。
3. **`[M7-3 · P1 · UB482 动态 + 合播/交接补测]`** 补测 UB482 **动态路线**（GPS L1 / BDS B1I / GLO G1，对表 `truth.csv`），测 `GPS+GAL` 同频合播能否带起 UB482 E1 观测，并用带熔断的 `ub482_handover.py` 补测 `B1I→B3I/B2I` 与 `L1→L2C`。
4. **`[M8-1 · P1 · 纯软件进阶能力]`** 为 `gnss-synth` / `gnss-cli` 与控制面增加 **隧道遮挡窗口（`--outage start:end`）**，并开发 `python/multi_rx_report.py` 输出 Mi 10 + iPhone SE 2 + UB482 三机对比验收报告。
5. **`[M4-2 · P2 · 离线脚本 + 物理回环]`** 先写 `python/loopback_cal.py` + mock 单测；物理确认 `TX0 → ≥30–40 dB 衰减 → RX0` 后测 B210 全 8 频段平坦度与 TCXO 频偏。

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
- **背景与价值**：单台 B210 虽然共 TX LO 无法跨 L1–L5（399 MHz），但 `GPS L1 C/A`、`Galileo E1`、`QZSS L1 C/A` 中心频点完全相同（均在 `1575.42 MHz`！`gnss-sim` 底层其实已经支持 `--galileo` / `--with-gps`，甚至 `GPS+GAL`、`GPS+GAL+QZSS` 同频合播，但后端 `quick.py` 与前端目前锁死了“每次只发一个单信号”，仅允许 `QZSS --with-gps`）。打通同频多星座合播后，可显著提升 **iPhone SE 2 / Mi 10 / UB482** 多系统联合定位精度、冷启动速度，并测试 `GPS+GAL` 辅助能否带动 UB482 出 Galileo E1 观测！
- **涉及文件 / 符号**：
  - `crates/gnss-cli/src/main.rs`（核查 `--galileo` 与 `--with-gps` / `--qzss` 组合发射、功率归一化与 `truth.csv` 多星座行记录）
  - `backend/app/services/defaults.py`、`backend/app/services/quick.py`、`backend/app/models.py`（新增多星座合播信号档位或请求字段，如 `GPS L1 + Galileo E1`、`GPS L1 + Galileo E1 + QZSS L1`，保持所有既有单信号向后兼容）
  - `backend/tests/test_quick_stream_truth.py`（或新建 `backend/tests/test_multiconst.py`）
  - `web/src/components/console/SignalPickerCard.tsx`、`web/src/pages/Console.tsx`（在 `1575.42 MHz 合播` 分组下直接可选）
- **分步实施清单**：
  1. 先检查并完善 `crates/gnss-cli/src/main.rs`：确认当同时启用 `GPS L1 + Galileo E1`（或 `+ QZSS L1`）时，各星座星数上限合理分配（例如各 ≤6–8 颗防止总卫星数超 16 颗过载）、采样率默认 `≥2.5 Msps`（或推荐 `5.0 Msps` 保 E1 BOC 清晰）、`truth.csv` 与合成缩放无溢出截断，并补 Rust 单测（验证同时包含 G/E 或 G/E/J 星，且波形不过载）。
  2. 在 `backend/app/services/defaults.py` 与 `quick.py` 新增两项同频组合信号配置（例如 `"L1 合播 (GPS + GAL)"` 与 `"L1 合播 (GPS + GAL + QZS)"`，频点 `1575.42 MHz`，推荐 `fs=5.0 Msps`、`MCR=40 MHz`）；保证 `GET /api/v1/gnss/capabilities` 正常暴露且前后端单测全绿。
  3. 前端 `SignalPickerCard.tsx` / `Console.tsx` 无需复杂改版即可把组合档位作为分组展示并正确套用默认配置（通过 `cd web && npm test && npm run build`）。
  4. 在服务器用 `gnss-sim` 离线生成 1 份 120 s `GPS L1 + GAL E1` IQ，分别用 `scripts/validate_iq.sh` 跑 `GPS_L1CA` 与 `GAL_E1` 两条解算链，证明同一个 IQ 文件里双系统均能独立通过 PVT！
- **验证命令与量化 PASS 门禁**：
  - `cargo test`、`backend/.venv/bin/pytest -q`、`cd web && npm test && npm run build` 全绿。
  - GNSS-SDR 对同一份 `GPS+GAL` 混合 IQ 分别解算 `GPS_L1CA` 与 `GAL_E1` 均输出 `RESULT: PASS`（3D 误差 ≤ `50 m`）。
- **止损规则**：若混合合成导致 IQ 峰值削波（clipping）或 GNSS-SDR C/N0 下降 > 6 dB，按 `1/sqrt(N)` 严格校准 `gnss-synth` 多系统合成增益权重并补单元测试。

---

### `M7-2a` · iPhone SE 2 通用 GPX 验收工具与单测（P0 · 纯离线代码）
- **目标与价值**：让未越狱的 **iPhone SE 2** 零门槛接入自动化定量验收：手机在屏蔽箱跑完定位并导出标准 `.gpx` 轨迹后，直接用 `python/gpx_validate.py` 与服务器 `truth.csv` 对齐时间、计算 2D/3D 误差与速度误差并输出 `PASS/FAIL` JSON/终端报告。
- **涉及文件 / 符号**：
  - 复用 `python/receiver_probe.py` 中的 `TruthRow`、UTC 解析与 ENU 误差函数（不重复造轮子！）
  - 新增 `python/gpx_validate.py` 与 `python/tests/test_gpx_validate.py`
  - 同步文档：`docs/testing/VALIDATION_SOP.md`
- **分步实施清单**：
  1. 使用 Python 标准库 `xml.etree.ElementTree`（零新增第三方依赖！）解析 GPX 1.0/1.1 `<trkpt lat="" lon="">` 的 `<ele>`、`<time>` 与可选 `<extensions>`/`<speed>`，按相邻点差分计算缺省速度并支持 UTC 时间偏移检查。
  2. 支持：`--gpx <file>`、`--truth <truth.csv>`、`--mode static|route`、`--lat/--lon/--alt`（无 truth 时可用静态参照）、`--tolerance-m 30`、`--speed-tolerance-mps 2.5`、`--since <UTC>`、`--json-out <out.json>`。
  3. **海拔基准提醒**：iPhone GPX `<ele>` 为海拔高（正高 / MSL），而 `truth.csv` 为 WGS84 椭球高（北京/莫斯科/内罗毕相差约 `8–20 m`），因此门禁默认以 **水平 2D 误差（≤ 30 m）与速度误差（≤ 2.5 m/s）为主要 PASS 判定指标**，3D 误差单独报告供参考（文档明确写清大地水准面差距）。
  4. 编写 ≥ 8 个单元测试（静态 PASS、动态轨迹 PASS、超误差 FAIL、缺失时间/坐标异常、带海拔差异水平判定、JSON 输出）。
- **验证命令与量化 PASS 门禁**：
  - `python -m pytest python/tests -q` 全绿。

---

### `M8-1` · 隧道遮挡重捕（`--outage`）仿真 + 三机对比报告生成器（P1 · 纯离线代码）
- **目标与价值**：从“能定位/能跑轨迹”升级为“**真机鲁棒性基准评测**”——支持按秒级配置信号消失窗口（模拟进隧道/高架桥遮挡），并用统一报告横向对比 **Mi 10 vs iPhone SE 2 vs UB482** 的冷启动、稳态精度、遮挡后热重捕时间（Re-acquisition Time）！
- **涉及文件 / 符号**：
  - `crates/gnss-synth/` & `crates/gnss-cli/src/main.rs`（新增 `--outage <start_s:end_s>` 参数，可重复传入多个区间；在遮挡区间内将卫星信号幅度平滑衰减 60 dB 或置零但保留背景热噪声与真实卫星运动/电文时间演进！）
  - `backend/app/models.py`、`backend/app/services/quick.py`（支持透传可选 `outage_windows: list[[float, float]]`）
  - 新增 `python/multi_rx_report.py` 与 `python/tests/test_multi_rx_report.py`（输入 Mi 10 `receiver_probe` JSON、iPhone SE 2 `gpx_validate` JSON、UB482 `receiver_probe` JSON，生成可读 Markdown + HTML 横向对比表）
- **分步实施清单**：
  1. 在 Rust 合成循环中接入 `outage_windows`（在指定 `[t0, t1]` 秒区间仅保留高斯热噪声，不发卫星信号；出隧道 `t > t1` 时相位/码/多普勒/TOW 无跳变地连续恢复），添加 Rust 单元测试验证遮挡区间内 RMS 等于纯噪声、出窗口后相关峰与电文无缝恢复。
  2. 后端透传参数并补 Pytest 单测；GNSS-SDR 离线跑 1 条含 `120–140 s` 遮挡的 GPS/GAL 测试验证失锁后可重捕。
  3. 实现 `python/multi_rx_report.py` 与单元测试。
- **验证命令与量化 PASS 门禁**：
  - `cargo test`、`backend/.venv/bin/pytest -q`、`python -m pytest python/tests -q` 全绿；同步 `SIGNAL_ENGINE_GUIDE.md`、`OPS_STORAGE_API.md`、`VALIDATION_SOP.md`。

---

### `M4-2a` · B210 TX→RX 全频段回环校准脚本与 mock 单测（P2 · 纯离线代码）
- 仅编写 `python/loopback_cal.py` 与 `python/tests/test_loopback_cal.py`（默认 `--dry-run` 安全守卫，必须 `--confirm-attenuated-loopback` 才会触碰 `uhd`，输出 `cal/b210_2548123.json` 报告 8 频段幅频平坦度与 TCXO ppm 频偏）。**未接衰减直连线前严禁运行真机模式**。

---

## Track B · 现有 4 设备屏蔽箱真机验证任务卡

### `M7-2b` · `45 dB` 增益链路复核 + iPhone SE 2 五星座首测（P0 · 屏蔽箱）
- **前置**：屏蔽箱内放入 **iPhone SE 2**（飞行模式 + 关 Wi-Fi/蓝牙 + 开定位，装好可导出 GPX 的定位记录 App）及可同步对照的 Mi 10 / UB482；确认服务器 `NO_TX` 且 `/dev/shm ≥ 12.5 GB`。
- **分步实施**：
  1. **`45 dB` 链路抽检**：用当前默认 `gain=45 dB` 发 90 s `BeiDou B1I`，记录 UB482/Mi 10 实收 C/N0（若衰减链下 < 40 dB-Hz 无法稳定 Fix，记录链路损耗并按实验需要调回 65–85 dB，同时在 `HARDWARE_AND_SAFETY.md` 写明你的屏蔽箱链路最佳工作增益）。
  2. **iPhone SE 2 五星座静态/动态首测**（每星座 180–240 s，导出 GPX 用 `gpx_validate.py` 评分）：
     - `GPS L1 C/A`（关键！检验 iPhone SE 2 能否正常解算 GPS L1，从而完成三机对照闭环）
     - `Galileo E1`、`BeiDou B1I`、`GLONASS G1`
     - `QZSS L1 C/A`（单系统 + `1575.42 MHz` 合播 `GPS+GAL+QZS`）
- **量化验收门禁**：iPhone SE 2 GPX 对表水平 2D 误差 ≤ `30 m`、速度误差 ≤ `2.5 m/s`；结果写入 `EVIDENCE_LOG.md`、`status.json` 与 `PROGRESS_TABLE`。

---

### `M7-3` · UB482 动态路线验收 + `GPS+GAL` 合播与副频交接（P1 · 屏蔽箱）
- **分步实施**：
  1. 用 `receiver_probe.py ub482 --serial COM5 --truth <truth.csv>` 对 UB482 已通的 3 个主频（`GPS L1`、`BeiDou B1I`、`GLONASS G1` 先预热 60 s 后走完轨迹）完成 **动态路线对表验收**（冲刺 UB482 动态 `3/3 PASS`）。
  2. 发送 `M7-1` 产出的 **`GPS L1 + Galileo E1` 同频合播**，实测 UB482 在 GPS 已锁定时间/位置基准的前提下，是否会同步出 **Galileo E1 `OBSVMA`** 观测！
  3. 在 UB482 充分静置并确认主频连续 `OBSVMA >= 4` 后，用 `ub482_handover.py` 补测 `b1i-b3i`、`b1i-b2i`、`l1-l2c`（**严禁 `CONFIG SIGNALGROUP`/`freset`/`saveconfig`**）。
- **量化验收门禁**：UB482 动态 3D 误差 ≤ `30 m`；明确记录 `GPS+GAL` 合播对 UB482 E1 及副频交接的结果到 `EVIDENCE_LOG.md` 与 `status.json`。

---

### `M8-2` & `M4-2b` · 三机隧道遮挡实测 / 宽带合播探索 / B210 回环校准（P2）
- **`M8-2`**：1) 用 `M8-1` 的 `--outage 120:150` 在屏蔽箱同时测 Mi 10 + iPhone SE 2 + UB482 的热重捕时间，用 `multi_rx_report.py` 生成横向对比报告；2) 可选探索：利用 B210 `56 MHz` 瞬时带宽，测试将中心设在 `1568.259 MHz`、`fs=25–30 Msps` 时离线/在线数字搬移合播 `BeiDou B1I (1561.098)` + `GPS L1 / GAL E1 (1575.42)`（频差仅 `14.322 MHz`，完全在单台 B210 单 LO `±28 MHz` 窗内！）。
- **`M4-2b`**：待你亲手确认 `TX0 → ≥30–40 dB 固定衰减器 → RX0` 接好后，运行 `python/loopback_cal.py` 生成 `cal/b210_2548123.json`。
