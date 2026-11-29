# 可执行开发与验证任务卡 (`BACKLOG.md`)

> **双轨执行总顺序（2026-11-29 审校后更新）**：
> - **Track A（零射频/纯离线与平台工程，当前立即可执行）**：**`M4-1b`（用已修复平滑轨迹重跑 4 项 partial → 冲刺 `11/11` 全动态 PASS） → `M5-2`（第二个非 UHD 驱动 `HackrfSink` 条件编译与单测） → `M3-5 Part B`（Galileo E1 / QZSS 离线 ICD 深度审计） → `M4-2` 脚本离线部分（`loopback_cal.py` + mock 单测）**。
> - **Track B（真机专项，需屏蔽箱 + USB/COM5 就绪）**：**`M3-5b`（核验新默认 `gain=45 dB` 在屏蔽箱+衰减链下的 C/N0 链路预算，并重测 UB482 `B1I→B3I/B2I`、`L1→L2C` 主副频交接） → `M4-2` 真机闭环（人工确认 ≥30–40 dB 衰减直连后测 B210 TX→RX 全频段平坦度与频偏） → `M6`（硬件扩展：PocketSDR / UM980 / 双 LO）**。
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

> **当前基线（2026-11-29 下午 · `8387fe7`+）**：Rust `269` / Backend `262` / Python `66` / Web `11` tests 全绿 · 代码 & 自研自检 **16/16** · GNSS-SDR **11/16** 静态 PASS（动态 **7/11** PASS，已修复 `dynamic_trajectory.py` 15G 阶跃缺陷）· Mi 10 **4/4** 600 s 静/动 PASS（BDS/GAL/GLO 已全场景闭环：`900 s` **3/3**、`走停转弯` **3/3**、`3×10` TTFF **29/30=96.7%**；GPS L1 150 s 短采已定性商业 HAL 限制结项）· UB482 **3/16** 主频 PASS（GPS L1 `5.2 m`、BDS B1I `4.2 m`、GLO G1 `3.54 m`），且 **`G1→G2` 13.7 s 交接带起 7 颗 G2 观测**（`CONFIG SIGNALGROUP` 永久禁用；E1/QZSS/B3I 单发 0 观测暂停调参）· `M5-1` Web 多 SDR 能力联动与磁盘告警已落地加固。

1. **`[M4-1b · P0 · 零射频立即可做]`** 用已修复平滑余弦加减速/转弯的 `python/dynamic_trajectory.py` 与起终点追踪位移口径，在 `ssh gnss-b210` 重跑 4 项 `partial` 信号（**`BDS B1I`、`GPS L5`、`GAL E5A`、`BDS B3I`**）并复核 `GPS L2C`，冲刺 GNSS-SDR **11/11 全静+动 PASS**。
2. **`[M5-2 · P1 · 纯代码立即可做]`** 在 `cpp/gnss-tx/` 实现第二个非 UHD `SdrSink` 驱动 **`HackrfSink`**（`GNSS_TX_ENABLE_HACKRF` 条件编译、`convert_sc16_to_sc8` 饱和转换与 CTest 单测，保持 `uhd` 零回归）。
3. **`[M3-5 Part B · P1 · 纯离线代码审计]`** 对照 Galileo OS SIS ICD v2.1 与 IS-QZSS-PNT 离线核查 `crates/gnss-core` 与 `crates/gnss-synth`（E1B/E1C CBOC 分量符号、`CS25` 导频极性、I/NAV 奇偶页时序/SISA/DVS/HS、QZSS 健康字与 PRN 映射），查清 UB482 解星历却 `OBSVMA=0` 的潜在协议原因。
4. **`[M3-5b & 45 dB 增益复核 · P2 · 屏蔽箱短测]`** 因最新提交已将所有默认发射增益从 `85–89.75 dB` 下调至 **`45 dB`**，真机测前必先用 B1I/G1 抽检一次屏蔽箱衰减链下 C/N0（目标 ≥ 42 dB-Hz，若过低须修正默认值或显式传参）；主频稳定锁定后使用已加 `primary_no_obs` 熔断的 `ub482_handover.py` 补测 `B1I→B3I/B2I` 与 `L1→L2C`。
5. **`[M4-2 · P2 · 离线脚本先行 + 物理确认实测]`** 先离线实现 `python/loopback_cal.py` 与 mock 单测；待用户亲手确认 `TX0 → ≥30–40 dB 衰减 → RX0` 后测全 8 频段幅度平坦度与 TCXO ppm 频偏。

---

## ✅ 已完成 / 已收口基线（Archive Summary，勿重复返工）

| 阶段 / 卡片 | 状态 | 核心交付与实测结果（详情见 `EVIDENCE_LOG.md`） |
|---|---|---|
| **`M1`** · 工程重构与 SSOT | ✅ PASS | `GNSS/` 4 目录精简、`presets/{gnss-sdr,scenes}` 分离、`status.json -> render_progress.py -> PROGRESS_TABLE.{html,md}`、`docs/AGENT_GUIDE.md` |
| **`P0-0` / `P0-0b`** · 控制面流式真值 | ✅ PASS | 多 chunk `truth.csv` 连续拼接（边界 UTC 去重 + 换行修复）、路线 0.1 s 对齐 + `extend_hold`、`stream_storage=shm|disk` 暴露、同秒运行目录隔离、`LIVE_TX_CAP_S=1800 s`（30 min 防遗留安全上限）；后端服务器 `247 passed` / `doctor` OK |
| **`P0-1`** · GPS LNAV 历书 `δi` | ✅ 编码已修 | `crates/gnss-core/src/lnav.rs` 修复 16-bit `δi = i0 - 0.30`；Rust `269 passed`。但 950 s 复测手机仍不用广播历书，长时发射已止损，转入 `M2-4` |
| **`M2-1`** · 900 s 跨分块持续流 | 🟡 **3/4 收口** | ✅ **GAL E1**（811 历元 / h `2.2 m` / `0 uf`）、✅ **GLO G1**（849 / h `7.2 m` / `0 uf`）、✅ **BDS B1I**（803 / h `4.8 m` / `1 uf`）；⛔ GPS 950 s 已按 2 次止损收口 |
| **`M2-2`** · 城市走停 + 90° 转弯 | 🟡 **3/4 收口** | ✅ **GAL E1**（`3.8 m`）、✅ **BDS B1I**（`11.5 m`）、✅ **GLO G1**（`2.5 m` / `0 uf`）；⛔ GPS L1 归并至 `M2-4` 结项 |
| **`M2-3`** · Mi 10 `3×10` 冷启动基准 | ✅ **BDS/GAL/GLO PASS** | `python/ttff_runner.py` 实测 `29/30 = 96.7%`：BDS **10/10**（P50 `61.2 s`）、GAL **9/10**（P50 `89.6 s`）、GLO **10/10**（P50 `58.8 s`），全 Fix < 120 s |
| **`M2-4`** · GPS L1 `eph=0` 纯诊断 | ⛔ **商业 HAL 限制结项** | LNAV SF1–3 位级审计通过；150 s 短采见 12 星 `eph/alm=true` 但 `el=0/used=false`，无 HAL 拒收日志；保持 600 s 历史基线，禁盲改 |
| **`M3-1 ~ M3-4`** · UB482 串口与主频 | ✅ **3/16 主频 PASS** | `receiver_probe.py ub482`；✅ GPS L1 `5.2 m`、✅ BDS B1I `4.2 m`、✅ **GLO G1 预热 55 s 后 `3.54 m`**；E1/QZSS/B3I 止损，**`CONFIG SIGNALGROUP` 永久禁用** |
| **`M3-5 Part A`** · `G1→G2` 副频交接 | ✅ **`G2` 交接成立** | `python/ub482_handover.py` 实测 `G1→G2`（13.659 s gap）带起 **7 颗 G2 观测 / 16 历元（正常正 `psr`）**；已加固 `primary_no_obs` 熔断 |
| **`M5-1`** · Web 多 SDR 能力联动 | ✅ **PASS** | `GET /api/v1/devices` 越界阻断 Start、`gainMin..gainMax`、CH1 禁用、`SHM tmpfs` / `disk` 告警；Vitest 11 passed + `npm run build` OK |

---

## Track A · 零射频 / 纯离线与平台工程任务卡（立即可执行）

### `M4-1` / `M4-1b` · 用平滑动态轨迹补齐其余 4 项 GNSS-SDR 动态验收（P0 · 首项任务）
- **目标与当前状态**：🟡 **9/11 PASS（15 m/s 严格门禁）**：新增 `BDS B1I`（1231.9 m / 78.4 m）与 `GAL E5A`（1843.4 m / 22.2 m）动态 PASS，`GPS L2C` 新位移口径 PASS（1868.4 m / 40.8 m）。`GPS L5`、`BDS B3I` 15 m/s 仍 FAIL；8 m/s 对比 `validate_iq.sh` PASS（末点 26.2 m / 21.6 m，位移偏差 <25 m），保留 partial 并记录速度条件。
  - **2026-11-29 下午审校已修复两条脚本根因**：
    1. 修复 `python/dynamic_trajectory.py` 原先将总时间 `t` 误作段内时间导致 `t=120.1 s` 出现 15 G 速度阶跃和急转弯的问题，改为平滑余弦加减速 + 90° 缓转弯 + 终点平滑停稳（最大加速度 ≤ 3.0 m/s²）；
    2. 修复 `scripts/validate_dynamic_batch.sh` 用 `First fix → Last fix` 算位移受冷启离群点误导的问题，改为 `起点 → Last fix` 真实追踪位移 + 校验误差/期望位移一致。
- **前置条件**：服务器 `/tmp` 临时空间 ≥ 15 GB（单个 20.46 Msps 300 s IQ 约 24.5 GB，脚本已保证跑完一个立即删除 `rf.iq`）。
- **涉及文件 / 符号**：`scripts/validate_dynamic_batch.sh`、`scripts/validate_iq.sh`、`python/dynamic_trajectory.py`、`presets/gnss-sdr/*.conf`。
- **分步实施清单（`M4-1b`）**：
  1. 在 `ssh gnss-b210` 运行 `scripts/validate_dynamic_batch.sh --signals BDS_B1I,GPS_L5,GAL_E5A,BDS_B3I,GPS_L2C`，观察使用平滑轨迹后 4 项 `partial` 是否恢复锁定并达到末点 3D ≤ 100 m、位移 ≥ 1000 m（同时复核 `GPS_L2C` 新位移口径）。
  2. 若仍有 1–2 个高频宽带宽信号（如 `L5`/`E5A`/`B3I`）在 `15 m/s` 下滞后 > 100 m，允许核查对应 `presets/gnss-sdr/*.conf` 的 PLL 环路带宽或先以 `--speed 8.0` 慢速动态复测一次（需明确记录速度条件，禁止静默放宽 100 m 门禁）。
- **验证命令与量化 PASS 门禁**：
  - 本地/服务器 `python -m pytest python/tests/test_dynamic_trajectory.py -q` 全绿。
  - 服务器 `out/gnss_sdr_dyn/results.ndjson` 中目标信号 `pass == true`（目标 **11/11 全 PASS**），更新 `docs/testing/EVIDENCE_LOG.md`、`docs/tracking/status.json` 并过 `render_progress.py --check`。
- **止损规则**：同一信号调整 2 次仍 > 100 m 则如实保留 `partial` 证据并说明 GNSS-SDR 环路带宽限制。

---

### `M5-1` · Web 控制台多 SDR 能力边界联动与 `stream_storage` 状态展示（✅ 已完成）
- **落地状态**：✅ `web/src/lib/deviceCapabilities.ts` + `RfTunePanel.tsx` + `LaunchDock.tsx` + `Console.tsx` 已实现 `/api/v1/devices` 频段/采样率/增益/通道校验、`gainMin..gainMax`、单通道禁选 `CH1`、能力异常禁用 `Start` 按钮、及 `SHM tmpfs` / `disk` 告警；Vitest `11 passed`、`npm run build` OK。

---

### `M5-2` · C++ `SdrSink` 第二个非 UHD 驱动：`HackrfSink` 条件编译实现与单测（P2）
- **目标与当前状态**：✅ **完成（条件编译 + 纯函数单测）**：`HackrfSink` 仅在 `GNSS_TX_ENABLE_HACKRF=ON` 且找到 libhackrf 时编译；默认 UHD 构建与行为零回归；无 libhackrf 时 `--driver hackrf` 返回明确编译提示；后端保持 `status="planned"` 并在 notes 说明。
- **涉及文件 / 符号**：
  - 新增 `cpp/gnss-tx/src/hackrf_sink.hpp`、`cpp/gnss-tx/src/hackrf_sink.cpp`
  - `cpp/gnss-tx/src/sdr_sink.cpp`、`cpp/gnss-tx/src/options.cpp`、`cpp/gnss-tx/CMakeLists.txt`
  - `cpp/gnss-tx/tests/`（新增或扩展 CTest：`sc16 -> sc8` 饱和转换、增益夹紧、能力矩阵校验）
  - `backend/app/services/sdr.py`（仅当服务器实际编译且接入物理 HackRF 时才改 `status="active"`；无真硬件前保持 `planned` 并在 `notes` 说明已提供条件编译驱动）
- **分步实施清单**：
  1. 在 `hackrf_sink.hpp/.cpp` 抽取纯逻辑 `convert_sc16_to_sc8(const int16_t* src, int8_t* dst, size_t iq_pairs)`（右移 8 位并钳位 `[-128, 127]`），保证无需物理设备即可离线单测。
  2. 在 `CMakeLists.txt` 增加可选探测 `find_package` / `pkg_check_modules(LIBHACKRF libhackrf)` 与 `GNSS_TX_ENABLE_HACKRF` 编译开关：缺库时不破坏默认 UHD 编译；有库时启用完整 `hackrf_start_tx` 回调发送。
  3. 确保默认 `--driver uhd` 与原有 UHD 参数行为零回归。
- **验证命令与量化 PASS 门禁**：
  - 在服务器或本地 CMake 构建目录执行 CMake 配置 + 编译 + CTest 全绿；`./scripts/doctor.sh` 保持 OK；同步更新 `docs/handbook/SDR_ABSTRACTION.md`。
- **止损规则**：若修改导致现有 `uhd` 路径编译警告或行为变化，立即回滚该改动。

---

## Track B · 真机专项与非盲调根因诊断任务卡（需屏蔽箱 + 硬件就绪）

### `M2-3` · Mi 10 自动化冷启动 `TTFF / hAcc` 基准（先跑稳过 3 信号 `3×10`）（P1）
- **目标与当前状态**：✅ **完成 3×10 = 30 轮，29/30 = 96.7%**：BDS 10/10（P50 61.2 s / Max 75.0）、GAL 9/10（P50 89.6 s / Max 107.5，run1 两次 no_fix）、GLO 10/10（P50 58.8 s / Max 68.8）；所有 Fix 轮 <120 s，无连续 2 轮 >150 s 止损。
- **前置条件**：
  - 编排脚本开发与 mock 单测：**零硬件依赖，可立即先行完成**。
  - 真机批跑：人工确认屏蔽箱关闭、Mi 10 (`e03e3272`) ADB 在线、飞行模式 + 定位开启、`NO_TX` 且 `/dev/shm ≥ 12.5 GB`。
- **涉及文件 / 符号**：
  - `python/ttff_bench.py`（复用分析逻辑）
  - 新增 `python/ttff_runner.py` 与 `python/tests/test_ttff_runner.py`
- **分步实施清单**：
  1. 开发 `python/ttff_runner.py`：支持 `--signals bds_b1i,gal_e1,glo_g1 --runs 10 --stable-s 30 --max-wait-s 150 --out-dir out/ttff_bench/`，单轮严谨闭环：`adb reboot` → 等 `sys.boot_completed=1`（超时 90 s）→ 检查飞行模式/位置开关 → 清理或标记新 `tag` 拉起 GNSScope → 调用 `POST /api/v1/quick/start`（静态点、`loop=true`、`tx=true`）→ 以官方 UTC 为 `--start` 锚点等待 `first_fix + 35 s` → `try/finally` 必调 `POST /api/v1/quick/stop` → `adb pull` 当轮日志 → 全部结束后调用 `ttff_bench.py` 生成汇总 JSON/CSV 与中位/P90/Max 统计。
  2. 先写齐 `python/tests/test_ttff_runner.py`（覆盖 reboot 超时、HTTP 异常时 `finally` 必停发、锚点 UTC 传递、汇总 JSON 生成）。
  3. 硬件就绪后先运行 `BeiDou B1I`、`Galileo E1`、`GLONASS G1`（`3×10 = 30` 轮）；`GPS L1` 待 `M2-4` 明确根因后再决定是否补测 10 轮。
- **验证命令与量化 PASS 门禁**：
  - `python -m pytest python/tests -q` 全绿。
  - 真机 3 信号 × 10 次 = 30 轮成功率 **≥ 95%**（目标 100%），单轮 TTFF ≤ `120 s`，结束时服务器 `NO_TX`。结果写入 `EVIDENCE_LOG.md` 与 `status.json`。
- **止损规则**：同一信号连续 2 轮 TTFF > `150 s` 未 Fix 立即中止该信号批测、停止发射并保留 `adb logcat` 与原始 NDJSON 日志。

---

### `M2-4` · Mi 10 GPS L1 `eph=0/el=0` 纯诊断（禁长时发射与无证据盲改）（P1）
- **目标与当前状态**：⛔ **诊断完成，判定商业 HAL 限制**。150 s 短采：12 颗 GPS 全部 `eph=true/alm=true`、C/N0 49.7，但 `el=0`、`used=false`、无 Fix；logcat 无 `GnssHAL/Izat` 拒收记录。SF1–3 位级审计通过，**未改 LNAV**。
- **涉及文件 / 符号**：
  - 只读审计：`crates/gnss-core/src/lnav.rs`（Subframe 1–3 与 SF4/5 Page 18/25）、`crates/gnss-synth/src/gps.rs`
  - 诊断结果记录：`docs/testing/EVIDENCE_LOG.md`
- **分步实施清单**：
  1. **离线 IS-GPS-200 逐 bit 审计（必先做）**：
     - 核查 Subframe 1–3 的 10-bit `WN`（当前 week 2446 mod 1024）、`IODC` / `IODE`（SF2 与 SF3 是否一致）、`SV health`（必须为 `0`）、`URA index`、`fit_interval`、`HOW` 中的 `alert`/`anti_spoof` 位及 `TLM` 前导与奇偶校验（含前字末 2 bit `D29*/D30*` 极性翻转）。
     - 核查 Subframe 4 Page 18（UTC 参数与电离层 α/β）及 Page 25（32 星 health）。
     - 对比 2026-11-27 418 s 成功轮与 2026-11-28 失败轮的 `toe`/`toc` 与系统 UTC 差值。
  2. **1 次 ≤150 s 短采 + `logcat` 抓包**（仅当手机在线且人工确认时做一次，**禁止 >180 s 长跑**）：
     - 在 `adb logcat -c` 后发射 `150 s` GPS L1 C/A，抓 `LocSvc|IzatSvc|GnssLocationProvider|GnssHAL` 日志及 GNSScope 的 `GnssNavigationMessage` / `GnssStatus` 原始记录，确认是高通 HAL 拒绝特定电文字段、还是缓存旧历书拒绝更新。
- **验证命令与量化 PASS 门禁**：
  - 给出明确证据链（HAL 拒收原因或具体 ICD bit 差异）。**只有**在能用 `cargo test -p gnss-core` 写死明确 ICD 违规单测时，才允许修改 `lnav.rs` 并做 1 次复测验证。
- **止损规则**：若 150 s 抓包后仍无明确可用修复点，定性为高通商业基带/HAL 策略限制并保持 `M2` 基于 600 s 成功历史基线结项，不再耗费真机时间。

---

### `M3-5` · UB482 主→副频交接 & E1/QZSS 离线 ICD 审计 + `45 dB` 默认增益复核（P1/P2）
- **目标与当前状态**：
  - ✅ **Part A (`G1→G2`) 已成立**：`python/ub482_handover.py` 实测 `G1` 预热 75 s（4 历元）后 `13.659 s` 间隙切 `G2`，副频带起 **7 颗 G2 观测（16 历元，正常正 `psr`）**。`ub482_handover.py` 已补上 `require_primary=True` 熔断避免主频 0 观测空转副频。
  - ✅ **Part B（纯离线代码审计）已完成**：CBOC 分量符号、CS25 25 chips/100 ms、I/NAV 同步/奇偶页/SISA/DVS/HS、QZSS PRN 193–202 码与健康字均未发现比特级 ICD 违规（详见 `EVIDENCE_LOG.md` 0.12）；UB482 的 E1/QZSS `OBSVMA=0` 不能由这些字段解释，未改编码。
  - 🟡 **Part C（屏蔽箱短测，含 `45 dB` 增益链路复核）**：`17e8054` 已将全平台默认增益从 `85–89.75 dB` 下调至 **`45 dB`**，硬件测试前必先抽检实际 C/N0 是否足够锁定。
- **涉及文件 / 符号**：
  - `python/ub482_handover.py`、`python/tests/test_ub482_handover.py`
  - 只读审计：`crates/gnss-core/src/{galileo.rs,lnav.rs,ca.rs}`、`crates/gnss-synth/src/{galileo.rs,gps.rs}`
  - 链路抽检对比：`backend/app/services/defaults.py`
- **分步实施清单**：
  1. **Part B（纯离线 ICD 审计，不盲发）**：对照 Galileo OS SIS ICD v2.1 与 IS-QZSS-PNT 逐项核对 `galileo.rs`（E1B/E1C `CBOC(6,1,1/11)` 减法符号、导频二次码 `CS25` 极性/起始索引、I/NAV 奇偶页同步与 `SISA/DVS/HS` 健康状态）及 QZSS（`PRN 193–197` 健康字、`IS-QZSS` bit 差异），记录清晰证据链到 `EVIDENCE_LOG.md`；**有 Rust 单测证实明确 ICD 违规才允许改编码**。
  2. **Part C（屏蔽箱安全抽检）**：用户确认屏蔽箱关闭后，先用 `45 dB` 增益短采 `BDS B1I`（60 s）看 Mi 10 与 UB482 实测 C/N0（若远低于 40 dB-Hz 导致不锁定，说明该链路需要 65–85 dB 或写回配置提醒）；再在 UB482 静置 ≥90 s 确认主频 `OBSVMA≥4` 后，用 `ub482_handover.py` 补测 `b1i-b3i`、`b1i-b2i`、`l1-l2c`（**严禁 `CONFIG SIGNALGROUP`/`freset`/`saveconfig`**）。
- **验证命令与量化 PASS 门禁**：
  - `python -m pytest python/tests -q` 全绿。
  - 形成 E1/QZSS 离线 ICD 审计结论与 `45 dB` 链路实测记录写入 `EVIDENCE_LOG.md` 与 `HARDWARE_AND_SAFETY.md`。

---

### `M4-2` · B210 TX→RX 全频段传导回环校准（P2 · 物理安全强前置）
- **物理前置（未确认严禁运行）**：**必须由用户亲手确认 B210 `TX0` 经 ≥30–40 dB 固定衰减器接入 `RX0`（严禁无衰减直连，否则烧毁 AD9361 LNA！）**。
- **涉及文件 / 符号**：新增 `python/loopback_cal.py`、`python/tests/test_loopback_cal.py`、输出 `cal/b210_2548123.json`（不入库）。
- **分步实施清单**：可先离线编写脚本与 mock 单测；待用户物理确认回环线连接后，逐频点实测 `1176.45 / 1207.14 / 1227.60 / 1246.0 / 1268.52 / 1561.098 / 1575.42 / 1602.0 MHz` 的相对增益平坦度与 TCXO ppm 频偏，确认 `1176.45 MHz` 射频链路正常。

---

## M6 · 硬件扩展与未解信号独立验收（P4 · 长期规划）

- **`M6-1` · 新接收链接入（PocketSDR / UM980 / UM982）**：对 `GPS L1C`、`BeiDou B1C`、`BeiDou B2a`、`BeiDou B2b`、`QZSS L1 C/A`、`Galileo E1/E5b` 完成独立软件/商用接收机端到端 PVT 验收与对比（尤其用于交叉裁决 UB482 E1/QZSS 问题）。
- **`M6-2` · 双独立 LO 真正双频同发（第二台 B210 共 10 MHz/PPS 或 USRP X310）**：实现 `GPS L1 + L5`、`Galileo E1 + E5a`、`BeiDou B1I + B2a`、`GPS L1 + L2C`、`BeiDou B1I + B2I`、`GLONASS G1 + G2` 真双频同步发射，彻底解决 Mi 10 1176.45 MHz 副频与 UB482 副频伴随问题。
