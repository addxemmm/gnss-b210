# 可执行开发与验证任务卡 (`BACKLOG.md`)

> **双轨执行总顺序**：
> - **Track A（零射频/纯离线与工程高价值，当前立即可执行）**：**`M4-1`（GNSS-SDR 其余 10 信号动态补测 → `11/11` 全动态 PASS） → `M5-1`（Web 控制台 `/api/v1/devices` 多 SDR 能力联动与 `stream_storage` 告警） → `M5-2`（第二个非 UHD 驱动 `HackrfSink` 条件编译与单测）**。
> - **Track B（真机专项与非盲调根因诊断，需屏蔽箱 + USB/COM5 就绪）**：**`M2-3`（自动化冷启动 `ttff_runner.py` + BDS/GAL/GLO `3×10` 批测） → `M2-4`（Mi 10 GPS L1 `eph=0/el=0` 纯诊断，禁长时发射与盲改） → `M3-5`（UB482 主→副频短间隙交接工具 + E1/QZSS 离线 ICD 核查） → `M4-2`（物理确认后 B210 TX→RX 全频段回环校准） → `M6`（硬件扩展）**。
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

> **当前基线（2026-11-29 · `e30951c`+）**：Rust `269` / Backend `247` / Python `46` / Web `8` tests 全绿 · 代码 & 自研自检 **16/16** · GNSS-SDR **11/16** 静态（动态 `1/11`，仅 GAL E1 已动态 PASS）· Mi 10 **4/4** 600 s 静/动 PASS（`M2-1` 900 s **3/4** BDS/GAL/GLO PASS、GPS 止损；`M2-2` 走停转弯 **3/4** GAL/BDS/GLO PASS、GPS 止损；`M2-3` 日志回放 BDS `33 s` / GAL `82 s` / GLO `59–61 s`）· UB482 **3/16**（GPS L1 `5.2 m`、BDS B1I `4.2 m`、**GLO G1 预热 55 s 后 8/8 `3.54 m` PASS**；`CONFIG SIGNALGROUP` 已证伪并永久禁用；E1/QZSS/B3I 止损）。

1. **`[M4-1 · P0 · 零射频立即可做]`** 在服务器纯离线批跑 GNSS-SDR 其余 **10 个静态 PASS 信号** 的动态轨迹（`GPS L1CA/L2C/L5`、`GAL E5a/E5b`、`BDS B1I/B2I(基带)/B3I`、`GLO G1/G2`），刷齐 `11/11` 静+动全 PASS 并写入 `EVIDENCE_LOG.md` 与 `status.json`。
2. **`[M5-1 · P1 · 纯代码立即可做]`** Web 控制台接入 `GET /api/v1/devices` 多 SDR 能力边界（频段、采样率、增益、共享 TX LO 与未实现驱动禁用提示），并在 `LaunchDock` 展示 `stream_storage`（`shm` / `disk` 回落告警）。
3. **`[M2-3 · P1 · 编排脚本 + 屏蔽箱批测]`** 新增 `python/ttff_runner.py` 自动化冷启动编排器（可先离线完成与 mock 单测）；待 Mi 10 USB (`e03e3272`) 就绪后，在屏蔽箱先跑 **BDS B1I / GAL E1 / GLO G1 各 10 次冷启动**（`3×10 = 30` 次），写入 `EVIDENCE_LOG.md`。
4. **`[M2-4 · P1 · 纯诊断]`** Mi 10 GPS L1 `eph=0/el=0` 根因排查：先离线对照 IS-GPS-200 逐 bit 审计 `crates/gnss-core/src/lnav.rs`（Subframe 1–3 与 Page 18/25），再仅做 **1 次 ≤150 s** 短采 + `adb logcat`（`LocSvc|IzatSvc|Gnss`）抓包；**严禁长时发射与无单测证据改编码**。
5. **`[M3-5 · P2 · 工具 + 交接/离线审计]`** 实现 `python/ub482_handover.py`（主频预热至 `OBSVMA≥4` 后零间隙切副频测 `B1I→B3I` / `B1I→B2I` / `G1→G2` / `L1→L2C`，**严禁 `CONFIG SIGNALGROUP` / `freset` / `saveconfig`**），并离线审计 GAL E1 CBOC/CS25 与 QZSS LNAV 标牌。
6. **`[M5-2 · P2 · C++ 驱动扩展]`** 按 `docs/handbook/SDR_ABSTRACTION.md` 实现第二个非 UHD `SdrSink` 驱动：`HackrfSink` 条件编译骨架与 `sc16→sc8` 单测。

---

## ✅ 已完成 / 已收口基线（Archive Summary，勿重复返工）

| 阶段 / 卡片 | 状态 | 核心交付与实测结果（详情见 `EVIDENCE_LOG.md`） |
|---|---|---|
| **`M1`** · 工程重构与 SSOT | ✅ PASS | `GNSS/` 4 目录精简、`presets/{gnss-sdr,scenes}` 分离、`status.json -> render_progress.py -> PROGRESS_TABLE.{html,md}`、`docs/AGENT_GUIDE.md` |
| **`P0-0` / `P0-0b`** · 控制面流式真值 | ✅ PASS | 多 chunk `truth.csv` 连续拼接（边界 UTC 去重 + 换行修复）、路线 0.1 s 对齐 + `extend_hold`、`stream_storage=shm|disk` 暴露、同秒运行目录隔离、`LIVE_TX_CAP_S=1800 s`（30 min 防遗留安全上限）；后端服务器 `247 passed` / `doctor` OK |
| **`P0-1`** · GPS LNAV 历书 `δi` | ✅ 编码已修 | `crates/gnss-core/src/lnav.rs` 修复 16-bit `δi = i0 - 0.30`；Rust `269 passed`。但 950 s 复测手机仍不用广播历书，长时发射已止损，转入 `M2-4` |
| **`M2-1`** · 900 s 跨分块持续流 | 🟡 **3/4 收口** | ✅ **GAL E1**（811 历元 / h `2.2 m` / `0 uf`）、✅ **GLO G1**（849 / h `7.2 m` / `0 uf`）、✅ **BDS B1I**（803 / h `4.8 m` / `1 uf`）；⛔ GPS 950 s `eph=0/el=0` 已按 2 次止损收口（不再长时复测） |
| **`M2-2`** · 城市走停 + 90° 转弯 | 🟡 **3/4 收口** | ✅ **GAL E1**（`3.8 m` / 58 历元）、✅ **BDS B1I**（`11.5 m` / 227 历元）、✅ **GLO G1**（`2.5 m` / 361 历元 / `0 uf`）；⛔ GPS L1 待 `M2-4` 明确根因 |
| **`M3-1 ~ M3-3`** · UB482 串口与主频 | ✅ PASS | `receiver_probe.py ub482`（COM5 + `1.3 s` 星历窗 + 回显过滤 + QZSS 归类）；✅ **GPS L1 `5.2 m`**（8/8）、✅ **BDS B1I `4.2 m`**（6/6） |
| **`M3-4` (`GLO G1`)** · 预热后 3D Fix | ✅ **GLO PASS** | 2026-11-29 证实 **预热 55 s** 后 `SOL_COMPUTED/SINGLE 8/8`、`GST RMS 3.54 m`；此前 `INSUFFICIENT_OBS`/负伪距为锁定前瞬态。E1 / QZSS / B3I 多次预热仍 0 观测已止损，**`CONFIG SIGNALGROUP` 永久禁用** |

---

## Track A · 零射频 / 纯离线与平台工程任务卡（立即可执行）

### `M4-1` · 补齐其余 10 个 GNSS-SDR 静态 PASS 信号的动态轨迹验收（P0 · 首项任务）
- **目标与当前状态**：🟡 **7/11 PASS**：GPS L1/L2C、GLO G1/G2、BDS B2I、GAL E1/E5B 动态通过；BDS B1I（256 m/1137 m）、GPS L5（末点离群）、GAL E5A（末点离群，尾10% 70 m）、BDS B3I（北向滞后 688.8 m）保留 partial。脚本已修复 here-string 被 stdin 消耗与 `--beidou-b3i` 缺 `--beidou` 两处问题。
- **前置条件**：确认服务器 `gnss-sim` 为最新构建、`/tmp` 有 ≥15 GB 临时空间（单个 20.46 Msps 300 s 文件约 24.5 GB！**必须跑完一个删一个 IQ 文件**，严禁 10 个并存占满 `/tmp`）。
- **涉及文件 / 符号**：
  - `scripts/validate_iq.sh`（支持 `--truth` 与末次/最晚 TOW 3D 误差检查）
  - 新增 `scripts/validate_dynamic_batch.sh`（批跑脚本，逐信号生成 `/tmp/val_dyn/<sig>/` → 运行 `validate_iq.sh` → 解析末首 PVT 位移与 `truth.csv` 校验 → 保存轻量化日志/JSON 到 `out/gnss_sdr_dyn/` → 删除 `rf.iq` 释放空间）
  - `presets/gnss-sdr/*.conf`（若特定信号动态下需确认 PLL/DLL 带宽参数）
  - 可选：`python/tests/` 新增辅助校验单测（若抽离 JSON 汇总/位移核验 Python helper）
- **分步实施清单**：
  1. 先查 `ssh gnss-b210 "df -h /tmp /dev/shm"`，优先将瞬时大 IQ 放在磁盘空间充足的临时目录（注意 20.46 Msps × 300 s × 4 B ≈ **24.5 GB**；若 `/dev/shm` 空闲只有 16 GB，20.46 Msps 不可放 `/dev/shm`，放磁盘目录跑完即 `rm -f rf.iq`）。
  2. 为静态先收敛、动态不失锁设计标准验证轨迹文件（可用 `gnss-sim` 内置运动或生成 10 Hz 轨迹 JSON）：
     - 前 `120 s` 静止冷启（确保历书/星历与首 Fix 收敛）；
     - 后 `120 s`（慢电文 `GPS_L2C` / `GPS_L5` / `GAL_E5A` / `GAL_E5B` / `BDS_B3I` 建议 `180 s`，总长 `300 s`）匀速 15 m/s 直线加速并转弯，累计位移 ≥ **1,800 m**。
  3. 逐个验证以下 10 信号（跑完一个立即清理其 `rf.iq`）：
     1. `GPS_L1CA`（2.5 Msps / Nairobi / 240 s）
     2. `BDS_B1I`（4.092 Msps / Beijing / 240 s）
     3. `GLONASS_L1`（10.0 Msps / Moscow / 240 s）
     4. `GLONASS_G2`（10.0 Msps / Moscow / 240 s）
     5. `BDS_B2I`（4.092 Msps / Beijing / 240 s，基带等效链）
     6. `GPS_L2C`（2.046 Msps / Nairobi / 300 s）
     7. `GPS_L5`（20.46 Msps / Nairobi / 300 s）
     8. `GAL_E5A`（20.46 Msps / Nairobi / 300 s）
     9. `GAL_E5B`（20.46 Msps / Nairobi / 300 s）
     10. `BDS_B3I`（20.46 Msps / Beijing / 300 s）
  4. **防假阳性位移核验**：除 `validate_iq.sh` 输出 `RESULT: PASS`（3D 误差 ≤ 100 m）外，还需确认最早 PVT 到最晚 PVT 的实际位移 ≥ **1,000 m** 且与 `truth.csv` 末点一致（证明接收机确实在跟踪动态轨迹而非停在初始静态解）。
- **验证命令与量化 PASS 门禁**：
  - `scripts/validate_dynamic_batch.sh` 可无报错跑完，11/11 静态 PASS 信号全部在 `truth` 末点 3D 误差 ≤ `100 m` 且有效轨迹跟踪位移 ≥ `1,000 m`。
  - 汇总结果写入 `docs/testing/EVIDENCE_LOG.md`，更新 `docs/tracking/status.json` 中 10 个信号的 `gnss_sdr.dynamic="pass"`，通过 `python python/render_progress.py --check`。
- **止损规则**：若某一信号在标准 15 m/s 动态轨迹下调参 2 次仍失锁或 3D 误差 > 100 m，保留其原始摘要日志，客观标记为 `partial/fail` 并继续跑完其余信号，禁止静默放宽 100 m 门禁或删除位移校验。

---

### `M5-1` · Web 控制台多 SDR 能力边界联动与 `stream_storage` 状态展示（P1）
- **目标与当前状态**：✅ **完成（核心）**：`getDevices()` + `deviceCapabilities.ts` 校验频段/采样率/增益/TX 通道，越界在 `RfTunePanel` 告警并阻止启动；面板显示当前/规划驱动；`LaunchDock` 对 `stream_storage=disk` 显示 underflow 告警；`npm test` 11 passed、`npm run build` 通过。驱动“选择器”仍为只读展示（只有 B210 实际实现）。
- **涉及文件 / 符号**：
  - `backend/app/services/sdr.py` & `backend/app/api/gnss.py`（核对 `GET /api/v1/devices` 返回结构）
  - `web/src/lib/api.ts`（新增 `SdrDriverSpec`、`DevicesResponse`、`getDevices()`，以及 `QuickSession` 补全 `stream_storage?: 'shm' | 'disk'`）
  - `web/src/pages/Console.tsx`、`web/src/components/console/RfTunePanel.tsx`、`web/src/components/console/LaunchDock.tsx`
  - 新增测试：`web/src/lib/__tests__/sdrCapabilities.test.ts`（或并入 `web/src/lib/format.test.ts` 同级 Vitest 测试）
- **分步实施清单**：
  1. 确认 `GET /api/v1/devices` 字段（`active_driver`, `drivers[]` 内含 `id`, `name`, `cli_driver`, `status`, `freq_min_hz`, `freq_max_hz`, `max_bw_hz`, `sample_rate_min_hz`, `sample_rate_max_hz`, `tx_channels`, `shared_tx_lo`, `gain_min_db`, `gain_max_db`, `notes`）。
  2. 在 `web/src/lib/api.ts` 补齐强类型定义与 `getDevices()`，抽离纯函数工具 `validateProfileAgainstDriver(profile, driver)`：校验信号中心频点是否在 `[freq_min_hz, freq_max_hz]`、请求采样率是否超出 `sample_rate_max_hz`、选定驱动 `status !== 'active'` 时阻断发射。
  3. 在 `RfTunePanel.tsx` 显示当前激活 SDR（`Ettus USRP B210`）能力摘要与驱动选择器（规划驱动显示 `Planned / 未实现` 徽标），将增益控件范围与步进绑定 `gain_min_db..gain_max_db`，超出能力范围时给出明确告警并禁用启动。
  4. 在 `LaunchDock.tsx` 读取 `status.stream_storage`：`shm` 显示绿色 `SHM tmpfs` 标签，`disk` 显示黄色 `磁盘回落 tmp/（高采样率易 underflow）` 警告。
  5. 为 `validateProfileAgainstDriver()` 补充完整的 Vitest 单元测试。
- **验证命令与量化 PASS 门禁**：
  - `cd web && npm test && npm run build` 零报错全绿（覆盖新增能力校验单测）。
  - 同步更新 `docs/handbook/ARCHITECTURE.md`（Web 模块）与 `docs/handbook/SDR_ABSTRACTION.md`（前端联动说明），刷新 `status.json` 中 `test_counts.web` 并过 `render_progress.py --check`。
- **止损规则**：若后端 `/api/v1/devices` 某字段与前端需求冲突超过 2 处，优先按现有后端契约兼容适配，勿擅自破坏已有 REST API 向后兼容性。

---

### `M5-2` · C++ `SdrSink` 第二个非 UHD 驱动：`HackrfSink` 条件编译实现与单测（P2）
- **目标与当前状态**：🟡 待开发。目前 `cpp/gnss-tx/src/sdr_sink.cpp` 中仅 `uhd` 可用，其余 5 款规划驱动均返回未实现异常；先落地最简洁的 `HackrfSink` 验证多驱动架构可插拔闭环。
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

### `M3-5` · UB482 主→副频短间隙交接工具 + E1/QZSS 离线 ICD 核查（P2）
- **目标与当前状态**：🟡 **Part A 硬件已跑**：G1→G2 在 **13.7 s** gap 下副频出现 **7 颗 G2 观测（16 历元）**；B1I→B3I（60/90 s）与 L1→L2C 主频未起，为无效轮。Part B 离线 ICD 核查待做。GLO G1 预热 55 s 已 PASS（**3/16**）；`CONFIG SIGNALGROUP` 永久禁用。
- **涉及文件 / 符号**：
  - 新增 `python/ub482_handover.py` 与 `python/tests/test_ub482_handover.py`
  - 离线审计：`crates/gnss-core/src/{galileo.rs,lnav.rs,ca.rs}`、`crates/gnss-synth/src/{galileo.rs,gps.rs}`
- **分步实施清单**：
  1. **Part A（交接工具与零配置实验）**：开发 `python/ub482_handover.py`——先发射主频（如 `BDS B1I` / `GLO G1` / `GPS L1`）65 s 直到 `COM5` 确认 `OBSVMA >= 4`；**不发送 `reset`、严禁 `CONFIG SIGNALGROUP`/`freset`/`saveconfig`**；调用 `stop → start` 以最短切换间隙连续发射副频（`B3I`、`B2I`、`G2`、`L2C`）60 s，全程记录切换前后 `GSV` 与 `OBSVMA` 是否从主频接力出观测。先写完整 mock 单测。
  2. **Part B（离线协议核查，不盲发）**：对照 Galileo OS SIS ICD 与 IS-QZSS-PNT 离线核对：
     - Galileo E1B/E1C 的 `CBOC(6,1,1/11)` 分量符号（`E1B` `+` vs `E1C` `-`）、导频二次码 `CS25` 起始相位/极性、I/NAV 奇偶页同步字与 `SISA/DVS/HS` 健康标志；
     - QZSS PRN 193–197 的健康位、LNAV `alert`/`anti_spoof` 及多普勒/PRN 映射差异；尝试用公开实采静态基带片段与自研波形对比（**仅做纯离线分析，不盲目调参发射**）。
- **验证命令与量化 PASS 门禁**：
  - `python -m pytest python/tests -q` 全绿。
  - 若交接实验证明 UB482 必须主频伴随才能出副频观测，写入 `HARDWARE_AND_SAFETY.md` 边界档案（并明确需 `M6-2` 双 LO 验证）；若离线查出 E1/QZSS 明确 ICD 差异并有 Rust 单测证实，方可触发一次复测。

---

### `M4-2` · B210 TX→RX 全频段传导回环校准（P2 · 物理安全强前置）
- **物理前置（未确认严禁运行）**：**必须由用户亲手确认 B210 `TX0` 经 ≥30–40 dB 固定衰减器接入 `RX0`（严禁无衰减直连，否则烧毁 AD9361 LNA！）**。
- **涉及文件 / 符号**：新增 `python/loopback_cal.py`、`python/tests/test_loopback_cal.py`、输出 `cal/b210_2548123.json`（不入库）。
- **分步实施清单**：可先离线编写脚本与 mock 单测；待用户物理确认回环线连接后，逐频点实测 `1176.45 / 1207.14 / 1227.60 / 1246.0 / 1268.52 / 1561.098 / 1575.42 / 1602.0 MHz` 的相对增益平坦度与 TCXO ppm 频偏，确认 `1176.45 MHz` 射频链路正常。

---

## M6 · 硬件扩展与未解信号独立验收（P4 · 长期规划）

- **`M6-1` · 新接收链接入（PocketSDR / UM980 / UM982）**：对 `GPS L1C`、`BeiDou B1C`、`BeiDou B2a`、`BeiDou B2b`、`QZSS L1 C/A`、`Galileo E1/E5b` 完成独立软件/商用接收机端到端 PVT 验收与对比（尤其用于交叉裁决 UB482 E1/QZSS 问题）。
- **`M6-2` · 双独立 LO 真正双频同发（第二台 B210 共 10 MHz/PPS 或 USRP X310）**：实现 `GPS L1 + L5`、`Galileo E1 + E5a`、`BeiDou B1I + B2a`、`GPS L1 + L2C`、`BeiDou B1I + B2I`、`GLONASS G1 + G2` 真双频同步发射，彻底解决 Mi 10 1176.45 MHz 副频与 UB482 副频伴随问题。
