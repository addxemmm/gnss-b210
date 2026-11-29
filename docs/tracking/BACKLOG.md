# 可执行开发与验证任务卡 (`BACKLOG.md`)

> **执行顺序铁律**：**`P0-0`（控制面流式真值修复）→ M2（Mi 10 优先）→ M3（UB482 串口修复与验收）→ M4 → M5 → M6**。
>
> ### 🔁 任意 Agent 收尾强制同步协议（Done-Means-Documented & Synced）
> **不论使用 Antigravity / OpenCode / DeepSeek / Claude Code / Codex，每完成一项功能开发、Bug 修复或真机实测，收尾前必须同步完成以下 5 步，否则不算完成**（改动与技术手册同步映射见 [`../AGENT_GUIDE.md`](../AGENT_GUIDE.md)）：
> 1. **确认硬件安全**：调用 `POST /api/v1/quick/stop`，确认服务器 `pgrep -a gnss-tx` 为空（`NO_TX`）。
> 2. **补全技术文档与证据**：按 [`../AGENT_GUIDE.md`](../AGENT_GUIDE.md) 映射表补全受影响的 `handbook/*.md` / `testing/VALIDATION_SOP.md`，并将实测数据、采样率、误差、underflows 与根因记入 [`../testing/EVIDENCE_LOG.md`](../testing/EVIDENCE_LOG.md)。
> 3. **更新进度数据源**：更新 [`status.json`](status.json)（信号状态/备注、`test_counts`、里程碑、`changelog`、**`next_up`**、`git_baseline`），随后执行 `python python/render_progress.py` 与 `python python/render_progress.py --check` 自动刷新 [`PROGRESS_TABLE.html`](PROGRESS_TABLE.html) 与 [`PROGRESS_TABLE.md`](PROGRESS_TABLE.md)。
> 4. **更新本任务书**：在 `BACKLOG.md` 勾选已完成任务卡、写入最新实测数值，并刷新下方 **「🎯 当前状态与立即可执行的下一步（Next Up）」**（若本地存在未入库的 `AGENTS.md`，一并更新其当前基线指针）。
> 5. **校验、汇报与双端推送**：跑通对应单测，在回复中列出本次同步的文档清单，并按 Conventional Commits 提交至 `main`、推送 `origin main`（GitHub）与 `deploy main`（Linux 服务器）。
>
> **止损规则**：同一项实测/编译错误**连续失败 2 次**或与预判矛盾时，**立即停止发射、保存原始日志并向用户汇报根因**，禁止盲目改写核心协议或重复试错。
> **严禁在未确认物理衰减连接（≥40 dB 传导/屏蔽）和 FPGA MD5 时开启真实发射（`--tx` / `tx=true`）。**

---

## 🎯 当前状态与立即可执行的下一步（Next Up）

> **当前基线**：`P0-0b`（2026-11-28 Wave 5）· 代码实现 **16/16** · 自研自检 **16/16** · GNSS-SDR **11/16** · Mi 10 静/动 **4/4**（`M2-2` 走停转弯：GAL E1 `3.8 m`、BDS B1I `11.5 m`、GLO G1 `2.5 m`；GPS L1 待解）· UB482 **2/16**（GPS L1 `5.2 m` + BDS B1I `4.2 m`）。
>
> **`P0-0` / `P0-0b` 已完成**：`truth.csv` 跨块连续且边界去重、路线时长 0.1 s 对齐、`stream_storage` 与磁盘回落告警、同秒运行目录隔离；`P0-1` 历书 `δi` ICD 修复保留（Rust 269 tests）。`LIVE_TX_CAP_S=1800 s` **仅是防遗留进程的安全上限**，不限制 900 s 长稳验证，正常会话由 `quick/stop` 结束。

1. **`[M2-1 · P0]`** Mi 10 跨分块 900 s（`/dev/shm`, `underflows=0`）：✅ BDS B1I（803 历元 / h 4.8 m，1 uf）、✅ GAL E1（811 / 2.2 m / 0 uf）、✅ GLO G1（849 / 7.2 m / 0 uf）；**GPS L1 900 s 复测中**（验证 750 s 完整历书周期；上一轮因误解停于 722 s）。
2. **`[M2-2 · P0]`** 仅剩 **GPS L1 C/A**：若 900 s 仍只有 ≤1 颗 `el`，保留 `GnssStatus` 原始记录并检查高通 HAL 历书注入，不再盲改编码。
3. **`[M3-4/5 · P1]`** 按已修正方案执行：**禁止 `CONFIG SIGNALGROUP`**；围绕 GLO `psr ≈ −2×truth` 核对 OBSVMA 伪距定义，并做 B1I→B3I / G1→G2 长稳/交接实验。
4. **`[M4-1 · P2]`** 纯离线批跑补齐其余 10 个 GNSS-SDR 静态 PASS 信号的动态轨迹验证。

---

## `P0-0` · 控制面流式真值拼接与路线时长对齐修复（`M2-1` / `M2-2` 前置必做）

- **目标与当前状态**：✅ 完成（2026-11-28，`P0-0` 前置解除；`M2-1` 全自动对表与 `M2-2` `/dev/shm` 流式重测可开工）。
- **涉及文件 / 符号**：
  - `backend/app/services/quick.py`：`_publish_live_truth()`、`_align_route_duration()`、`_choose_stream_dir()`、`_note_stream_storage()`（`_generate_live_chunk()` / `_prepare_and_run()` / `_run_live()` 内联调用）
  - `backend/tests/test_quick_stream_truth.py`（新增 13 例单元测试）
- **落地结果（严格按条实现）**：
  1. **多 chunk 拼接 `truth.csv`**：`_publish_live_truth()` 在 `index == 0` 或 `stream_dir/truth.csv` 不存在时 `os.replace()`；后续块跳过 `src` 表头、仅追加数据行。`utc/gps_tow` 为各块绝对时标，`receiver_probe.py --truth` 可跨块按 UTC 匹配（`elapsed_s` 仍是块内相对值）。`manifest.json` / `rf.sigmf-meta` 保持原覆盖逻辑。
  2. **路线时长 0.1 s 向上对齐**：`_align_route_duration()` 用 `math.ceil(meta.duration_s * 10) / 10` 抬升 `--duration`，并在 `duration + 0.2 > meta.duration_s` 时 `trajectory.extend_hold(path, duration + 0.2)`，已消除 `trajectory ends at 365.096 s but --duration is 365.1 s`。
  3. **暴露 `stream_storage`**：`_choose_stream_dir()` 返回 `("shm"|"disk")`；`_run_live()` 写入 `session["stream_storage"]`（`/quick/status` 可见）与 `run.json.stream_storage`；回落磁盘时 `generate.log` 写入 `[WARN] /dev/shm free bytes insufficient; falling back to disk tmp/ (need <N> bytes)`。
  4. **`P0-0b` 复审加固**：chunk 边界共享 epoch（`utc == duration`）去重、缺失行尾换行自动修复、`stamp` 追加 3 字节随机后缀防同秒目录复用、0.1 s 对齐加 `round(...,6)-1e-9` epsilon；回归新增 3 例。
- **验证结果**：`backend/tests/test_quick_stream_truth.py` 13 passed；本地后端全量 `197 passed`；服务器部署后 `backend/.venv/bin/pytest -q` **218 passed**；`ruff check` 全绿；`./scripts/doctor.sh` **OK**（FPGA MD5 `f8a3511c7a2a5d13ed07a494b49c874e`、B210 `2548123` SuperSpeed、8080 由 `gnss-web` 持有）；重启后 `/quick/status` 正常且 `pgrep -a gnss-tx` 为空（`NO_TX`）。
- **验证命令与 PASS 门禁**：
  ```bash
  # 本地快速单测 + 服务器全量后端测试与部署
  python -m pytest backend/tests/test_quick_stream_truth.py backend/tests/test_sdr.py -q
  git add backend/ && git commit -m "fix(backend): append live truth.csv across chunks and align route duration"
  git push origin main && git push deploy main
  ssh gnss-b210 "cd /home/emba/workspace/gnss/app && backend/.venv/bin/pytest -q && ./scripts/gnssctl.sh restart && ./scripts/doctor.sh"
  ```
- **止损规则**：若服务器上因磁盘/权限导致 `backend/.venv/bin/pytest` 已有用例失败，立即记录失败用例名并停止部署重启。

---

## `P0-1` · GPS LNAV 历书 `δi` 编码修复（M2-2 / M2-1 GPS 前置 · ✅ 代码完成，待真机复测）

- **目标与当前状态**：✅ 已修复并单测通过；服务器重建 `gnss-sim` 后待 GPS 复测确认。
- **证据（2026-11-28，见 `EVIDENCE_LOG.md` 0.3）**：GPS L1 连续 4 轮“12 星可见、C/N0 47–50、`eph` 数千，但 `fix=0/used=0`”；手机仅对 1–4 颗 PRN 给出 `el/az`。对照 11-27 成功轮，恰好 PRN 19/20/21/22 四颗可用才 Fix。`truth.csv` 证明 12 颗均在正仰角，排除几何问题。
- **根因 / 改动**：`crates/gnss-core/src/lnav.rs::almanac_words()` 把完整 `i0/PI` 写入 16-bit signed 历书 `δi`，发生溢出环绕。改为 IS-GPS-200 规定的 `δi = i0 - 0.30` semicircles（LSB `2^-19`）。
- **验证门禁**：新增 `gps_almanac_inclination_uses_delta_i_reference`；`cargo fmt --check` / `clippy -D warnings` / `cargo test` **269 passed**。真机复测：`start=09:30Z`（PRN 19/20/21/22 同时在空）GPS 600 s 应出现 ≥4 星 3D Fix，并完成 `M2-2` truth 判定。
- **止损规则**：若重建后 GPS 仍只有 ≤3 颗 `el>0`，停止修改历书编码，转而保存 `GnssStatus` 原始数据并检查高通 GNSS HAL 的历书注入路径。

---

## M1 · 工程目录重构、参考清理与文档/进度 SSOT 化（已完成 ✅）

- **状态**：✅ 完成（2026-11-28 `ec6c7bf`..`8dfde48`）
- **产物**：清理 5 个旧参考仓库并提取 PDF 至 `GNSS/reference-icds/`；建立工作区总览 `GNSS/README.md`；拆分 `presets/{gnss-sdr,scenes}`；落地 `status.json -> python/render_progress.py -> PROGRESS_TABLE.{html,md}`（含 **Next Up** 面板与筛选搜索）；精简合并 `docs/{handbook,testing,tracking,archive}`；固化 `Done-Means-Synced` 协议。

---

## M2 · Mi 10 优先：小米 10 支持协议全场景验收（P0）

> 小米 10（`e03e3272`, Android 13, GNSScope 1.2.0）单系统独立支持 **4 个信号**：`GPS L1 C/A`、`Galileo E1`、`BeiDou B1I`、`GLONASS G1`。静态与 600 s 单文件路线均已 PASS。
> **跨星座铁律**：切换信号前**必须执行 `adb -s e03e3272 reboot`** 并等 `sys.boot_completed == 1` + 开启飞行模式 + 清 aiding，否则旧星座状态会导致假 `eph=0`。

### `M2-2` · 高动态 / 走走停停 / 90° 转弯 / 静↔动切换 × 4 信号（🟡 2/4 已通过）
- **目标与当前状态**：✅ **Galileo E1**（3.8 m / 58 历元）、✅ **BeiDou B1I**（11.5 m / 227 历元）、✅ **GLONASS G1**（2.5 m / 361 历元 / 0 underflow）已 PASS；🟡 **GPS L1 C/A** 待解（`P0-1` 历书 `δi` 修复后手机仍只用缓存历书，见 `EVIDENCE_LOG` 0.3）。
- **涉及文件 / 符号**：`presets/scenes/urban_stop_and_go.json`、`backend/app/services/quick.py`（`P0-0` 后生效）、`python/receiver_probe.py`
- **具体执行步骤**：
  1. `P0-0` 已落地并部署（`truth.csv` 跨块连续、`stream_storage=shm` 可见）；确认服务器 `/dev/shm` 空闲 `≥12.5 GB`（`ssh gnss-b210 "df -h /dev/shm"`）。
  2. 对 **GPS L1 C/A**（Nairobi `-1.2864, 36.8172, 1795`, `fs=2500000`, `cn0=48`, `gain=87`）与 **GLONASS G1**（Moscow `55.7558, 37.6173, 150`, `fs=10000000`, `cn0=50`, `gain=85`）分别先 `adb -s e03e3272 reboot` + 启动 GNSScope。
  3. 调用 `POST /api/v1/quick/start` 下发 `mode="route"`, `preset="car_city"`, `route_hold_s=150`, `loop=true`, `tx=true` 与对应城市三段走停转弯轨迹（等待约 430 s 后 `POST /api/v1/quick/stop`）。
  4. 拉取手机最新 NDJSON 日志与服务器拼接好的完整 `truth.csv`，执行判定：
     ```powershell
     python python/receiver_probe.py phone --log <pulled_dir> --latest 2 --since "<UTC>" `
       --truth <truth.csv> --truth-tolerance-m 30 --truth-speed-tolerance-mps 2.5 --json-out <out.json>
     ```
- **量化验收门禁**：4 个信号全部 `RESULT: PASS`，`underflows == 0`（`/dev/shm`），`matched >= 30`，终点水平误差 ≤ 30 m，速度误差 ≤ 2.5 m/s，转弯与再加速不失锁。
- **止损规则**：若 `loop=true` `/dev/shm` 且 `gain=87` 下 GPS L1 仍出现超过 300 s 有星 (`C/N0 >= 45`) 却仅 1 颗星 `eph`、其余 `eph=0`，停止盲调并检查 `adb logcat` 与 LNAV `page18/25` 广播。

### `M2-1` · 跨分块持续流 900 s（300 s chunk × 3）× 4 信号
- **目标与当前状态**：🟡 **3/4 已测**：✅ **BeiDou B1I** 900 s（803 历元，h 4.8 m / 3D 18.1 m，`underflows=1`）；✅ **Galileo E1** 900 s（811 历元，h 2.2 m / 3D 19.1 m，`underflows=0`）；✅ **GLONASS G1** 900 s（849 历元，h 7.2 m / 3D 20.9 m，`underflows=0`）；⛔ **GPS L1** 950 s 复测 12 星 C/N0 49.8 但 `eph=0/el=0`、无 Fix → 按止损结束长时 GPS。
- **涉及文件 / 符号**：`presets/scenes/highway_cruise_900s.json`、`backend/app/services/quick.py`、`python/phone_validate.py`、`python/receiver_probe.py`
- **具体执行步骤**：
  1. 确认服务器 `/dev/shm` 空闲 `≥12.5 GB`、`tx_allowed=true`。
  2. 依次对 `GPS L1 C/A`（2.5 Msps / gain 85）、`Galileo E1`（5.0 Msps / gain 85 / cn0 48）、`BeiDou B1I`（4.092 Msps / gain 89.75 / cn0 50）、`GLONASS G1`（10.0 Msps / gain 85 / cn0 50）切换前 `adb reboot`，下发 `loop=true`, `mode="route"`（参照 `highway_cruise_900s.json`，`route_hold_s=120`）。
  3. 持续发射 `920 s`（覆盖 ≥3 个分块边界），随后 `POST /api/v1/quick/stop`，检查 `stream_storage=="shm"`、`tx.log` 的 `underflows`，并以拼接后的 `truth.csv` 运行 `receiver_probe.py phone --truth-tolerance-m 50 --truth-speed-tolerance-mps 2.0`。
- **量化验收门禁**：4 信号 `underflows == 0`；跨 chunk 边界前后 ±10 s 内 `fix` 连续无跌落；`RESULT: PASS`。
- **止损规则**：若 10 Msps 切块瞬间仍出现 >5 次 underflow，停止继续跑下一信号，在 `BACKLOG` 记录 chunk 切换阻塞点并汇报（需加 `gnss-sim` 线程上限或 `nice` 隔离 CPU）。

### `M2-3` · 冷启动 TTFF & hAcc 统计基准（4 信号各 ≥10 次）
- **目标与当前状态**：🟡 脚本与单测已完成（`python/ttff_bench.py`，25 例；`python/tests` 46 passed）；2026-11-29 已用今日日志回放得到 BDS 33 s / GAL 82 s / GLO 59–61 s（hAcc P50 3.79–8.92 m），**4×10 批量冷启动仍待专项执行**。
- **涉及文件 / 符号**：新增 `python/ttff_bench.py` 与 `python/tests/test_ttff_bench.py`
- **具体执行步骤**：
  1. ✅ 已新增 `python/ttff_bench.py`（TTFF + 稳定 30 s hAcc P50/P90/Max，支持 `--start/--tag/--stable-s/--json-out/--csv-out/--max-ttff-s`），`python/tests/test_ttff_bench.py` 25 例；已在 11-27 四信号 600 s 日志上回放验证（GPS 418 s / GAL 71 s / B1I 31 s / GLO 37–146 s）。
  2. 对 `GPS L1 / GAL E1 / BDS B1I / GLO G1` 各连续执行 10 次冷启动，保存汇总 JSON/CSV 至 `out/ttff_bench/`（非 Git），写入 `docs/testing/EVIDENCE_LOG.md`。
- **量化验收门禁**：4 × 10 = 40 次冷启动成功率 100%（单次 TTFF ≤ 120 s），`pytest python/tests -q` 全绿。
- **止损规则**：单信号连续 2 次 TTFF > 120 s 立即中止该批统计并记录 `logcat`。

---

## M3 · UB482 串口诊断修复与多系统射频验收（P1）

> **2026-11-28 `COM5` 实测硬件档案（已证伪旧假设）**：
> - `MASK = -0.000000`（未屏蔽）；`#VERSIONA` 授权 `B123G12R12E15bS1Z12`（支持 BDS B1/B2/B3、GPS L1/L2、GLO G1/G2、GAL E1/E5b、SBAS S1、QZSS L1/L2；无 L5/E5a/B2a/L1C/B1C/B2b）；
> - `mode rover, HEADINGMODE FIXLENGTH`（单天线必接主口 **`ANT1`**）；`reset` 是硬件重启并重载 Flash NVM（**禁 `freset`/`saveconfig`**）。

### `M3-1` · 扩展 `receiver_probe.py ub482` 本地串口与诊断解析（✅ 已完成）
- **产物**：`python/receiver_probe.py` 已支持 `--serial` / `--baud` / `--cold-reset` / `--json-out`、`parse_unicore_diagnostics()`、`bad_checksum=0` 回显过滤、`QZSS PRN>=33` 归类、`1.3 s` 星历读取窗；单测 21 passed。

### `M3-2` · GPS L1 C/A 串口基线（✅ 已通过）
- **实测结果**：`SOL_COMPUTED` `8/8` 星，3D 误差 **5.2 m**，`GST RMS 1.67 m`，`#GPSEPHEMA=8`。

### `M3-3` · BeiDou B1I `INSUFFICIENT_OBS` 修复与验收（✅ 已通过）
- **实测结果**：最新 `main` 配合 `COM5` 实测直接 PASS：`6/6 used`，`#BDSEPHEMA=6`，3D 误差 **4.2 m**，`GST RMS 3.96 m`（无需修改 `T_GD1`）。

### `M3-4` / `M3-5` · UB482 Galileo E1 / GLONASS G1 / QZSS 解出星历却 `OBSVMA=0` 根因排查
> **2026-11-28 复核修正**：`#OBSVMA` 的 `;N` 是**跟踪观测数**（V2 R3.2 §7.3.2），不是 PVT 使用数；`ub482/ub482.log` 中 GSV 可见系统从未在 OBSVMA 中缺失。`;0` 等价于“本历元没有任何跟踪星”。因此先按 `M3-6` 步骤 1 区分 **实时星历** 与 **NVM 缓存回读**（`reset` 会重载 Flash 星历），再判断是采集锁定还是伪距有效位问题；**禁止**用 `SIGNALGROUP` 解释此现象。
>
> **2026-11-29 复测结论**：GLO G1 在预热 **55 s** 后 `BESTPOSA=SOL_COMPUTED/SINGLE`（8/8 星，`55.75581491,37.61728554,113.84 m`，`GST RMS 3.54 m`）→ **PASS**。此前的 `OBSVMA=0`/负伪距是**锁定建立前瞬态**，不是 `SIGNALGROUP`、NVM 缓存或伪距定义问题；UB482 非 GPS 系统需先预热约 55 s 再判定。**E1（5.0M/55s、20.46M/85s）、QZSS（2.5M/55s、5M/120s）、B3I（20.46M/85s）均 0 观测，已按止损暂停**；后续需主副频交接工具或接收机对比。
- **目标与当前状态**：🟡 已证实可解星历，观测/PVT 链路待查：
  - **GLO G1**：`loop=false`（489 uf）曾锁定 6/6 星出莫斯科 ~8 m 平面坐标（标 `VARIANCE`）；`/dev/shm`（2 uf）刷新 6 条 `#GLOEPHEMA`（`toe=538218`），`OBSVMA=0`。
  - **GAL E1**：`5/20.46 Msps` 刷新 `#GALEPHEMA` PRN 26/33（`toe=538800`, `FINE` 时标），`OBSVMA=0`。
  - **QZSS L1**：`#GPSEPHEMA` 解出 PRN 34/35（即 194/195），`OBSVMA=0`。
- **涉及文件 / 符号**：`../ub482/UB482_User_Manual_CH_R41.pdf`、`crates/gnss-core/src/{glonass,galileo,lnav,ca}.rs`、`python/receiver_probe.py`
- **具体执行步骤**：
  1. 先通过 `COM5` 只读查询 `CONFIG`、`PVTSOURCE` / `RTKTYPE` / `OBS` 相关输出配置（查 `UB482_User_Manual_CH_R41.pdf` 中关于 `OBSVMA` / 单系统 GLONASS / Galileo 解算开关与时标同步条件，如 `GPSTIME` vs `GLOTIME`、`PSRSMOOTH`、`ELEVATION` 门限）。
  2. 在 `240 s` 稳定 `/dev/shm` 发射下分别抓取 `#RAWIMUA`/`#RANGEA`/`#GONGGA`/`#GLGSA`/`#GAGSA`/`#BESTPOSA` 对比（不得用 `freset`/`saveconfig`），先查清为什么“能解星历却不出 `OBSVMA`”。
- **量化验收门禁**：至少明确 1–2 个系统的缺失门限（并在修复/调参后取得 `SOL_COMPUTED` 3D Fix 误差 ≤ 30 m），或给出硬件/固件级明确诊断证据。
- **止损规则**：在未对对比文件 `gnss-sdr` / `Mi 10` 发现任何错误前，**禁止盲改 `crates/gnss-core` 已在手机和 GNSS-SDR 通过的电文/扩频逻辑**；若要调 Rust，必须先用本地单元测试复现并写出对比差异。

### `M3-6` · UB482 副频边界实测与 `CONFIG SIGNALGROUP` 前提复核（🟡 前提已证伪，改为纯只读/交接实验）
- **目标与当前状态**：✅ 已实测证明 `BeiDou B2I`（0 uf）、`GLONASS G2`（0 uf）、`Galileo E5b`（5 uf）、`GPS L1 热身→L2C`（0 uf）在单发 120 s 下均输出 `OBSVMA=0`。
- **2026-11-28 桌面复核结论（只读，未接触 COM5）**：
  - UB482 R3.00 的命令集属于 **Nebulas-II**（`UB482_User_Manual_CH_R41.pdf` 只是 26 页安装手册，无命令附录；真正参考是 *Unicore Reference Commands Manual For High Precision Products V2 EN R3.2*，适用 UM4B0/UM482/**UB482**）。
  - `CONFIG SIGNALGROUP` 是 **Nebulas-IV（UM980/UM982）** 的频组分配命令；且 **TypeNum 1–8 全部包含 BDS B3I**，因此它**不可能**是 B3I 单发无观测的开关。
  - 该命令在 UB482 上无只读查询形式，修改会**自动保存并可能自动重启**（N4 手册 §4.23），无法证明可回滚 → **禁止在 UB482 上执行 `CONFIG SIGNALGROUP`**（原先“补双参后切 B3I”的计划作废）。
- **重定义后的执行步骤（零持久配置修改）**：
  1. **先验证星历来源**：✅ 2026-11-28 GLO 已完成：基线 `GLOEPHEMA=0` → 发射后 8，`GLGSV`/OBSVMA 均 8，确认 live 解码；但伪距为负、PVT 拒绝，见下方 M3-4/5 实测记录。
  2. **判定规则**：GSV 有 C/N0、OBSVMA 仍 `;0` ⇒ 跟踪/伪距有效位问题；GSV 也无星 ⇒ 采集/锁定问题，停止追查输出门限。`#OBSVMA` 的 `;N` 是**跟踪观测数**而非 PVT 使用数（V2 R3.2 §7.3.2），`ub482/ub482.log` 的 7,537 个历元中 GSV 可见系统从未在 OBSVMA 中缺失。
  3. **主/副频交接实验（不共发）**：B1I 发射 60 s 确认 `OBSVMA≥3` 后，**不重启/不 reset** 直接切 B3I，观察 B3I 记录是否在主频通道消失后出现；G1→G2、E1→E5b 同法。用于验证“副频必须由主频伴随捕获”的假设。
  4. 全程仅允许 `versiona/config/mask/mode/loglist/antennaa/bestposa` 等只读查询；结束核对 `config`/`mask`/`mode` 与基线逐字一致，**禁止 `freset`、`saveconfig`、`unlog`、`CONFIG ANTENNA POWERON`**。
- **量化验收门禁**：给出 GSV↔OBSVMA 一致的实测结论，并明确至少一个系统“无观测”属于跟踪锁定还是输出门限；若主/副频交接实验出现 B3I/G2/E5b 观测，则记录为“需主频伴随”的硬件边界。
- **止损规则**：同一系统连续 2 次 120 s 仍 `GSV=0` 且无新证据时停止，不再尝试任何持久配置；保留原始 `receiver_probe --json-out` 与串口日志。

---

## M4 · GNSS-SDR 动态批量补测与 B210 回环校准（P2）

### `M4-1` · 补齐其余 10 个 GNSS-SDR 静态 PASS 信号的动态轨迹验收
- **目标与当前状态**：🟡 待执行（离线脚本，**不需要手机/UB482/USRP TX**，任意时刻可独立完成；当前仅 `Galileo E1` 动态 PASS，其余 10 项静态 PASS 信号为 `partial`）。
- **涉及文件 / 符号**：`scripts/validate_iq.sh`、新增 `scripts/validate_dynamic_batch.sh`、`presets/gnss-sdr/*.conf`
- **具体执行步骤**：
  1. 用 `gnss-sim` 生成带 `120 s 静 + 120 s 直线加速/转弯` 轨迹的 10 组动态 IQ + `truth.csv` 到 `/tmp/val_dyn/<sig>/`：`GPS L1CA / L2C / L5`、`GAL E5a / E5b`、`BDS B1I / B2I(基带) / B3I`、`GLO G1 / G2`。
  2. 依次运行 `scripts/validate_iq.sh` 核对最后一个 PVT 与 `truth.csv` 终点的 3D 误差 ≤ 100 m。
- **量化验收门禁**：11 个 GNSS-SDR 静态 PASS 信号全部升级为 `gnss_sdr.dynamic = "pass"`，日志归档汇总进 `EVIDENCE_LOG.md` 与 `status.json`。

### `M4-2` · B210 TX→RX 全频段传导回环自检与校准表
- **物理前置**：**必须由用户明确确认 B210 `TX0` 经 ≥30–40 dB 固定衰减器接入 `RX0`（严禁无衰减直连，否则会烧毁 AD9361 LNA！）**。
- **涉及文件 / 符号**：新增 `python/loopback_cal.py`、输出 `cal/b210_2548123.json`（不入库，见 `.gitignore`）
- **具体执行步骤**：逐频点测量 `1176.45 / 1207.14 / 1227.60 / 1246.0 / 1268.52 / 1561.098 / 1575.42 / 1602.0 MHz` 的相对功率平坦度与 TCXO 频偏 ppm，验证 `1176.45 MHz` 链路健康。
- **量化验收门禁**：生成校准 JSON 并确认 8 频段发射幅度平坦度与频偏在预期范围内。

---

## M5 · 平台工程化与多 SDR 驱动扩展（P3）

- **`M5-1` · Web 控制台多 SDR 能力边界联动**：
  - 改动 `web/src/pages/Console.tsx` 与 `web/src/components/console/*`：读取 `GET /api/v1/devices` 的 `freq_range_hz`、`max_rate_sps`、`shared_tx_lo`、`implemented`，在前端直接禁用/提示超出选中 SDR 硬件能力的参数组合；补齐 `cd web && npm test && npm run build`。
- **`M5-2` · 实现第二个非 UHD 驱动**：
  - 按 [`../handbook/SDR_ABSTRACTION.md`](../handbook/SDR_ABSTRACTION.md) 在 `cpp/gnss-tx/src/` 实现 `HackrfSink`（或 `BladerfSink`）并扩展 `create_sdr_sink()`、C++ 接口单测及 `backend/app/services/sdr.py` 注册表。

---

## M6 · 硬件扩展与未解信号独立验收（P4）

- **`M6-1` · 新接收链接入（PocketSDR / UM980 / UM982）**：对 `GPS L1C`、`BeiDou B1C`、`BeiDou B2a`、`BeiDou B2b`、`QZSS L1 C/A` 完成独立软件/商用接收机端到端 PVT 验收。
- **`M6-2` · 双独立 LO 真正双频同发（第二台 B210 共 10 MHz/PPS 或 USRP X310）**：实现 `GPS L1 + L5`、`Galileo E1 + E5a`、`BeiDou B1I + B2a`、`GPS L1 + L2C`、`BeiDou B1I + B2I`、`GLONASS G1 + G2` 真双频同步发射，验证 Mi 10 1176.45 MHz 副频与 UB482 副频观测锁定。
