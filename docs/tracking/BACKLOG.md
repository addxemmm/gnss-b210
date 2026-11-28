# 可执行开发与验证任务卡 (`BACKLOG.md`)

> **执行顺序铁律**：按里程碑 **M2（Mi 10 优先）→ M3（UB482 串口修复与验收）→ M4 → M5 → M6** 推进。
>
> ### 🔁 任意 Agent 收尾强制同步协议（Done-Means-Synced）
> **不论使用 Antigravity / OpenCode / DeepSeek / Claude Code / Codex，每完成一项功能开发、Bug 修复或真机实测，收尾前必须同步完成以下 5 步，否则不算完成**：
> 1. 确认硬件安全：调用 `POST /api/v1/quick/stop`，确认服务器 `pgrep -a gnss-tx` 为空（`NO_TX`）。
> 2. 写入实测证据：将真实数据、采样率、误差、underflows 与根因记入 [`../testing/EVIDENCE_LOG.md`](../testing/EVIDENCE_LOG.md)。
> 3. 更新进度数据源：更新 [`status.json`](status.json)（信号状态/备注、里程碑状态、`changelog`、**`next_up` 下一步清单**、`git_baseline`），随后执行 `python python/render_progress.py` 与 `python python/render_progress.py --check` 自动刷新 [`PROGRESS_TABLE.html`](PROGRESS_TABLE.html) 与 [`PROGRESS_TABLE.md`](PROGRESS_TABLE.md)。
> 4. 更新计划任务书：在本文件 [`BACKLOG.md`](BACKLOG.md) 勾选已完成任务卡、写入最新实测数值，并刷新下方 **「🎯 当前状态与立即可执行的下一步（Next Up）」**（若本地存在未入库的 `AGENTS.md`，一并更新其当前基线指针）。
> 5. 校验与双端推送：跑通相关单测后，按 Conventional Commits 提交至 `main` 并推送 `origin main`（GitHub）与 `deploy main`（Linux 服务器）。
>
> **严禁在未确认物理衰减连接（≥40 dB 传导/屏蔽）和 FPGA MD5 时开启真实发射（`--tx` / `tx=true`）。**

---

## 🎯 当前状态与立即可执行的下一步（Next Up）

> **当前基线**：`e874f1b`（2026-11-28 Wave 2）· 代码实现 **16/16** · 自研自检 **16/16** · GNSS-SDR **11/16** · Mi 10 静/动 **4/4**（`M2-2` 走停转弯已完成 GAL E1 `3.8 m` & BDS B1I `11.5 m`）· UB482 **2/16**（GPS L1 `5.2 m` + BDS B1I `4.2 m`；`/dev/shm` 已释放至 `16G` 可用；`M3-6` 4/5 副频边界已界定）。

1. **`[M2-2 · P0]` 补全 Mi 10 城市走停转弯剩余 2 信号（GPS L1 C/A & GLONASS G1）**：排查/修复流式多段 `truth.csv` 拼接（当前 `loop=true` 会覆盖旧段 `truth.csv`），改用 `/dev/shm` 零 underflow 或提高增益补通 2 项。
2. **`[M2-1 · P0]` Mi 10 跨分块 900 s 持续流（300 s × 3, `underflows=0`）× 4 信号**：基于 `presets/scenes/highway_cruise_900s.json` 验证跨分块边界不掉锁不中断。
3. **`[M3-6 / M3-4 / M3-5 · P1]` UB482 `BeiDou B3I` 双参切换 & G1/E1 无 `OBSVMA` 排查**：查明 `CONFIG SIGNALGROUP <g1> <g2>` 双参数格式复测 B3I；定位 G1/E1 已解新星历却无 `OBSVMA` 的门限/状态原因。
4. **`[M4-1 · P2]` GNSS-SDR 动态批量补测（其余 10 个静态 PASS 信号）**：纯离线批处理，不占手机与 UB482，把 `gnss_sdr.dynamic` 全线推至 11/16 PASS。

---

## M1 · 工程目录重构、参考清理与进度/文档 SSOT 化（已完成 ✅）

- **状态**：✅ 完成（2026-11-28）
- **产物**：清理 5 个旧参考仓库并提取 PDF 至 `GNSS/reference-icds/`；拆分 `presets/{gnss-sdr,scenes}` 并更新 `scripts/validate_iq.sh`；建立 `status.json -> python/render_progress.py -> PROGRESS_TABLE.{html,md}`；合并手册至 `docs/{handbook,testing,tracking,archive}` 并精简 `AGENTS.md`。

---

## M2 · Mi 10 优先：小米 10 支持协议全场景验收（P0）

> 小米 10（`e03e3272`, Android 13, GNSScope 1.2.0）单系统独立支持 **4 个信号**：`GPS L1 C/A`、`Galileo E1`、`BeiDou B1I`、`GLONASS G1`。静态与 600 s 单文件路线均已 PASS。本阶段完成所有小米 10 可支撑的剩余场景，无需等待 UB482。
>
> **跨星座铁律**：切换信号前**必须执行 `adb -s e03e3272 reboot`** 并等待重启完成 + 开启飞行模式 + 清 aiding，否则旧星座状态会导致假 `eph=0`。

### `M2-1` · 跨分块持续流 900 s（300 s chunk × 3）× 4 信号
- **优先级**：P0
- **前置**：确认 B210 → ≥40 dB 衰减器 → 屏蔽箱/传导至 Mi 10；服务器 `./scripts/doctor.sh` 全绿。
- **涉及文件**：`presets/scenes/highway_cruise_900s.json`、`python/phone_validate.py`、`python/receiver_probe.py`、`backend/app/services/quick.py`
- **执行步骤**：
  1. 依次对 `GPS L1 C/A`（2.5 Msps / MCR 40 / gain 85）、`Galileo E1`（2.5 Msps / MCR 40 / gain 85）、`BeiDou B1I`（4.092 Msps / MCR 40.92 / gain 89.75 / C/N0 50）、`GLONASS G1`（10 Msps / MCR 40 / gain 85 / C/N0 50）通过 `/api/v1/quick/start` 启动 `loop=true`、`mode=route` 持续流（参考 `presets/scenes/highway_cruise_900s.json`，`route_hold_s=120`，GPS/GAL 300 s 分块，B1I 180 s 分块）。
  2. 持续运行 ≥ 900 s（覆盖至少 3 个分块边界，B1I 覆盖 ≥ 5 个 180 s 边界），同步在本地执行 `python python/phone_validate.py --serial e03e3272 --seconds 920 --screen-off --tag m2_1_<sig> --truth <truth.csv> --truth-tolerance-m 50 --truth-speed-tolerance-mps 2 --json-out logs/m2_1_<sig>.json`。
  3. 会话结束后立即 `POST /api/v1/quick/stop`，检查服务器 `tx.log` 的 `underflows` 与每个 chunk 切换时的连续性。
- **验收标准**：
  - 4 个信号全部 `underflows = 0`；
  - 跨过 chunk 边界前后 ≥ 10 s 内手机 `fix_count` 连续不掉线；
  - `phone_validate.py` 输出 `RESULT: PASS`，终点水平误差 ≤ 20 m，速度误差 ≤ 1.5 m/s。

### `M2-2` · 高动态 / 走走停停 / 90° 转弯 / 静↔动切换 × 4 信号（🟡 2/4 已通过）
- **优先级**：P0
- **前置**：`M2-1` 或同等基线正常。
- **涉及文件**：`presets/scenes/urban_stop_and_go.json`、`backend/app/services/motion.py`、`python/phone_validate.py`
- **2026-11-28 Wave 2 实测进度**：
  - ✅ **Galileo E1 (`5.0 Msps`)**：`5/5` used，`58` 历元对齐，末次水平 **3.8 m**（最大 12.1 m），速度误差 **−0.00 m/s**。
  - ✅ **BeiDou B1I (`4.092 Msps`)**：`7/10` used，`227` 历元对齐，末次水平 **11.5 m**（最大 27.2 m），速度误差 **+0.00 m/s**（`duration_s=400` 避开 `365.096` vs `365.1` 轨迹边界报错）。
  - 🟡 **GPS L1 C/A (`2.5 Msps`)** / **GLONASS G1 (`10.0 Msps`)**：首轮 `loop=false` 仅见星与部分星历未出 Fix，待切用 `/dev/shm` 流或提高增益后补全。
- **执行步骤**：
  1. 读取 `presets/scenes/urban_stop_and_go.json` 的三段几何与分阶段参数（120 s 原地冷启动 → 10 m/s 东向 + 20 s 停车 → 90° 左转 6 m/s 北向 + 15 s 停车 → 12 m/s 再加速到终点停 30 s），针对 `GPS L1 C/A`、`Galileo E1`、`BeiDou B1I`、`GLONASS G1` 分别下发（换系统前 `adb reboot`）。
  2. 用 `phone_validate.py --truth ...` 拉取 GNSScope 日志与 10 Hz `truth.csv` 对齐。
- **验收标准**：
  - 4 个信号在静止→起步、90° 急转弯、停车 15–20 s、再加速各阶段均不失锁（`used >= 4`）；
  - 停车段实测速度 < 0.5 m/s，巡航段速度误差 ≤ 1.5 m/s，终点误差 ≤ 25 m。

### `M2-3` · 冷启动 TTFF & hAcc 统计基准（4 信号各 ≥10 次）
- **优先级**：P1
- **前置**：`M2-1`、`M2-2` 完成。
- **涉及文件**：新增统计脚本或扩展 `python/phone_validate.py`（建议 `python/ttff_bench.py` + `python/tests/test_ttff_bench.py`）
- **执行步骤**：
  1. 编写可复用的 `python/ttff_bench.py`（纯 Python，单测覆盖 TTFF 解析与分位数统计 P50/P90/Max），每轮通过 `adb` 清除 GNSS aiding（或切换/重启）后记录从发射开始到首条 `fix=3D` 的秒数（TTFF）与稳定 30 s `hAcc` 中位数。
  2. 对 `GPS L1 C/A`、`Galileo E1`、`BeiDou B1I`、`GLONASS G1` 各跑 10 次冷启动，保存 JSON/CSV 结果到非 Git 产物区，并在 `docs/testing/EVIDENCE_LOG.md` 写入汇总表。
- **验收标准**：
  - 4 × 10 = 40 次冷启动全部出 3D Fix（成功率 100%，单次 TTFF ≤ 120 s）；
  - `pytest python/tests -q` 通过新增单测。

---

## M3 · UB482 串口诊断修复与多系统射频验收（P1）

> **2026-11-28 `COM5` 实测关键发现**（彻底推翻早期关于 `MASK` 的误判）：
> - `MASK` 实测为 `-0.000000`（未屏蔽任何星座或频点）；
> - `#VERSIONA` 授权 `B123G12R12E15bS1Z12`（支持 BDS B1/B2/B3、GPS L1/L2、GLO G1/G2、GAL E1/E5b、QZSS L1/L2）；
> - `#GPSEPHEMA` 在无信号时仍缓存 **17 条旧 GPS 星历（Week 2446）**，而 `#BDSEPHEMA`/`#GALEPHEMA`/`#GLOEPHEMA` 为空；
> - `#ANTENNAA` 返回 `OFF,OFF,OFF,0`；板卡默认 `mode rover, HEADINGMODE FIXLENGTH`，因此射频线必须接在**主天线口 `ANT1`**。

### `M3-1` · 扩展 `receiver_probe.py ub482` 支持本地串口 (`COM5`) 与原始日志解析（已完成 ✅）
- **优先级**：P1（✅ 2026-11-28 已完成并验证）
- **产物**：`python/receiver_probe.py` 新增 `--serial` / `--baud` / `--cold-reset` / `--json-out`、`parse_unicore_diagnostics()`（`#ANTENNAA`/`#BESTPOSA`/`#OBSVMA`/`#*EPHEMA`）及多星座 NMEA 峰值合并，`python/tests/test_receiver_probe.py` 增补 3 项单测通过（19 passed）。

### `M3-2` · UB482 物理通路确认与 GPS L1 C/A 串口基线（已完成 ✅）
- **优先级**：P1（✅ 2026-11-28 屏蔽箱实测 PASS：`SOL_COMPUTED` 8/8 星，3D 误差 5.2 m，`GST RMS 1.67 m`）

### `M3-3` · 定位并解决 BeiDou B1I `INSUFFICIENT_OBS` 问题（已完成 ✅）
- **优先级**：P1（✅ 2026-11-28 屏蔽箱实测直接 PASS：用当前最新 `main` 配合 `reset` 清缓存，UB482 解出 6 颗 BDS 星历、`6/6 used`、3D Fix 误差 **4.2 m**，`GST RMS 3.96 m`；确认 `bdt_week` 与 `toc/toe` 修复已解决该问题，暂无需改动 `T_GD1`）

### `M3-4` · 解决 Galileo E1 在 UB482 0 星问题（🟡 部分进展：已解出 2 星历）
- **优先级**：P1
- **最新实测（2026-11-28）**：`5.0 Msps` 下 UB482 已解出 `#GALEPHEMA` PRN 26/33（`toe=534300`，`INAV=TRUE`，`FINE` 时标），但 `OBSVMA=0`（当轮 `runs/` 磁盘播放有 6 次 underflow）。
- **下一步**：改用 `/dev/shm` 零 underflow 播放 `fs = 5.0 Msps` 或 `20.46 Msps`（完整 CBOC，MCR 40.92 MHz）复测 240 s，并确认 `LOGLIST` 中 `GALGSV` / 观测锁定门槛。

### `M3-5` · UB482 首次实测 GLONASS G1 与 QZSS L1 C/A（🟡 已见星解算 / 持续优化）
- **优先级**：P1
- **最新实测（2026-11-28）**：
  1. **GLONASS G1**：首次跟踪 **6/6 颗**（`HDOP=1.4`，C/N0 48.0，`#GLOEPHEMA=2`），`#BESTPOSA` 解出 `55.75575, 37.61720, 118.9 m`（平面误差 ~8 m），因 `loop=false` 磁盘直读 10 Msps 触发 `489` 次 underflow 导致协方差标为 `VARIANCE`（GGA 屏蔽未出 Fix）。下一步：**将 IQ 放入 `/dev/shm`（或用 `loop=true`）消除 underflow 后重测即可冲刺 `SOL_COMPUTED`**。
  2. **QZSS L1 C/A**：东京坐标下 UB482 在 `#GPSEPHEMA` 中成功解码 **PRN 34/35**（即 QZSS 194/195，`a=4.22e7 m`, `toe=535136`），但无 `OBSVMA/PVT`。下一步：配合 `--qzss --with-gps` 或先 `/dev/shm` 零 underflow + 240 s 观测确认 UB482 对纯 QZSS 最小星数与跟踪门限。

### `M3-6` · UB482 副频与 SignalGroup 边界实测（B2I / G2 / E5b / L2C / B3I）（🟡 4/5 已界定，余 B3I 双参切换）
- **优先级**：P2
- **前置**：`M3-2`–`M3-5` 完成（确保主频工作模式明确）。
- **2026-11-28 Wave 2 实测结论**：
  1. **BeiDou B2I** (`4.092 Msps`, `0 uf`)、**GLONASS G2** (`10.0 Msps`, `0 uf`)、**Galileo E5b** (`20.46 Msps`, `5 uf`)、**GPS L1 热身→L2C** (`2.046 Msps`, `0 uf`) 单发 120 s 在 UB482 上均输出 `OBSVMA=0`（需主频并行锁定方能出副频观测，属于单台 B210 共 LO 限制）。
  2. **BeiDou B3I**：`CONFIG SIGNALGROUP 2` 返回 `MISSING FIELD`（需查阅手册双参数格式），尚未切到 B3I 频组，留待补测。
- **执行步骤**：
  1. 若需进一步验证双频辅助，在 `M6` 双 SDR 环境下同发 `L1+L2C` / `B1I+B2I` / `G1+G2` / `E1+E5b`；
  2. 查明 UB482 `CONFIG SIGNALGROUP <g1> <g2>` 双参数格式后补测 `BeiDou B3I`（不 `saveconfig`）。
- **验收标准**：
  - 对 5 个副频分别给出明确结论（独立 PASS / 需热启动辅助 PASS / 固件硬件限制），更新 `status.json`。

---

## M4 · GNSS-SDR 动态补测与 B210 TX→RX 回环校准（P2）

### `M4-1` · 补齐其余 10 个 GNSS-SDR 静态 PASS 信号的动态轨迹验收
- **优先级**：P2
- **涉及文件**：`scripts/validate_iq.sh`、新增批跑脚本 `scripts/validate_dynamic_batch.sh`
- **执行步骤**：使用 `gnss-sim` 配合同一动态路线轨迹为 `GPS L1CA / L2C / L5`、`GAL E5a / E5b`、`BDS B1I / B2I(基带) / B3I`、`GLO G1 / G2` 生成动态 IQ（前 120 s 静态 + 120 s 匀速直线/转弯），通过 `validate_iq.sh` 核对最后一个 PVT 历元与 `truth.csv` 终点的 3D 误差 ≤ 100 m。
- **验收标准**：11 个 GNSS-SDR 静态 PASS 信号全部达成 `gnss_sdr.dynamic = pass`。

### `M4-2` · B210 TX→RX 全频段传导回环自检与校准表
- **优先级**：P2
- **物理前置**：必须由用户确认 B210 `TX0` 经 **≥30–40 dB 固定衰减器**接回 `RX0`（**严禁无衰减直连 TX→RX，否则会烧毁 AD9361 LNA！**）。
- **涉及文件**：`python/` 校准脚本 + `cal/` 输出校准 JSON
- **执行步骤**：覆盖 `1176.45 / 1207.14 / 1227.60 / 1246.0 / 1268.52 / 1561.098 / 1575.42 / 1602.0 MHz`，测量相对功率平坦度、内部 TCXO 频偏 ppm、以及证实 `1176.45 MHz`（L5/E5a/B2a）射频链路正常。
- **验收标准**：生成校准表，确认 1176.45 MHz TX 功率正常、频偏在可接受范围内。

---

## M5 · 平台工程化与多 SDR 驱动扩展（P3）

- **`M5-1` · Web 控制台多 SDR 能力边界联动**：前端消费 `GET /api/v1/devices` 的 `freq_range_hz`、`max_rate_sps`、`shared_tx_lo`、`implemented`，拦截不支持的频点/采样率/驱动发射请求，补齐 Vitest 单测。
- **`M5-2` · 实现第二个非 UHD 驱动**：按 [`../handbook/SDR_ABSTRACTION.md`](../handbook/SDR_ABSTRACTION.md) 在 `cpp/gnss-tx/src/` 实现 `HackrfSink` 或 `BladerfSink`（含 `SdrSink` 接口单测与后端驱动注册表启用）。

---

## M6 · 硬件扩展与未解信号独立验收（P4）

- **`M6-1` · 新接收链接入（PocketSDR / UM980 / UM982）**：对 `GPS L1C`、`BeiDou B1C`、`BeiDou B2a`、`BeiDou B2b`、`QZSS L1 C/A` 完成独立硬件/开源接收机端到端 PVT 验收。
- **`M6-2` · 双独立 LO 真正双频同发（第二台 B210 共 10 MHz/PPS 或 USRP X310）**：实现 `GPS L1 + L5`、`Galileo E1 + E5a`、`BeiDou B1I + B2a` 真正双频同步发射，验证 Mi 10 副频捕获与 C/N0 指标。
