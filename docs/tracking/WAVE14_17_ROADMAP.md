# GNSS-B210 深化演进总计划与可执行任务书（Wave 14–17 · `M14`–`M17`）

> 制定日期：2026-12-04 · 基线提交：`e86b855`（Wave 13 收口）  
> 协同架构：**Antigravity (AGY · Gemini 4 Neon High)** 规划 / 审查 diff 与实测 / 同步文档与 SSOT / 提交推送 + **`oh-my-pi` (`omp` · `opencode-go-plana/deepseek-v4.1-flash`)** 在统一工作区 `--cwd C:\Onedrive\Workspace\addx\GNSS` 下执行改码、编译与离线/屏蔽箱验证。

---

## 1. 总体演进目标与硬件能力边界图谱

在 Wave 1–13 已实现“**16 信号代码全接入 + GNSS-SDR 11/11 静态 PASS + UB482 四大主星座静/动/900 s 全满贯 + 20.46 Msps 宽带动态与在线调增益**”的基础上，Wave 14–17 围绕现有唯一硬件集合开展**纵深能力跃迁**，将本台架从“功能通路验证台”升级为“**超实时高动态 + 物理损伤注入 + 测量级 vs 消费级原始观测量深度评测 + 自动化双机回归工作台**”：

| 台架要素 | 物理/软件身份 | 已知硬件边界（不可违背） | Wave 14–17 深化方向 |
|---|---|---|---|
| **SDR 发射端** | 1× USRP B210 mini (`serial=2548123`, BlackSDR FPGA MD5 `f8a3511c7a2a5d13ed07a494b49c874e`, `/dev/shm=16 GB`, 24 核宿主) | 单 TX LO（不可 L1+L5/B1I+B3I 双频同发）；BlackSDR FPGA 严禁覆盖；20.46 Msps 当前合成耗时 `29.25–29.83 s/30 s` 块 | **Wave 14**：合成热循环 + 并行直写提速 **2–3×** + UHD RT 调度，打通 `20.46 Msps` 全场景零欠载与 `25 Msps / MCR 50 MHz` 持续流 |
| **测量级主接收板** | Unicore UB482 (`R3.00Build20655`, `COM5@115200` / `:5001`) | 仅支持 L1/B1I/E1/G1 主频（B3I/B2I/L2C/E5b 需双 LO）；2019 固件忽略 E16/E32；严禁 `freset`/`saveconfig`/`CONFIG SIGNALGROUP` | **Wave 15–16**：大气改正对比、抗遮挡/多径/干扰门限标定、`#OBSVMA` 原始伪距/多普勒/周跳 + `#BESTVELA` 毫米/厘米级残差评测 |
| **消费级对比端** | Xiaomi Mi 10 (`e03e3272`, Android 13, `gnsscope/` 1.2.0 → 1.3.0) | HAL 不支持 L2/B2I/B3I/E5b，GPS L1 受商业 HAL 限制以历史 600 s 结项；未适配 `GnssMeasurement` 原始观测回放 | **Wave 16**：升级 `GNSScope 1.3.0`（`CLEAR_AIDING` + `GnssMeasurement` NDJSON 原始观测流），打通宽带 `180 s` 全 Fix 与双机同台抗欺骗/损伤对照 |
| **执行调度中枢** | Antigravity + `omp` + FastAPI/React (`gnss-b210/`) | 严格区分 `NO_TX` 卡片与「用户授权屏蔽箱真发」卡片；每次真发结束必须 `NO_TX` | **Wave 14–17**：分波次拆分为最小可执行 `omp` 简报，**Wave 17** 落地 Web 双机损伤台与无人值守套件 `bench_suite.py` |

---

## 2. Wave 14 (`M14`) · 合成引擎 2–3× 提速、RT 零欠载与 `25 Msps` 突破

> **直击痛点（实测证据 `M13-2` / `M13-3`）**：`20.46 Msps` 宽带 30 s 块生成耗时 `29.25–29.83 s`（`97.5–99.4%` 实时），导致 `3A`（`uf=1`）与 `3C` 900 s（`uf=5`）；`25 Msps` 耗时 `30.936 s`（`96.9%` 实时）仅靠预读支撑 `≤204 s`。根因全部集中在以下 4 处可定量优化点：
> 1. `crates/gnss-synth/src/rng.rs:35`：逐样本执行 `f64` Box-Muller（`ln()` + `sqrt()` + `sin_cos()`，20.46M 次/秒）；
> 2. `crates/gnss-synth/src/synth.rs:116–141`：内循环按样本 `f64` 累加且 `boc_sign` 每样本 2 次 `f64::floor()`（12 通道 CBOC 开销巨大）；
> 3. `synth.rs:415–450`：每 `workers` 个 100 ms 块建一次 `std::thread::scope` 栅栏、堆分配 `Vec<u8>` 后回主线程串行 `BufWriter::write_all`；
> 4. `cpp/gnss-tx/src/tx_engine.cpp`：未调用 `uhd::set_thread_priority_safe(1.0, true)`，且 `--start-delay 2` 首包等待与稳态超时混计进 `send_timeouts`。

### `M14-1` · Rust `gnss-synth` 热循环与并行直写优化（P0 · 纯软件 `NO_TX`）

- **目标文件**：`crates/gnss-synth/src/{rng.rs,synth.rs,lib.rs}`、`docs/handbook/SIGNAL_ENGINE_GUIDE.md`
- **技术方案**：
  1. **快高斯噪声（`rng.rs`）**：实现确定性快正态采样（例如 `f32` Ziggurat / 成对查找表或快 `ln/sin_cos` 近似，仍以每毫秒确定性 `seed` 驱动，保证 `rng::tests::gaussian_moments` 均值 `|mean| < 0.01`、方差 `|var - 1.0| < 0.02` 与 `deterministic` 全部通过）。
  2. **1 ms 分块 `f32` 蓄积 + 边界 `f64` 重锚（`synth.rs`）**：每毫秒外层仍由 `f64` `MsStep`（`code0`、`dphase`、`phase0`）精确规划零累积误差；仅在 1 ms 内循环中用 `f32` NCO 复乘与累加、`ibuf/qbuf` 使用对齐 `Vec<f32>`，并在进入循环前用 12 倍频整数查表（`subchip 0..12` LUT）替代 per-sample `f64::floor()` 的 `Boc11` / `CbocB` / `CbocC` / `Qmboc` / `Tmboc` 分支；每 16 个样本/或按 SIMD 友好步长展平循环（显式向量化友好的不可别名切片写）。
  3. **零拷贝并行落盘（`synth.rs`）**：在 `/dev/shm` 或预扩大小的文件上通过 `FileExt::write_all_at`（Linux `pwrite`；Windows/fallback 保留有序提交）按偏移直接写入预分配文件，消除大 `Vec<u8>` 搬运与 `thread::scope` 批次尾部同步阻塞；保持 `LIVE` 与 `non-reuse` 输出比特分布/统计精度与基线一致（AGC `scale`、`signal_rms_lsb`、`clipped=0`）。
- **PASS 门禁（NO_TX）**：
  1. 独立 30 s `Multi Wideband` 合成耗时：**`20.46 Msps` ≤ 15.0 s**（对比 `29.5 s`，提升 `≥ 2×`），**`25.0 Msps` ≤ 20.0 s**（对比 `30.94 s`，稳超实时）；
  2. GNSS-SDR 离线回归全绿：`GPS_L1CA`、`BDS_B1I`、`GAL_E1`（`2.5/20.46M`）、`BDS_B3I`、`GAL_E5A` 与 20.46M 宽带相关峰单测全部 PASS；
  3. `cargo fmt`、`cargo clippy -- -D warnings`、`cargo test --workspace` 全部 0 警告通过。

### `M14-2` · C++ `gnss-tx` UHD RT 优先级与启动超时分离（P1 · 纯软件 `NO_TX`）

- **目标文件**：`cpp/gnss-tx/src/tx_engine.cpp`、`cpp/gnss-tx/tests/`、`docs/handbook/SDR_ABSTRACTION.md`
- **技术方案**：
  1. 在 `UhdB210Sink::run` 进入发送循环前调用 `uhd::set_thread_priority_safe(1.0F, true)`（权限不足时仅打印 `warning` 不中断退出）；
  2. 将首次 `--start-delay` 期间产生的超时拆分为独立统计字段 `startup_timeouts`（不在 `first_send` 之后计入异常告警），保留稳态 `send_timeouts` 精准反映 USB3 卡顿；
  3. 补充 CTest 单元测试校验超时计数语义与日志输出格式，确认 `scripts/check_all.sh` 全绿。

### `M14-3` · 宽带 20.46M 满贯闭环复测 & `25 Msps / MCR 50 MHz` 转正验收（P0 · 用户授权屏蔽箱真发）

- **前提**：`M14-1` + `M14-2` 已合入并部署重建（`./scripts/build.sh` + `./scripts/gnssctl.sh restart`），且 `bench_preflight.py` 8/8 OK。
- **实施与 PASS 门禁（按 `M13-3` 严格门槛）**：
  1. **`20.46M` 遮挡 + `200 m` 爬坡（3A 复测）**：`stream_storage=shm`、**`uf=0`**、`source_stalls=0`、非遮挡区 0 失锁、仅 `210:230` 窗口失锁且出窗 **`reacq_s ≤ 15 s`**、`P95_h ≤ 15 m`、`P95_3D ≤ 30 m`、`P95_Up ≤ 20 m`。
  2. **`20.46M` 900 s 长稳 / 30 块循环（3C 复测）**：`chunks ≥ 30`、`stream_storage=shm`、**`uf=0`**、`source_stalls=0`、UB482 `matched ≥ 700`、`displacement ≥ 15 km`、`P95_h ≤ 15 m`、`P95_3D ≤ 30 m`、Mi 10 旁路在线。
  3. **`25 Msps / MCR 50 MHz` 240–300 s 持续流摸底**：验证 `stream_storage=shm`、`MCR = 50 MHz`、**`uf=0`**、`source_stalls=0`、UB482 `PASS`；达成后将 `25 Msps` 由“短时实验档”正式升级并更新 `defaults.py` / `multiband_wideband.json` 备注。

---

## 3. Wave 15 (`M15`) · 物理层仿真深化：大气模型 + 城市峡谷 / 多径 / 干扰平台

> **价值定位**：Wave 1–13 的信号是“无电离层、无对流层、恒定仰角功率、无多径、无干扰”的理想真空信号（如 `M13-2` GNSS-SDR 固定 `E −34.2 m` 即源自缺失电离层/对流层改正）。Wave 15 让模拟器具备真实物理传播与对抗场景测试能力。

### `M15-1` · 可选 Klobuchar 电离层 + Saastamoinen 对流层物理模型（P1 · `NO_TX`）

- **目标文件**：`crates/gnss-core/src/{iono.rs,lnav.rs,orbit.rs}`、`crates/gnss-synth/src/{plan.rs,lib.rs}`、`crates/gnss-cli/src/main.rs`
- **技术方案**：
  1. 在 `gnss-core` 实现标准 Klobuchar 8 参数电离层模型（解析 RINEX header `IONOSPHERIC CORR` `GPSA`/`GPSB`，缺省回退典型日间参数并写入 GPS LNAV SF4 Page 18 `α/β` 参数）与 Saastamoinen 干湿对流层延迟模型；
  2. 在 `gnss-cli` / `plan_channel` 暴露 `--iono off|klobuchar` 与 `--tropo off|saastamoinen`（**默认保持 `off` 确保既有零偏差门禁回归为零风险**，开启时按码群延迟 `+\Delta t_{iono}`、载波相位超前 `-\Delta t_{iono}` 与频率平方反比精确作用至每通道）；
  3. 离线验证：开启 `--iono klobuchar --tropo saastamoinen` 跑通 GNSS-SDR `GAL_E1` 与 `GPS_L1CA`，对比基线 `E -34.2 m` 偏移收窄至 `≤ 10 m`（双向物理自洽验证）。

### `M15-2` · 城市峡谷遮蔽、2-Ray 多径与可控干扰注入（P1 · `NO_TX`）

- **目标文件**：`crates/gnss-synth/src/{impairments.rs,plan.rs,synth.rs}`、`crates/gnss-cli/src/main.rs`
- **技术方案（全部通过可组合纯数据结构，不破坏默认零损伤路径）**：
  1. **仰角衰落与方位遮蔽**：`--elev-cn0-model` 按真实天线方向图从低仰角滚降 C/N0（替代固定 45 dB-Hz）；`--mask-sector az1:az2:min_elev_deg` 模拟楼宇遮挡扇区，配合动态路线输出真实 DOP 跳变与可见星数波动（且记录进 `manifest.json` 供评估对齐）；
  2. **可控 2-Ray 镜面多径**：`--multipath delay_chips:atten_db:dopp_hz` 在直达通道叠加衰减、延迟与缓变相偏复制分量，直接产出可控码相关峰畸变与伪距偏移；
  3. **定时窄带 CW / 宽带带限干扰**：`--jammer cw|band:offset_hz:jsr_db:start_s:end_s` 在时间窗内按相对信号功率 `J/S` 叠加单音或高斯带限噪声（自动动态计入 AGC 防止 int16 溢出削波）。
- **PASS 门禁（NO_TX）**：`gnss-core`/`gnss-synth` 单测校验功率谱峰偏移、遮蔽星历 `manifest.json` 记录、GNSS-SDR 多径码偏差与干扰窗口失锁/重捕离线通过。

### `M15-3` · 屏蔽箱双机物理损伤对抗基准：UB482 vs Xiaomi Mi 10（P1 · 用户授权真发）

- **实施**：在 `Multi Wideband (B1I+L1+E1)`（或 `GPS+GAL`）下同步开启 UB482 (`COM5`) 与 Mi 10 (`GNSScope`)：
  1. **电离层/对流层开关对比**：验证 UB482 开启默认大气模型下三维绝对误差收敛与 `#OBSVMA` 残差变化；
  2. **城市峡谷扇区遮蔽**：比较测量板 UB482 vs 手机 Mi 10 在非对称几何（`HDOP > 3`）下的漂移控制能力；
  3. **可控 CW / 带限干扰扫 `J/S`（`0 → +25 dB`）**：实测两台接收机失锁门限与干扰退出后重捕恢复时长，形成首份双机抗干扰对照报告。

---

## 4. Wave 16 (`M16`) · 小米 10 (`GNSScope 1.3.0`) + UB482 原始观测级深度适配

> **直击痛点（实测证据 `M13-2` / `M13-3`）**：当前仅用小米 10 做了位置层对比和 `60 s` 旁路快照（因无无重启清除辅助命令且宽带未测满 `180 s`，`M13-2/3` 中 Mi 10 均停在 `rf_effective=true, used=0`）；同时 UB482 的 `#OBSVMA` 只统计了最大星数、未提取伪距/多普勒/载波相位/周跳与真值对表，且 `#BESTVELA` 速度日志尚未接入评分。

### `M16-1` · `gnsscope/` 升级 `1.3.0` 与 `phone_sidecar.py` 扩展（P1 · `NO_TX` 编码 + ADB 安装）

- **目标文件**：`gnsscope/app/src/main/java/io/github/addxemmm/gnsscope/{MainActivity.java,GnssCaptureService.java}`、`gnsscope/app/build.gradle`、`gnss-b210/python/{phone_sidecar.py,phone_validate.py,receiver_probe.py}`
- **技术方案**：
  1. **`CLEAR_AIDING` ADB Intent（免重启清辅助）**：在 `MainActivity` 注册 `io.github.addxemmm.gnsscope.action.CLEAR_AIDING`，调用 `LocationManager.sendExtraCommand("gps", "delete_aiding_data", null)` 并记录结构化 `logcat` / NDJSON 事件，告别每切换星座就需 `adb reboot` 耗费 60 s；
  2. **Android 原始观测量采集（`GnssMeasurementsEvent.Callback`）**：在 `MainActivity` 开关控制下将每历元关键原始测量摘要（精简结构或单独开关 `--raw-meas` 避免日志膨胀）写入 NDJSON `measurement` 行：`svid`、`constellation`、`carrier_freq_hz`、`cn0_dbhz`、`pseudorange_rate_mps`、`accumulated_delta_range_state`（含周跳/半周锁标志）、`agc_db`（小米 10 前置 AGC Level，可直接用于干扰 `M15` 感知！）；
  3. **同步修补 `phone_sidecar.py`**：补齐此前 `M13-2`/`M13-3` 暴露的 `--tag` CLI 参数（透传给 `ACTION_START`）、新增 `--clear-aiding` 与 `--full-fix-timeout`（支持 `180 s` 宽带完整定位旁路验证），补齐 `python/tests/test_phone_sidecar.py` 单测；
  4. 在本地/CI 编译签名 `GNSScope-1.3.0.apk`，通过 `adb -s e03e3272 install -r` 安装并完成自检。

### `M16-2` · UB482 `#OBSVMA` 原始观测 + `#BESTVELA` 级真值对表工具（P1 · 纯软件 `NO_TX`）

- **目标文件**：`gnss-b210/python/obs_quality.py`（新增）、`gnss-b210/python/receiver_probe.py`、`gnss-b210/python/tests/test_obs_quality.py`
- **技术方案**：
  1. 解析 UB482 ASCII `#OBSVMA`（每星伪距 `psr`、载波相位 `adr`、多普勒 `doppler`、C/N0、`locktime` 连续锁定秒数与周跳计数）及串口查询 `BESTVELA COM1 1` 三维东北天速度；
  2. 结合仿真端 `truth.csv` + 星历推算接收机→卫星真值几何距离与距离变化率，计算**双差/消钟差后的伪距残差 RMS（目标 `< 1.0 m`）**、**多普勒/伪距率残差 RMS（目标 `< 0.1 m/s`）** 及全段周跳次数；
  3. 支持离线 `--replay` 对 `M13-3` 留存 `.nmea` + `truth.csv` 先行验证并覆盖完备 mock 单元测试。

### `M16-3` · 全双机同步深度验证 & 安全传导位置牵引对照（P1 · 用户授权屏蔽箱真发）

- **前提**：`M14-3` + `M16-1` + `M16-2` 就绪。
- **实施与 PASS 门禁**：
  1. **Mi 10 `GNSScope 1.3.0` `CLEAR_AIDING` + 宽带 `180 s` 完整定位突破**：在 `Multi Wideband (B1I+L1+E1)` 静态与动态场景下，不再止步于 60 s `rf_effective=true`，要求 Mi 10 实际完成星历解码、给出 `3D Fix`、匹配 `truth.csv` 达标并与 UB482 同期 `dual_rx_report.py` 产出双机对照（含 Mi 10 AGC + 多普勒 vs UB482 `#OBSVMA` 残差）；
  2. **`Multi L1 (GPS+GAL)` / 东京 `Multi L1 (GPS+GAL+QZSS)` 双机高精对照**：验证 `GnssMeasurement` 下 `L1+E1` / `L1+E1+QZSS` 的多频/多系统载波与多普勒一致性；
  3. **屏蔽箱安全位置牵引/渐进漂移测试**：在仅影响屏蔽箱内被测件的安全前提下，从真值轨迹平稳注入可控速度/位置斜坡漂移，比对测量级 UB482 与消费级 Mi 10 的卡尔曼平滑告警、周跳与航迹偏离响应特性。

---

## 5. Wave 17 (`M17`) & `M6` · Web 双机台架工作台与自动化回归套件

### `M17-1` · 后端/Web 物理损伤参数化与双机三曲线对比面板（P2 · 纯软件 `NO_TX`）

- **目标文件**：`backend/app/{api/quick.py,api/bench.py,services/quick.py}`、`web/src/{components/,pages/Storage.tsx,pages/Console.tsx}`、`docs/handbook/{OPS_STORAGE_API,ARCHITECTURE}.md`
- **技术方案**：
  1. 后端 `/api/v1/quick/start` 与预设系统支持安全透传 `iono_model`、`tropo_model`、`elev_cn0_model`、`mask_sectors`、`multipath`、`jammer`；新增 `/api/v1/bench/dual-rx` 聚合展示最近双机评分结果；
  2. Web 前端 Console 增「信道与损伤」可折叠高级卡片（默认全 `off` 不影响日常一键发射），`Storage` / `Runs` 复用 `TruthSpark` 扩展为支持 **Truth（绿）/ UB482（蓝）/ Mi 10（橙）三曲线同框轨迹叠绘** 与 `underflows / P95 / C/N0` 汇总表。

### `M17-2` · 无人值守屏蔽箱回归总控脚本 `python/bench_suite.py`（P2 · 授权批量真发 + `NO_TX` 闭环）

- **目标文件**：`gnss-b210/python/bench_suite.py`、`gnss-b210/python/tests/test_bench_suite.py`、`docs/testing/VALIDATION_SOP.md`
- **技术方案**：支持 `--dry-run`（默认）与 `--execute --confirm-shielded-bench` 分级执行清单（GPS / B1I / E1 / G1 / Multi L1 / Wideband 20.46M / 损伤用例），内置每轮前 `bench_preflight` + UB482 `--cold-reset` + Mi 10 `CLEAR_AIDING` + `try/finally quick/stop + NO_TX` 强制保险、2 次失败止损及一键生成自包含 HTML/Markdown 对比报告。

### `M6` · 远期硬件扩展（P4 · 购置新硬件后按需启动）

- 购置第 2 台兼容 SDR（共时钟双 LO）后立即打通 **`L1+L5`**、**`E1+E5a`**、**`B1I+B2a`**（让 Mi 10 捕获双频 `1176.45 MHz` 副频）与 **`B1I+B3I`** / **`B1I+B2I`** / **`G1+G2`** / **`L1+L2C`** / **`E1+E5b`**（让 UB482 追踪全部副频）；购置 PocketSDR / UM980 后验收 `L1C`、`B1C`、`B2a`、`B2b` 与独立 `QZSS`，并验证 `plan.rs:768` Galileo `E1-C π` 相干增益。

---

## 6. 执行顺序总表与协同铁律

```text
Wave 14: M14-1 (Synth 2-3x 提速, NO_TX) ──▶ M14-2 (tx_engine RT, NO_TX) ──▶ M14-3 (20.46M 3A/3C + 25M 复测, 授权真发)
   │
   ▼
Wave 15: M15-1 (Klobuchar/Saastamoinen, NO_TX) ──▶ M15-2 (峡谷/多径/干扰, NO_TX) ──▶ M15-3 (UB482 vs Mi 10 损伤对照, 授权真发)
   │
   ▼
Wave 16: M16-1 (GNSScope 1.3.0 + sidecar, NO_TX/ADB) ──▶ M16-2 (UB482 #OBSVMA 残差, NO_TX) ──▶ M16-3 (全双机宽带Fix与牵引对照, 授权真发)
   │
   ▼
Wave 17: M17-1 (Web 损伤控面 + 三曲线叠绘, NO_TX) ──▶ M17-2 (bench_suite.py 自动回归, 授权批量真发) ──▶ M6 (新硬件)
```

### AGY + `omp` 标准化协同约束
1. **严格拆轮授权**：每个 `omp` 任务简报明确标注 `NO_TX` 或「仅限本次列举之用户授权屏蔽箱测试」，**禁止混在同一批简报中未授权起播**；
2. **工作区统一**：始终以 `cmd /c '...\omp.exe --cwd C:\Onedrive\Workspace\addx\GNSS --model opencode-go-plana/deepseek-v4.1-flash --thinking high --auto-approve -p "..." < NUL'` 调度，`omp` 会话统一归档至 `~/.omp/agent/sessions/--C--Onedrive-Workspace-addx-GNSS--/`，`omp` 负责改码/编译/采证/写 `out/omp/` 报告（禁止 `omp` `commit/push`）；
3. **2 次失败止损 & 文档同步铁律**：同一根因连败 2 次立即停发留档；每收口一张卡片必须按 `docs/AGENT_GUIDE.md` 同步手册、`EVIDENCE_LOG.md`、`BACKLOG.md`、`status.json`、`render_progress.py --check`、本地 `AGENTS.md` 并推通 `origin main` + `deploy main`。
