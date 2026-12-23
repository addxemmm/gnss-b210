# 实测与验证证据档案 (`EVIDENCE_LOG.md`)

> 本文件仅记录**已实测、可追溯的原始数据与故障根因**，不重复存放待办计划表（总表与计划见 [`../tracking/PROGRESS_TABLE.md`](../tracking/PROGRESS_TABLE.md) 与 [`../tracking/BACKLOG.md`](../tracking/BACKLOG.md)）。

---

## -0.08 2026-12-18 Wave 20 屏蔽箱双机物理损伤与 C² 牵引实测（`M15-3A/B/C` + `W20-4`，PARTIAL）

> **边界与安全核验**：开测前 `python python/bench_preflight.py` **9/9 OK**，服务端 `/api/v1/bench/preflight` `ok: true`；4 轮授权屏蔽箱真发全部 `underflows=0 / source_stalls=0`、收尾确认 `NO_TX`、`/dev/shm/w20_spoof` 已清理，FPGA MD5 恒为 `f8a3511c7a2a5d13ed07a494b49c874e`。UB482 定量数据 4/4 完整，Mi 10 (`GNSScope 1.3.1`) 全 4 轮无 Fix / 0 `measurement` 历元，故综合定级 **PARTIAL**。原始报告位于本地 `out/omp/w20_rf_bench_report.md`（不入库）。

### -0.08.1 4 轮实测总表

| 轮次 | 配置 | UB482 关键结果 | Mi 10 (`e03e3272` · `GNSScope 1.3.1`) | 判定 |
|---|---|---|---|---|
| **Run 1 · `M15-3A`** 大气 A/B | `Multi L1`、`5 Msps`、`gain=85`、`120 s`、`off/off` vs `klobuchar/saastamoinen` | 两臂均 `uf=0`；`final 3D` **`15.48 m` vs `15.60 m` PASS**（`Up −14.88 → +15.41 m`）；`#BESTVELA` `v_h RMS = 0.014 m/s` PASS；`#OBSVMA` truth-geom 伪距 **`0.236 → 0.154 m` PASS**，多普勒 `0.031 / 0.033 m/s` PASS | C/N0 中位 `44.8 dB-Hz`、max `47.8/45.9`，`fix=0 / used=0 / meas=0`；单文件 `adb pull` **`0.066 s`**（422 KB） | 🟡 UB482 PASS / Mi 10 阻塞 |
| **Run 2 · `M15-3B`** 城市峡谷 | `hemisphere` + `mask_sectors=["330:30:40","150:210:40"]`、`120 s` | `uf=0`；平均 C/N0 滚降 **`−2.66 dB`**（`43.01 → 40.35 dB-Hz`）；`final 3D` **`6.42 m` PASS**；truth-geom 伪距 `1.089 m`（略超 `1.0 m` 门禁）；扇区仅遮蔽未被 UB482 跟踪的 GAL `E7`（GPS `masked_ms=0`） | C/N0 中位 `43.0`（`−1.8 dB`），`fix=0 / meas=0` | 🟡 C/N0 滚降已现 / 扇区未击中 GPS |
| **Run 3 · `M15-3C`** 两级带限干扰 | `band:0:12:85:110`、`band:0:22:135:160`、`220 s` | `uf=0`；`+12 dB` C/N0 **`−1.76 dB`**、`+22 dB` **`−7.37 dB`**（min `33.45`）且出窗立即恢复；**192/192 历元零丢锁**（`reacq=0.0 s`）；truth-geom 伪距 **`0.348 m` PASS**、多普勒 `0.073 m/s` PASS、`#BESTVELA 0.027 m/s` | C/N0 相位对齐下降 **`−2.61 / −8.08 dB`** 并恢复，`fix=0 / meas=0`（`agc_db` 不可测） | 🟡 干扰衰减验证 / 需更高 JSR 压失锁 |
| **Run 4 · `W20-4`** C² 平滑牵引 | `--spoof-ramp 75:45:120:0:0`、`5 Msps`、`gain=85`、`180 s` | `uf=0`、`startup_timeouts=4`；**152/152 GGA 连续不断锁**；末点 **`E +121.98 / N −0.23 / U −6.06 m`**（真值 `+120 m`），东向 RMS **`1.91 m`**，峰值地速 **`4.999 m/s`**（真值 `5.0 m/s`），`#BESTVELA v_h RMS = 0.010 m/s` PASS | C/N0 中位 `45.0`、max `46.3`，`fix=0 / used=0 / meas=0` | 🟡 UB482 完美跟踪 / Mi 10 阻塞 |

### -0.08.2 待排查问题

1. **Mi 10 `GNSScope 1.3.1` 零 Fix / 零测量历元**：logcat 显示 `GNSS measurements capability=1` 且 `MEASURE status=1`，但全程无 `MEASURE event`/`MEASURE_RAW`，观察卫星 `eph=false`（`alm=true`）；对比 2026-12-04 `1.3.0` 曾正常采出 `131` 历元与 `agc=-15.77 dB`，需排查 `1.3.1` 安装/HAL 缓存状态或重启复测。
2. **`obs_quality.py --rinex` 跨周回绕伪影**：星历库 `nav.rnx` 为 GPS 周 `2446`，实时仿真重对齐至周 `2449`，`_wrap_tk` 仅回绕 1 周导致 `--rinex` 几何残差失真（1.1–2.6 km）；同期 `--truth` 几何残差均正常亚米级 PASS（`0.154–0.348 m`）。

---

## -0.07 2026-12-18 Wave 16 `M16-3A/3B` 屏蔽箱双机实测与 Wave 18 残差修复/架构瘦身

### -0.07.1 `M16-3A`：宽带 `20.46 Msps`（`B1I+L1+E1`）双机同步全 Fix + 原始测量/AGC + 消钟差伪距残差

> **采集与复算边界**：2026-12-04 于北京静态场景 `(39.9042, 116.4074, 50)`、`gain=89.75 dB`、`loop=true` 由 `p5-rf-m15-3-m16-3` 采集 200 s 双机数据（`NO_TX` 收尾、`uf=0 / stalls=0`、`rate=20.274 Msps`）；2026-12-18 由 `w18-obs-dualrx`（`t30`）修复 `obs_quality.py` RINEX 3.05 定列解析、星钟（`af0/af1/af2/rel/TGD`）+ 分星座 ISB 联合最小二乘扣除与配对衍生 `L2P` 抑制后零射频重算。

| 接收端 | 关键实测指标 | 结果 |
|---|---|---|
| **Xiaomi Mi 10 (`GNSScope 1.3.0`)** | `clear_aiding=true` / `raw_meas=true`，冷启动 **`fix_wait_s = 36.3 s`** 即获 **3D Fix (`fix_max=3`)**；`used=19/27`（首试 `26/28`）、全解三大星历（`BDS 6/9 · GPS 9/11 · GAL 8/8`）；`C/N0` 中位 `43.9` / 最大 `47.9 dB-Hz`；`measurement_epochs=131`、**`agc_median_db = −15.77 dB`**（`−21.04 ~ −12.57 dB`）、`cycle_slip=0` | ✅ **历史性突破（宽带全 3D Fix + 原始观测/AGC）** |
| **Unicore UB482 (`COM5`)** | `used=20/22`、`OBSVMA_max=22`、`3D 误差 2.59 m`（`E +1.67 / N −0.19 / U −1.97 m`）、`#BESTVELA` **`v_h_rms = 0.018 m/s` / `v_3d_rms = 0.032 m/s`** | ✅ **PASS** |
| **UB482 `#OBSVMA` 残差（修复复算 `m16_3a`）** | 3,862 条观测（`BDS B1I 1634` / `GAL E1C 57` / `GPS L1 C/A 1983`，**零 `GPS L2P` 误判**）；`satellite_clock_removed=true`；消钟差与 ISB 后 **`psr_rms_m = 0.310 m`**（BDS `0.310 m` / GAL `0.300 m` / GPS `0.311 m`，BDS–GPS ISB ≈ `299,797 m`）；多普勒残差 **`doppler_rms_mps = 0.0290 m/s`** | ✅ **远超 `< 1.0 m` / `< 0.1 m/s` 门禁** |

### -0.07.2 `M16-3B`：屏蔽箱动态牵引双机实测与 `/bench/dual-rx` 真实上线

- **场景**：`Multi L1 (GPS+GAL)`、`5.0 Msps`、`gain=85 dB`、静置 `90 s` + `10 m/s` 东北向平滑牵引（位移 `1308.45 m`、`m16_3b_live_20261204_093122_b2a84a`、`uf=0 / stalls=0`）：
  - **UB482**：实测 `#BESTVELA` 地速 **`10.025 m/s`**、`used=10/10`、`P50 = 3.108 m` / **`P95 = 3.393 m`** / 消钟差伪距 **`0.284 m`** / 多普勒 **`0.0280 m/s`**；
  - **Mi 10**：`fix_max=3`、`used=15/17`、`fix_wait=36.3 s`、`measurement_epochs=130`、`agc_median_db=−15.99 dB`、动态 **`P95 = 8.469 m`**；
  - **在线联调**：已将 `dual_rx_latest.json` 上传至服务器 `/home/emba/workspace/gnss/runs/dual_rx_latest.json`，`GET /api/v1/bench/dual-rx` 返回 `available=true`（Truth `200` 点 / UB482 `196` 点 / Mi 10 `170` 点）。

### -0.07.3 Wave 18 工程瘦身、模块化重构与硬件探针加固证据（4 路并行 `t30–t33`）

- **Web 瘦身（`w18-web-slim`）**：移除 `echarts` 改为原生 SVG 交互 `SpeedChart`，`dist/assets` 总产物体积 **`2.71 MB → 1.68 MB`（`−38.0% / −1,029,814 B`）**；拆分 `api.ts`（983 → 1 行 + 8 子模块）与 `Jobs.tsx`（876 → 322 行 + 5 子组件）；Vitest **98 passed**、0 TS 错误。
- **Rust 模块化（`w18-rust-modular`）**：拆解 `plan.rs`（3,480 行 → `plan/` 8 文件）与 `lib.rs`（3,168 → 688 行 + `config/manifest/tests`），新增 `bench_wideband_throughput`（`293.40 Msps / 14.34×` 实时）；`cargo test` **312 passed**、0 警告，Multi Wideband 163.68 MB `rf.iq` 与 `HEAD` SHA-256 `cb935166d1e83216866e738c544339578ca9600e8a2b53754d8b54c991414cee` **100% 逐位一致**。
- **后端 & 旁路（`w18-backend-sidecar`）**：拆分 `quick.py`（1,650 → 509 行 + 5 模块，68/68 旧符号兼容）、Backend **321 passed** 且 `ruff` 0 警告；`health.py` 加固为 sysfs 优先识别未初始化 B210 `5000M`；`phone_sidecar.py` 改为单会话按需 `adb pull`（`~20 s → <1 s`，17 passed）。

---

## -0.06 2026-12-04 Wave 14 `M14-3` Round 2（RT 退化定位与 Phase 1 加固）& Wave 15 `M15-1` 离线 GNSS-SDR 收敛验证（`NO_TX`）

### -0.06.1 `M14-3` Round 2：`gnss-web` 真正开启 `RTPRIO=99` 后的对照结论

> **背景**：管理员重装 unit 后先由 `m14-3-rf`（`t1g`）的早期 RT 门禁捕获“未重启旧 PID `1444319`”（`/proc/1444319` 仍 `RT=0`）并安全中止；经 `./scripts/gnssctl.sh restart` 验证新进程 **`MainPID=1560716`**（`Max realtime priority=99`、`CapEff=CapAmb=0000000000800000`）后重跑 `14-3A/B` Round 2，全程收尾核验 `NO_TX` / `NO_SIM`、`/dev/shm 1.2 MB`、FPGA MD5 未变。

| 指标 | `14-3A R1` (无 RT) | **`14-3A R2` (`RTPRIO=99`)** | `14-3B R1` (无 RT) | **`14-3B R2` (`RTPRIO=99`)** |
|---|---|---|---|---|
| `tx.log` `thread:` | unavailable | **`realtime priority enabled`** | unavailable | **`realtime priority enabled`** |
| `underflows` | 19 | **23** | 2 | **24** |
| UB482 有效定位历元 | 49 | **9**（仅开头 8 s） | **785**（全程） | **38**（仅开头 37 s） |
| Mi 10 `used_max` | 0 | 0 | **5** (`fix=3`) | **0** |

- **根因机制与 2 次止损收口**：两轮均连续因同机制 `underflows` 触发 2 次止损。代码/环境对照证明：**仅对同步 `src.read()`/`send()` 发送线程开最高优先级 `SCHED_FIFO(99)` 且共绑 `0–3` 核时，会抢占 UHD libusb 普通优先级异步线程**，反而破坏连续流发送。据此已在 Phase 1 完成 3 项加固：
  1. `gnss-tx` 默认普通优先级、新增 `--realtime`（请求温和 `0.5F`）可选项，`M14-2` 启动窗分离保留（CTest 4/4 PASS、0 警告）；
  2. `deploy/install.sh` 改 `systemctl enable` + `systemctl restart`；
  3. `python/bench_preflight.py` 新增 **`usb3_5000m`** 硬阻断项（防 B210 掉 `480M`）。

### -0.06.2 `M15-1`：Klobuchar 电离层 + Saastamoinen 对流层 GNSS-SDR 120 s 离线 A/B（`NO_TX`）

> **边界与环境**：`m15-1-atmo`（`t1j`）先在 Windows 本地实现 `atmo.rs` / `plan.rs` / `gnss-cli` 并通过 300 项单测，随后于 `gnss-b210` 隔离 `/tmp/m15_1_verify` 编译并运行 4 组 120 s 离线 `validate_iq.sh`（`eph_c939aa0ca2`, `2026-11-27T03:00:00Z`, 北京 `(39.9042, 116.4074, 50)`, `PVT.iono_model=Broadcast`, `PVT.tropo_model=Saastamoinen`）；Linux 侧 `cargo test --workspace` **`300 passed`**（26 + 202 + 72）。

| Arm | 模型组合 | 链路 / 采样率 | `manifest.atmosphere` / `truth.csv` | C/N0 中位 | 末次 E / N / U / 3D (m) | 末 10% 中位 U / 3D (m) | 判定 |
|---|---|---|---|---:|---:|---:|---|
| **A1** | `--iono off --tropo off` | `GPS_L1CA` (2.5M) | `off` / `0.0, 0.0` | 44.3 | +1.45 / +0.56 / −8.80 / **8.94** | −10.48 / **10.59** | PASS |
| **B1** | `klobuchar + saastamoinen` | `GPS_L1CA` (2.5M) | daytime α/β / `3.4,2.7 → 7.5,7.8` | 44.3 | +1.80 / −0.22 / +3.65 / **4.07** | −0.53 / **1.57 (`−85.2%`)** | **PASS** |
| **A2** | `--iono off --tropo off` | `GAL_E1` (5.0M) | `off` / `0.0, 0.0` | 39.5 | −1.20 / −5.00 / −9.19 / **10.53** | −10.56 / **10.66** | PASS |
| **B2** | `klobuchar + saastamoinen` | `GAL_E1` (5.0M) | daytime α/β / `3.3,2.7 → 10.9,17.7` | 39.6 | −5.47 / +0.67 / +3.61 / **6.59** | −0.29 / **0.63 (`−94.1%`)** | **PASS** |

- **解开历史 `E −34.2 m` 谜团**：`scripts/validate_iq.sh` 此前从 GNSS-SDR **INFO 日志**取值，而 INFO 对经度只打印 3 位小数（`116.407` vs 真值 `116.4074`，在 39.9°N 固定量化出 **−34.2 m** 假东向偏差）。按控制台 6 位小数 PVT 历元重算，开启 `Klobuchar + Saastamoinen` 后高程方向 −10.5 m 偏差被消除至 **`−0.53 m`（GPS）/ `−0.29 m`（Galileo）**，末 10% 中位 3D 收敛至 **`1.57 m` / `0.63 m`**（远低于 `≤ 10 m` 门禁）。

---

## -0.05 2026-12-04 Wave 14 · M14-3 Round 1 屏蔽箱宽带复测与 25 Msps 持续流突破（14-3C 333.6 s `uf=0` · 14-3A/B 暴露 `LimitRTPRIO=0` 阻断）

> **调度与边界**：Antigravity 通过 `herdr-omp-dispatch`（交互式 `omp` 终端，batch `20261204-120300-2ddb6a` / `m14-3-rf` / `t1g`）在用户授权屏蔽环境下执行 `14-3A/B/C`；开测前 B210 已恢复 USB 3.0 **`5000M`**（`Bus 002.Port 004`）且 `bench_preflight.py` **8/8 OK**；统一使用 `Multi Wideband (BDS+GPS+GAL)`、`freq=1568.259 MHz`、`gain=89.75 dB`、`atten_db=0`、`stream_storage=shm`、三轮均 `startup_timeouts=2`、稳态 `send_timeouts=0`、`source_stalls=0`、`async_errors=0`。收尾停发核验 `NO_TX` / `NO_SIM`、`/dev/shm` `1.2 MB`、FPGA MD5 `f8a3511c7a2a5d13ed07a494b49c874e`。

### -0.05.1 实测总表（14-3A / 14-3B / 14-3C）

| 测试 | 运行 / 会话 | 发射时长与生成速率 | 稳定性统计 (`tx.log`) | UB482 真值评分 | Mi 10 旁路 (`60 s`) | 综合判定 |
|---|---|---|---|---|---|---|
| **14-3A** `20.46M` 动态 + `210:230` 遮挡 + `200 m` 爬坡 | `live_20261204_040449_8e206b` (`s_040449`) | `481.24 s` (18 块)，前两块 `9.62 / 9.82 s` (**`3.1×`**) | **`uf=19`**（集中在 `t=98–119 s`，后 361 s 为 0），`stalls=0`，稳态 `send_timeouts=0`，`startup_timeouts=2` | `matched=49 (<200)`、`0.0 m (<800)`、`P95_h 2.81 m`、`3D 14.27 m`、`reacq=196.00 s (>15 s)`、`OBSVMA_max=19`；早发欠载失锁掩盖遮挡窗 | `rf_effective=true`，C/N0 `42.2/48.0`，`used=0` | ⛔ **FAIL** |
| **14-3B** `20.46M` `900 s` / 30+ 块 `shm` 长稳 | `live_20261204_041408_8633f3` (`s_041408`) | `1005.97 s` (**36 块**)，前两块 `9.63 / 9.82 s` | **`uf=2`**（`t=296 s`、`940 s`，较 M13-3 `uf=5` 下降），`stalls=0`，`send_timeouts=0`，`async=0` | ✅ **全项 PASS**：`matched=785`、`20189.5 m`、`P50/P95_h 1.14/3.23 m`、`3D 13.89 m`、`Up 13.51 m`、`RMSE 0.102 m/s`、`OBSVMA_max=21`（无 M13-3 `118 s` 中断） | `rf_effective=true`，C/N0 `43.5/47.5`，**`used_max=5 / fix=3`** | 🟡 **精度与连续性 PASS / `uf==0` FAIL** |
| **14-3C** `25 Msps / MCR 50 MHz` 静态持续流转正 | `live_20261204_043146_a155b4` (`s_043146`) | `333.63 s` (13 块)，前两块 `11.23 / 11.62 s` (**`2.6×`**) | ✅ **`uf=0`**、`stalls=0`、`send_timeouts=0`、`startup_timeouts=2`、`rate=25.000 Msps`、`MCR=50.000 MHz`、`shm` | ✅ `215` 历元、**`used=13` (`≥12`)**、静态 **3D `1.5 m`**、truth `P95_h 1.86 m`、`3D 12.79 m`、`RMSE 0.011 m/s`；⚠️ `OBSVMA_max=14`（任务书目标 `≥16`） | `rf_effective=true`，C/N0 `42.3/48.3`，**`used_max=6 / fix=3`** | ✅ **25 Msps 稳定性与速率转正 PASS**（`OBSVMA_max=14` 记 **PARTIAL**） |

### -0.05.2 决定性根因定位与部署修复

- **UHD 实时线程权限未能生效**：三轮 `tx.log` 第 47 行均输出 `thread:   realtime priority unavailable (normal priority)` 并伴随 UHD `Unable to set the thread priority ... OSError: error in pthread_setschedparam`。
- **服务端检查证据**：`systemctl show gnss-web.service` 实测 `LimitRTPRIO=0`、`AmbientCapabilities=` 为空（`CapabilityBoundingSet` 含 `cap_sys_nice`，但 `uvicorn` 子进程无法有效提权）。
- **验证结论**：**(a)** `M14-1` Rust 提速完全成立（20.46M `9.62–9.82 s` / 25M `11.23–11.62 s`，`2.6–3.1×` 实时；稳态 ~30 s 间隔为 `/dev/shm` 播放节奏限速）；**(b)** `M14-2` 启动窗分离完全生效（三轮均为 `startup_timeouts=2`、稳态 `send_timeouts=0`）；**(c)** `deploy/systemd/gnss-web.service` 已补充 `LimitRTPRIO=99` 与 `AmbientCapabilities=CAP_SYS_NICE`，待服务器执行 `sudo bash deploy/install.sh` 后重跑 `14-3A/3B` 完成 Wave 14 `uf==0` 收口。

---

## -0.04 2026-12-04 Wave 14 · M14-1 `gnss-synth` 2.3–2.7× 提速基准与 GNSS-SDR 离线回归（NO_TX）

> **调度与边界**：Antigravity 调度 `omp`（`opencode-go-plana/deepseek-v4.1-flash`）改动 `crates/gnss-synth/src/{rng.rs,synth.rs,plan.rs,lib.rs}` 并于服务器 `/tmp/m14_1_bench/` 隔离构建评测（24 核 i7-13700F，`taskset -c 4-23`，27 通道宽带，`--duration 30`）；全程 `NO_TX`、未改 `/home/emba/workspace/gnss/app`、结束清理 `/tmp/m14_1_bench`，FPGA MD5 `f8a3511c7a2a5d13ed07a494b49c874e`。

### -0.04.1 30 s 宽带生成吞吐对比与字节一致性

| 场景 | 基线（s） | 新版（s） | 加速比 | 门禁目标 |
|---|---:|---:|---:|---|
| 磁盘 `20.46 Msps` | 25.39 / 23.24 / 23.15（中位 `23.24`） | **`9.30 / 9.29`** | **2.5×** | `≤ 15 s` ✅ |
| `/dev/shm --reuse-out 20.46 Msps`（12 workers） | 26.53 / 26.47（中位 `26.50`） | **`11.14 / 11.07`** | **2.4×** | `≤ 15 s` ✅ |
| 磁盘 `25.00 Msps` | 28.46 / 29.60 / 26.86（中位 `28.46`） | 10.67 / 10.68 / 10.68 / 11.62（中位 **`10.68`**） | **2.7×** | `≤ 20 s` ✅ |
| `/dev/shm --reuse-out 25.00 Msps`（12 workers） | 30.35 / 32.15（中位 `31.25`） | **`13.52 / 13.49`** | **2.3×** | `≤ 20 s` ✅ |

- **确定性与 AGC 逐位不变**：固定起点下磁盘与 `/dev/shm` 重复输出 SHA-256 前缀完全一致（`20.46M`: `165b371f79b2e40b`；`25M`: `91c95917467e704c`），且「仅改 `rng/synth`」与「补充 `plan.rs` 并行几何」前后 SHA 完全一致；`scale/noise/signal/clipped` 与基线逐位一致（`20.46M`: `2939.297016 / 2939.297 / 600.444 / 0`；`25M`: `2950.047039 / 2950.047 / 545.181 / 0`）。
- **单测与静态门禁**：`cargo fmt --check` / `cargo clippy --all-targets -- -D warnings` 全绿，`cargo test --workspace` **`281 passed`**（24 + 191 + 66，+3 新增：`gaussian_tail_fraction`、`subcarrier_tables_match_continuous_signs`、`parallel_geometry_matches_serial`）。

### -0.04.2 GNSS-SDR 120 s 离线回归（优化后 `gnss-sim`）

| 链路 | 采样率 | `clipped` | C/N0 中位 (dB-Hz) | 末次 3D 误差 | 结果 |
|---|---|---:|---:|---:|---|
| `GPS_L1CA` | `2.5 Msps` | `0` | 47.0 | 7.6 m | **PASS** |
| `BDS_B1I` | `4.092 Msps` | `0` | 39.1 | 44.9 m | **PASS** |
| `GAL_E1` | `5.0 Msps` | `0` | 41.4 | 35.4 m | **PASS** |
| `GAL_E1` | `20.46 Msps` | `0` | 40.5 | 34.8 m | **PASS** |
| `BDS_B3I` | `20.46 Msps` | `0` | 42.1 | 35.7 m | **PASS** |

---

## -0.03 2026-12-03 Wave 13 · M13-3 宽带 20.46 Msps 复合压力验收（3B PASS · 3A/3C 精度 PASS / 欠载 PARTIAL）

> **边界与调度**：Antigravity 调度 `omp`（`opencode-go-plana/deepseek-v4.1-flash`）在用户授权屏蔽环境执行（`bench_preflight.py` 8/8 OK）；参数统一为 `Multi Wideband (BDS+GPS+GAL)`、`fs=20.46 Msps / MCR 40.920000 MHz`、`gain=89.75 dB`、`stream_storage=shm`、`async_errors=0`、`source_stalls=0`（三轮均出现 `send_timeouts=2`，30 s 块生成中位耗时 **`29.25–29.83 s`（`97.5–99.4%` 实时）**）。每轮停发后均确认 `NO_TX`，FPGA MD5 `f8a3511c7a2a5d13ed07a494b49c874e`。

| 测试 | 运行 / 会话 | 发射时长与稳定性 | UB482 `--replay` 真值评分与观察 | Mi 10 旁路 (`60 s`) | 综合判定 |
|---|---|---|---|---|---|
| **3A** 动态 + `210:230` 遮挡 + `200 m` 爬坡 | `live_20261203_081431_22b43e` (`s_081431`) | `431.06 s` (15 块, 29.83 s/块), **`uf=1`** (`t≈72.01 s`), `stalls=0`, `shm` | ✅ `matched=225`, `1129.75 m`, **`P95_h 3.85 m`**, **`3D 19.19 m`**, **`Up 18.70 m`**, `RMSE 0.159 m/s`, `ephem GPS12/BDS12/GAL13`; ⚠️ `t≈70 s` 受 `uf=1` 早发失锁至 `234 s`（窗后 `reacq 4.00 s` 未纯隔离遮挡） | `rf_effective=true`, C/N0 `42.8 / max 46.6`, `used=0` | 🟡 **精度 PASS / 稳态 FAIL (`uf=1`)** |
| **3B** 动态在线调增益 `89.75→75→85 dB` | `live_20261203_082321_3236cf` (`s_082320`) | `289.04 s` (10 块, 29.64 s/块), **`uf=0`**, `stalls=0`, `shm` | ✅ `matched=253`, `1111.89 m`, **`P95_h 2.83 m`**, **`3D 16.67 m`**, `RMSE 0.205 m/s`, `ephem GPS12/BDS12/GAL13`, **全程 0 失锁**；`tx_sent 115.0/174.0 s` 两次 `/quick/gain` HTTP 200 + `[control]` + `tx_audit.ndjson` 齐全 | — | ✅ **PASS** |
| **3C** `900 s` / 30 块 `/dev/shm` 复用长稳 | `live_20261203_082910_43e35a` (`s_082909`) | `961.19 s` (**33 块**, `--reuse-out` 34 次, 29.25 s/块, `9.14 GiB`), **`uf=5`** (`419–420 s` `20.043 Msps` `uf=3→4`; `940 s` `uf=5`), `stalls=0`, `shm` | ✅ `matched=789`, **`20189.5 m`**, **`P95_h 6.18 m`**, **`3D 17.41 m`**, `Up 16.21 m`, **`RMSE 0.099 m/s`**, `ephem GPS12/BDS12/GAL13`; ⚠️ `385→503 s` 中断 118 s 与 `uf=3→4` 时段重合 | `rf_effective=true`, C/N0 `44.1 / max 46.6`, `used=0` | 🟡 **精度与复用 PASS / 稳态 FAIL (`uf=5`)** |

- **根因与 2 次止损结论**：`stream_storage=shm` 与 `source_stalls=0` 排除存储回落与环形队列断供，证实 **3B 289 s 动态在线调增益闭环 PASS**；但 20.46 Msps 宽带合成单块耗时达 `29.25–29.83 s`（仅余 `<2.5%` CPU/USB3 调度裕量），在 `>300 s` 复合场景触发主机/USB 侧短时 `uf=1/5` 并引发 UB482 ~2 分钟失锁重捕。按“同机制 2 次失败止损”原则如实定级 **`M13-3 PARTIAL`**，留待 Wave 14 做 `gnss-sim` SIMD/核隔离提速与 UHD RT 调度优化。

---

## -0.02 2026-12-03 Wave 13 · M13-2 Phase 1（ZERO RF）：Galileo E1-C `0.0` vs `π` A/B 与 GNAV 历书评估

> **边界与调度**：Antigravity 调度 `oh-my-pi`（`omp` · `opencode-go-plana/deepseek-v4.1-flash`）在服务器 `/tmp/m13_2_e1c_ab/` 执行只读离线实验；全程 **`NO_TX`**，`/home/emba/workspace/gnss/app` 原样未改（`plan.rs` SHA-256 `1ae0fbb3...b9a4` 前后一致），临时实验区结束后已全删，FPGA MD5 `f8a3511c7a2a5d13ed07a494b49c874e`。

### -0.02.1 Galileo E1-C `carrier_phase_offset` `0.0` vs `π` 离线 A/B

- **输入与变体**：RINEX `eph_c939aa0ca2/nav.rnx` + `--retime`、`2026-12-03T08:30:00Z`、北京 `(39.9042, 116.4074, 50)`、120 s（11 颗 Galileo + 9 颗 GPS = 20 星 / 31 分量）。变体仅改 `crates/gnss-synth/src/plan.rs:768` 为 `std::f64::consts::PI`（`var gnss-sim` SHA-256 `d8fddc07...f9954a` vs 基线 `a6587ae7...07e4`）。
- **波形级差分证明（`t=5.0 s` 起 `0.2 s`）**：`2.5 / 5.0 / 20.46 Msps` 三档 `RMS(base - π)` 实测 **`1999.2 / 1490.8 / 770.1`**，与理论 `2·A·√11`（`1999.5 / 1491.2 / 770.6`）偏差 **`<0.1%`**（单星对照 E25 为 `670.6` vs `670.6`），证实仅 11 颗 E1-C 导频反相，E1-B 数据、时钟与噪声未动。
- **GNSS-SDR 6/6 PASS 对比（`GAL_E1`，`Channel.signal=1B`，8 通道）**：

| 档位 | 臂 | 捕获/跟踪数 | 逐星 C/N0 中位 (dB-Hz) | 首定位 (UTC) | PVT 行数 | 末次 3D (m) | 末 10% 中位 3D (m) | 结果 |
|---|---|---|---|---|---|---:|---:|---|
| `2.5 Msps` (BOC(1,1)) | `0.0` / `π` | 10/10 vs 8/8 | 40.5 / 37.9（同星差 ≤0.4 dB） | 08:30:47.980 / .960 | 3707 / 3708 | 37.6 / 34.3 | 36.3 / 35.2 | **PASS** |
| `5.0 Msps` (BOC(1,1)) | `0.0` / `π` | 10/10 vs 8/8 | 39.8 / 38.0（仅 E36 差 0.6 dB） | 08:30:47.700 / .960 | 3628 / 3707 | 39.2 / 36.0 | 36.2 / 35.5 | **PASS** |
| `20.46 Msps` (CBOC(6,1)) | `0.0` / `π` | 8/8 vs 8/8 | 38.3 / 38.2（同星差 ≤0.4 dB） | 08:30:47.960 / .960 | 3708 / 3706 | 36.4 / 44.8 | 34.6 / 34.8 | **PASS** |

- **结论与决策**：六轮均呈现同一 RTKLIB 电离层/对流层改正与生成无延迟差导致的固定水平偏置（`E -34.2 m`），离线等价、无回归亦无额外增益；按“离线 + UB482 双证据”合入门槛，**本轮暂保留 `0.0`**，待用户授权真发窗口补跑 1 轮 `5.0 Msps` 静态 UB482 A/B 后终决。

### -0.02.2 GLONASS `gnav.rs` 字 6–15 历书实现评估

- **ICD 5.1（Table 4.1 / 4.9 / 4.11）核对结论**：`gnav.rs` 的 `put()` 位序映射（`code_pos = 86 - icd_bit`）正确，串 1–5 现有字段无误；字 6–15 当前仅写串号（其余全 0），广播语义为 `nA=0`（非法槽号）且 `C=0`（不可用），属**“结构合法（Hamming 通过）、语义为空、合规接收机应忽略”**，解释了 UB482 / Mi 10 / GNSS-SDR 在全零历书下全 PASS。
- **实现成本 vs 收益**：需引入 PZ-90 状态矢量 → 交点根数（`tλ/λ/Δi/ΔT/ΔṪ/ε/ω`）、16 字段量化打包、帧号感知（`build_string` 需扩帧号与缓存键），约 `250–400 LOC / 8–12 测试 / 中风险`，且无现成独立历书解码器可侧证；收益仅限无辅助冷启动搜星顺序，对当前静态/动态/900 s/TTFF 58.8 s 验收收益为 0。**建议 Wave 13 不实现字 6–15 历书填充**（可在后续代码波次加 1 条回归测试固化 `nA=0 && C=0` + Hamming）。

### -0.02.3 25 Msps / MCR 50 MHz 宽带三星座极限摸底（真发，`gain=89.75 dB`）

- **硬件与流式链路验证**：`tx.log` 确认 **`MCR = 50.000000 MHz`** 实测生效，`/dev/shm` 空闲 `15.55 GB` 满足 `13.7 GB` 预算（`stream_storage = shm`），USB3 与 `async_errors=0` 均正常。
- **两轮流式真发实测**：
  - **运行 1 (`runs/live_20261203_065050_58b872`)**：生成 7 块、发射 `203.5 s` 信号（墙钟 `205.504 s`），**`uf=0` / `source_stalls=0`**（处于 `LIVE_MAX_AHEAD=3` 约 90 s 预读缓冲保护窗内；该轮 UB482 未执行 `--cold-reset` 导致 `OBSVMA_max=0`）。
  - **运行 2 (`runs/live_20261203_065628_956803`)**：发射 `282.1 s` 信号（墙钟 `291.420 s`），约 `250 s` 后预读缓冲耗尽，**`uf=6` / `source_stalls=5 (max 1.646 s)`**、平均速率 `24.204 Msps`。
- **吞吐瓶颈定位与接收机验收**：
  - 环内每 30 s 块生成周期 **`30.82–31.63 s`**；独立无并发复测 `gnss-sim` 30 s 宽带合成耗时 **`30.936 s`（`96.9%` 实时、`846%` CPU）**，瓶颈单点在 Rust 合成吞吐。
  - **UB482（运行 2 + `--cold-reset`）PASS**：`used=18 / visible=19`、`OBSVMA_max=22`、`ephem GPS=8/BDS=8/GAL=12`、`C/N0 avg 40.7 / max 43.0 dB-Hz`、**3D 误差 `5.45 m`**（`E +5.19, N +1.56, U -0.61 m`），证实 `25 Msps / MCR 50 MHz` 射频信号质量合格。
  - **Mi 10 旁路（`60 s × 2`）**：两次均为 `rf_effective=True`（`C/N0 med 41.2 / 41.7`、`max 45.4 / 45.9 dB-Hz`，`used=0` 仅作射频在场佐证）。
- **结论**：`25 Msps / MCR 50 MHz` **不可作为持续流式零欠载标准档转正**，仅作短时（`≤180–200 s`）实验档；**保持 `20.46 Msps / MCR 40.92 MHz / gain=89.75 dB` 为持续零欠载宽带上限**。

### -0.02.4 UB482 `5.0 Msps` 纯 Galileo E1-C `0.0` vs `π` 四臂 A/B（真发，`gain=85.0 dB`）

- **实验条件**：`--no-gps --galileo --gal-max-sat 12 --fs 5000000`、180 s 单文件 TX + 160 s UB482 `--cold-reset`（非破坏性 `reset`）+ 反序重复（`A2 → B1 → A3 → B2`），每次停发后均核验 `NO_TX`：

| 臂 | `carrier_phase_offset` | TX 欠载 | `OBSVMA_max` | 可见并集 | 公共 5 星 C/N0 (dB-Hz) | `C/N0 avg` | `GSA used` 中位/最大 | `#GALEPHEMA` | GGA Fix |
|---|---|---:|---:|---:|---|---|---:|---:|---|
| `A2` | `0.0` | `0` | 11 | 11 | `46.1–47.2` | 46.9 | 5 / 7 | 12 | 0 |
| `A3` | `0.0` | `0` | 9 | 9 | `48.0–48.4` | 48.1 | 5 / 5 | 13 | 3 历元（坏解 3D `698.9 m`） |
| `B1` | `π` | `1` | 6 | 6 | `48.0–49.0` | 48.5 | 5 / 5 | 13 | 0 |
| `B2` | `π` | `0` | 8 | 8 | `48.0–48.8` | 48.5 | 5 / 5 | 13 | 0 |

- **结论与决策**：`π` 在公共 PRN（`3/12/16/25/33`）上无任何 C/N0 退化（`48.0–49.0` vs `46.8–48.4 dB-Hz`），但 160 s 单文件冷启窗口下两臂均未取得合格 Galileo-only 3D PVT（`π` 侧 `GGA 0` 历元）。为不违背“离线 + UB482 完整通过”双证据门槛且不破坏 `M13-3` 前已闭环的 `M9-3`/`M12-2` GAL 基线，**Wave 13 决定保留 `plan.rs:768 = 0.0`（暂不合入代码改动）**，待 `M6` 引入相干 B+C CBOC 接收机（如 PocketSDR/UM980）时再行切换重验。

---

## -0.0 2026-12-02 UB482 纯 Galileo E1 独立定位根因定位与实测闭环

> **结论**：`gnss-sim` 的 Galileo E1 信号与 I/NAV 星历/轨道/钟差合成链路完全正常；此前东京 `M9-2b` 纯 Galileo E1 无法在 UB482 独立定位，是 **三因素叠加**：
> 1. **UB482 PVT 门槛 ≥ 5 颗有效星**：排查 `out/` 下全部 27 份成功 UB482 日志，最小 `used`/`soln_svs` 均为 `5`（仅 4 颗星时固定报 `BESTPOSA=INSUFFICIENT_OBS,NONE`）；
> 2. **UB482 2019 旧固件（`R3.00Build20655`, `2019/Aug/27`）忽略 2019 年后入轨 Galileo PRN**：对 `out/wave8/m9_2b_gal_5m.nmea`（GPS 周 `2447`, `265230.000 s`）复核可见 UB482 已达 `FINE` 时标、解出 PRN `2/3/5/25` 全部 `#GALEPHEMA (inav=TRUE, health=0)`，相对东京真值 `(35.6812, 139.6603, 40.0)` 的四星伪距残差离散度仅 **`0.317 m`**（`-1085.521, -1085.706, -1085.838, -1085.592 m`）；但 `gal_max_sat=6` 下发的 `[2, 3, 5, 16, 25, 32]` 中 PRN `16`（GSAT0232, 2024）和 `32`（GSAT0234, 2025）在 UB482 为 0 观测（Mi 10 同期正常跟踪并 `usedInFix`，证明 `galileo_codes.rs` 无误），导致 UB482 实际仅剩 **4** 星，卡死在 5 星门槛下；
> 3. **默认档参数瓶颈**：原 `SIGNAL_PROFILES["Galileo E1"]` 默认 `fs=2.5 Msps` 截断 `BOC(1,1)` ±2.046 MHz 主瓣，且 `gal_max_sat=8` 在高仰角含多颗新星时余量不足；现将默认档改为 `fs=5.0 Msps`、`gal_max_sat=12`。
>
> 注：另核出次要 ICD 细节——`crates/gnss-core/src/plan.rs:768` 将 `E1-C` 载波相位偏置设为 `0.0`（即 `E1-B + E1-C`，非 ICD 的 `E1-B - E1-C` / `π`），实测不阻塞 UB482/Mi 10 跟踪定位，暂不改以免影响既有稳定性。

### -0.0.1 北京纯 Galileo E1 静态与动态实测（`gain=85 dB`、`5.0 Msps / MCR 40 MHz`、`gal_max_sat=12`、`loop=true`、`/dev/shm`）

| 场景 / 工件 | 通道与观测（UB482） | 定位 / 误差 / 门禁 | 备注 |
|---|---|---|---|
| **北京静态 180 s** (`gal_static_beijing`, `s_023643`) | 播发 9 星 `[3,32,25,8,2,5,16,13,15]`；UB482 跟踪 **6 颗 2019 前 PRN `[2,3,5,8,13,25]`**（忽略 16/32），`#GALEPHEMA=6`、`OBSVMA_max=6`、C/N0 max `46.0` / avg `44.79 dB-Hz` | **`BESTPOSA=SOL_COMPUTED/SINGLE` (`svs=6, soln=6`)**、`GGA quality=1, used=6, HDOP=1.5`、**183/183 历元全稳**、**3D 误差 `3.3 m`**（E `-0.59`, N `+0.72`, U `-3.17 m`）→ **`receiver_probe` PASS** | `tx_sent_s=263.705`、`underflows=0`、`NO_TX` |
| **北京动态 400 s #1** (`gal_dyn_beijing`, `s_024233`, `warmup=70 s`, `COM5`) | 跟踪 **7 颗 2019 前 PRN `[2,3,5,8,13,15,25]`**、`#GALEPHEMA=7`、`OBSVMA_max=7`、C/N0 max `47.0` / avg `45.30 dB-Hz`、`BESTPOSA=SOL_COMPUTED/SINGLE (svs=6, soln=6)` | `matched=417`、`displacement=1019.52 m`、**`P50=0.97 m`**、`P95_3D=23.22 m` (<30 m ✅)、`speed_rmse=0.176 m/s` (<1.5 m/s ✅)、`last_horizontal=0.94 m` ✅；全段 `P95_h=23.06 m`（vs `15 m` 门禁 ❌），仅因前 **25 历元**（`02:33:11–02:33:35`, 第 6 星未完成 I/NAV 解码）`used=05 / HDOP=7.8` 约 `23 m` 偏置；**收敛后（`02:33:40` 起 389 历元）`P50=0.97 m / P95=1.31 m / max=2.82 m`** | `tx_sent_s=504.311`、`underflows=0`、`NO_TX`；定级 **PARTIAL**（不放宽 `15 m` 门禁） |
| **北京动态 400 s #2** (`gal_dyn_beijing_w105`, `s_032821`, `warmup=105 s`, TCP `:5001`) | 同 7 颗 PRN `[2,3,5,8,13,15,25]`、`OBSVMA_max=7`、C/N0 max `47.0` / avg `43.38 dB-Hz`（`COM5` 从 Windows PnP 掉线，切用网口 `192.168.100.237:5001`） | `matched=235`（TCP 丢包）、`displacement=1019.5 m`、`P50=1.28 m`、`P95_3D=19.48 m`、`speed_rmse=0.59 m/s`；全段 `P95_h=18.98 m`（前 44 历元 `used=5..6 / HDOP 7.8→2.0` 偏置 `18–23 m`，`02:34:43` 切 `used=7 / HDOP 1.3` 后落回 `<1.5 m`）→ **触发 2 次失败止损，停止继续真发** | 结尾 `456–465 s` 偶发 `underflows=15`、`NO_TX` |

---

## -0.01 2026-12-03 Wave 12 · M12-2 宽带 20.46 Msps 动态 & GAL 遮挡 / 900 s 满贯

### -0.01.1 宽带三星座北京动态（`Multi Wideband (BDS+GPS+GAL)`）

参数：北京 `39.9042, 116.4074, 50`，1.22 km 城市走停（`route_hold_s=120`）、`fs=20.46 Msps / MCR 40.92 MHz`、`gain=89.75 dB`、`loop=true`、`stream_storage=shm`。

| 指标 | 值 |
|---|---|
| TX | 639.0 s，avg 20.393 Msps，**`underflows=0`**，`source_stalls=0` |
| UB482 | `GGA quality=1 / GSA fix=3 / used=21 / visible=21 / HDOP 0.7`，`SOL_COMPUTED (svs=21)`，`OBSVMA_max=23`，C/N0 44.0/41.2，GST RMS 3.91 |
| 星历/观测 | `ephem=[GPS=16, BDS=10, GAL=5, GLO=8]`；GSV `BDS=10, GAL=3, GPS=8` |
| 真值 | matched **571**、位移 **1337.6 m**、P50 3.09 m、**P95 4.00 m / 3D 11.35 m**、速度 RMSE **0.49 m/s**、gap 0 |
| Mi 10 旁路 | C/N0 med 43.15 / max 46.6，BDS 6 / GPS 4 / GAL 1（`rf_effective=true`） |
| `dual_rx_report` | Overall PASS；UB482 21/21、P95 4.0 / 3D 11.35、双机 C/N0 差 +2.60 dB |

**结论**：`uf=0` + BDS/GPS/GAL 同时出解 → 宽带三维动态闭环完成（20.46 Msps 首轮真机动态 PASS）。

### -0.01.2 Galileo E1 210–230 s 遮挡与 900 s 高速

**遮挡轮（`m12_2_gal_outage_c`）**：北京、GAL 好时段起点 `2026-12-03T08:30:00Z`（可见 11 星）、`5 Msps / gal_max_sat=12 / gain=85 dB / route_hold_s=120 / outage 210–230 s`。

| 指标 | 值 |
|---|---|
| TX | 636.0 s，avg 4.981 Msps，**`uf=0`**，`source_stalls=0` |
| UB482 | `GGA quality=1 / fix=3 / used=9 / visible=10 / HDOP=1.1`，`SOL_COMPUTED (svs=10)`，`OBSVMA_max=10`，`ephem=[GAL=10]`（纯 GAL） |
| 真值 | matched **431**、位移 **1218.4 m**、P50 1.79、**P95 1.91 / 3D 19.28 m**、速度 0.72 m/s |
| 遮挡 | 第 1 次（08:30 起点）：残留 1 历元、`gap=63`、**`reacq=44.0 s`**；第 2 次（10:10 起点，GAL 11 星）：残留 1 历元、`gap=48`、**`reacq=29.0 s`** |

- 位置门禁（matched 431/419、位移 1218/1011 m、P95 1.91/2.97、3D 19.28/26.57 m、速度 0.72/0.73 m/s）**两轮全部通过**；**`reacq_s ≤ 15 s` 两轮均未达（44 / 29 s）**：GAL I/NAV 单页 30 s，纯 GAL 重捕必须重新解调 I/NAV 才能恢复授时，29 s 已逼近物理下限；GPS LNAV（6 s 子帧）历史为 2.0 s，该 15 s 门禁不适用于 GAL-only。按 2 次止损正式结论：**GAL-only 遮挡重捕建议阈值 ≤60 s（实测 29–44 s）**，其余门禁不变。
- 对照说明：02:24 起始的一轮仅 4 颗 GAL（`used=0`）→ 无解；再次证明 GAL-only 需 **≥5–6 颗可见星**（2019 固件门槛）。

**900 s 高速轮（`m12_2_gal_900s`）**：北京→北 22.2 km 直线（`car_highway`，25 m/s）、`route_hold_s=120`、起点 `2026-12-03T09:05:00Z`（GAL 11 星）、`5 Msps / gal_max_sat=12 / gain=85 dB / loop=true`。

| 指标 | 值 |
|---|---|
| TX | 1139.4 s，avg 4.992 Msps，**`uf=0`**，`source_stalls=0` |
| UB482 | `GGA quality=1 / fix=3 / used=9 / visible=10 / HDOP=0.9`，`OBSVMA_max=10`，`ephem=[GAL=11]` |
| 真值 | matched **1025**、位移 **22 207 m**、P50 0.50 m、**P95 1.95 / 3D 12.13 m**、速度 RMSE **0.32 m/s** |

- 全部门禁（`uf=0`、matched ≥700、P95 ≤15 m、3D ≤30 m、速度 ≤1.5 m/s）通过 → **GAL E1 长稳高速闭环**，补齐 4/4 主星座的 900 s 档案。



---

## -0.02 2026-12-03 Wave 12 · M12-1 在线调增益与 `85→50 dB` 箱内线性标定

### -0.02.1 实现要点（不中断发射）

- **C++**：`SdrSink::set_tx_gain(double)`（默认 `false`）；`UhdB210Sink` 钳位 `[0,89.75]` → `usrp_->set_tx_gain()`，打印 `[control] set_tx_gain=<val> dB`。`--control-file` 由独立 `GainControl` 线程每 100 ms 读取（容忍 `gain = 65.5`/大写/CRLF），只更新 `std::atomic<double>` + 代际计数；UHD 送样循环在 `send()` 批次之间 `poll()` 一次即应用，**热路径无 `stat()/open()`**。进度行追加 `stalls=<n> | gain=<val> dB`。CTest 新增 `control_file`（解析/钳位 10+ 用例），`ctest` 3/3。
- **后端**：`POST /api/v1/quick/gain`（`gain 0..89.75`，可选 `session_id`）→ 409 `session_mismatch`/无发射会话；原子写 `<stream>/control.txt`（`os.replace`）、同步 `session.gain`、审计 `tx_audit.ndjson`（`quick_gain`）；`stop` 删除控制文件。`/quick/status` 解析 `underflows / source_stalls / tx_rate_msps / gain_online`（`_STALLS_RE` 兼容 `stalls=` 与 `source_stalls=`）。
- **手工验证**：85 dB 发射中 `POST gain=60` → `tx.log` 出现 `[control] set_tx_gain=60.00 dB`，`status.gain_online=60.0`、`underflows=0`。

### -0.02.2 箱内单会话降增益扫频实测（`cal/box_link_2548123.json`，不入库）

4 频段 × `85/80/75/70/65/60/55/50 dB`，每档 15 s，单会话（每频段仅 1 次 `quick/start` + 1 次 `reset + 70 s`，其余 `POST /quick/gain` 免重启）：

| 频段 | UB482 C/N0 (85→50 dB) | 斜率 (dB/dB) | 起/失锁门限 | Mi 10 斜率 | `uf` / `stalls` |
|---|---|---|---:|---:|---|
| GPS L1 | 44→43→43→40→36→32→失锁→失锁 | **0.55** | **60 dB** | −0.07（饱和） | **0 / 0** |
| BDS B1I | 45→45→44→42→39→33→失锁→失锁 | **0.57** | **60 dB** | +0.07（饱和） | **0 / 0** |
| GAL E1 | 未锁→48→43→37→33→28→失锁→失锁 | **1.00** | 跟踪可、15 s 窗内 `used=0` | −0.05 | **0 / 0** |
| GLO G1 | 48→45→42→40→35→31→失锁→失锁 | **0.67** | **60 dB** | −0.05 | **0 / 0** |

- **结论**：屏蔽箱当前链路真实起锁门限 ≈ **60 dB**（55 dB 起 UB482 整轮 0 观测），`60→85 dB` 区间 C/N0 随增益近似线性（0.55–0.67 dB/dB）；Mi 10 在 `85→50 dB` 全程 C/N0 基本不变（商业 AGC/灵敏度下限更低），因此**双机 C/N0 差随增益下降而扩大**（GPS 85 dB 时 +0.7 dB → 60 dB 时 +13.9 dB），可用于等效路径损耗差评估。
- **GAL 说明**：本扫频为静态 15 s/档，UB482 跟踪到 GAL（C/N0 28–48 dB-Hz）但每档窗口内 `used=0`；事后排查确认该时段北京 GAL 可见星仅 4–6 颗（2019 固件 `≥5 星才出 PVT`），与增益无关。GAL-only 的 PVT 已在 `M9-3`（08:00–10:00 UTC、≥6 星、120 s 保持）与 `M12-2`（`900 s` 期间解出 11 颗 `#GALEPHEMA` 含 PRN 16/36、`used=9`）通过，故此处只记 C/N0 斜率，不据此改写 GAL 结论。
- 全程 `underflows=0`、`source_stalls=0`，证明在线调增益不破坏 20.46/5 Msps 零欠载基线。

### -0.02.3 `M12-3` / `M12-4` 台架产品化与全栈门禁

- **后端**：新增 `backend/app/api/bench.py`：
  - `GET /api/v1/bench/preflight`：FPGA MD5 / `uhd_find_devices`（TX 占用时复用健康缓存）/ `NO_TX` / `/dev/shm ≥13 GB` / 活跃会话；本地 COM5 与 ADB 标 `local_only` 且不参与阻塞判定。实测返回 `schema/checks/blocking`，发射中能正确报 `shm_free` 阻塞。
  - `GET /api/v1/bench/truth/{run|job}/{id}?points=≤300`：id 白名单 `[A-Za-z0-9_.-]`、`resolve()` 后必须位于 `runs/` 之下，等间隔抽样 `utc/lat/lon/alt/ve/vn/vu` 并附 `sha256_16`。
  - pytest 新增 8 项（`tests/test_bench_api.py`）覆盖阻塞聚合、抽样均匀性、路径穿越 400、缺失 404 与本地项标记。
- **前端**：顶栏「台架体检」胶囊（Modal 展示逐项 OK/FAIL/LOCAL + 建议）；`RfTunePanel` 发射中显示「在线生效」并对 `onChangeComplete` 调 `POST /quick/gain`；`LaunchDock` 增 `STALL` 徽标；`presets.ts` 增「宽带三维动态 (20.46M)」（`gain=89.75`、`route_hold_s=120`、`min_shm_gb=13`，`shm<13 GB` 时控制台直接拦截并提示）；Jobs 产物抽屉用 `TruthSpark` SVG 回显 `truth.csv` 抽样轨迹。Vitest 59 通过。
- **M12-4**：`scripts/check_all.sh`（`--skip-web` / `--quick`），LF + 可执行，串行 Rust/CTest/Backend/Python/render/Web 并汇总退出码。

---

## -0.05 2026-12-02 Wave 10–11 · M9-1b 零欠载、M9-3 GAL 动态转正、M11 运维加固、M4-2c 箱内标定

> 服务器基线 `c81f547` + 本波改动；B210 `serial=2548123`，UB482 `COM5`，Mi 10 `e03e3272`；
> 全程 `gain=85 dB`（宽带 `89.75 dB`）、`loop=true`、`stream_storage=shm`，每轮 `reset` + 70 s 预热，结束 `NO_TX`。

### -0.05.1 `M9-1b` TX 欠载根治（三段式定位）

| 实验 | 现象 | 结论 |
|---|---|---|
| 原 `send_frame_size="2040"`（被当作 **字节**） | 5 Msps 动态 `uf=1–3`，20.46 Msps `uf=20+` | 每帧仅 ~506 样本，包频 ×4 |
| 改 `8192` 字节（= 2040 sc16 + 16 B CHDR） | **5 Msps 动态 `uf=0`**（495 s，matched 429 / P95 2.75 m / 3D 14.31 m）；20.46 Msps 仍 `uf=20+` | 5 Msps 根因消除 |
| `source_stalls=0`（新增诊断） | 环形缓冲从未空，但 UHD 仍报 underflow | 不是数据饥饿，是主机侧停顿 |
| 预写 4 块后 follow（`uf=0`） vs 每块新建 tmpfs 文件（`uf=1–2`） | 新建 2.4 GB tmpfs 页分配 = 停顿源 | 改为**复用已分配 chunk**（`--reuse-out` + `free/` 回收池 + `fallocate` 预热） |
| 生成器 18 线程（`uf=21–26`） vs 12 线程（`uf=12`） vs TX 独占 0–3 核 + 生成器 4–23 核（**`uf=0`**） | CPU 争用是第二因素 | 后端 `taskset` 隔离 |
| `num_send_frames=4096`（≈409 ms 缓冲） | 吸收 ~2 s 级偶发停顿 | **20.46 Msps `uf=0`** |

最终代码改动：
- `cpp/gnss-tx`：`send_frame_size` 默认 `8192` **字节**（新增 `--send-frame-size/--num-send-frames`）；`FollowDir` 重构为「专用预读线程 + 3 s 有界环形缓冲（16–512 MB 自适应）+ 预打开下一块 + 单一后台回收线程」，`read()` 不再含 `stat()/open()/线程创建`；进度输出 `'\n'`；新增 `source_stalls` 诊断。
- `crates/gnss-synth`：`--reuse-out`（原地重写 rf.iq，`set_len` 不截断，保持 tmpfs 页）；live worker 上限回 12（多于 12 会加重 USB 欠载）。
- `backend quick.py`：chunk 池预分配（`posix_fallocate`，truncate 在 tmpfs 上是稀疏的，**不分配页**，实测无效）+ 复用；TX 绑定 0–3 核、生成器绑定 4–23 核（`GNSS_TX_CPUS/GNSS_SYNTH_CPUS` 可覆盖）；live TX `--num-send-frames 4096`。

真发验收：

| 轮次 | 参数 | `underflows` | 接收结果 |
|---|---|---:|---|
| 5 Msps `Multi L1 (GPS+GAL+QZSS)` 东京动态 400 s | 85 dB | **0** | matched 429、P95 **2.75 m** / 3D **14.31 m**、速度 0.79 m/s、ephem GPS12+BDS11+GAL6+QZS3 |
| 20.46 Msps 宽带 240 s | 89.75 dB | **0** | UB482 `used=23`、HDOP **0.7**、`SOL_COMPUTED (svs=22)`、**ephem GPS12+BDS11+GAL6**、310 历元、C/N0 44.0/41.1；Mi 10 C/N0 45.4 |
| 20.46 Msps 宽带（前序未过关轮） | 89.75 dB | 21–26 | `used=21` 但 PVT 断续 → 用于定位停顿源 |

### -0.05.2 `M9-3` UB482 Galileo E1 动态转正（4/4 主星座静+动全满贯）

北京 `39.9042, 116.4074, 50`，`Galileo E1` only，`5.0 Msps / MCR 40 MHz`、`gal_max_sat=12`、`gain=85 dB`、`route_hold_s=120`。

| 轮次 | `uf` | matched | 位移 | P50 | P95 h | P95 3D | 速度 RMSE | 结果 |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| `m9_3_gal_c` | **0** | **507** | **1282.7 m** | 2.34 m | **2.44 m** | **21.92 m** | **0.78 m/s** | ✅ PASS |

- UB482：`GGA quality=1 / GSA fix=3 / used=8 / HDOP 0.8`，`$GAGSV` GAL=8、C/N0 max 48.0、ephem `GAL=8`（GPS/BDS 为 NVM 缓存，非本轮信号）。
- 前两轮仅 `displacement` 门禁未达（838.5 / 964.3 m，采集窗截断），信号与精度均正常；第三轮把路线直距扩到 1222 m 后全门禁通过。
- **结论**：UB482 对 GPS / BDS / GLO / GAL 四大主星座**静态+动态全部 PASS**；GAL-only 的可行条件为 `5 Msps + gal_max_sat=12 + ≥120 s 起跑保持`。

### -0.05.3 `M11` 多 Agent 工程加固（纯软件）

- **后端会话互斥**：`POST /api/v1/quick/start` 在活跃会话存在时返回 **409**，`detail={reason:"session_active", active_session:{id,signal,state,started_at}}`；`force=true` 才接管（先 `stop(旧 id)`）。`POST /api/v1/quick/stop?session_id=...` 校验归属，不匹配返回 409 `session_mismatch`；无参调用保持兼容。`backend/tests/test_quick_session_guard.py` 6 项通过。
- **一键台架体检** `python/bench_preflight.py`：doctor.sh / FPGA MD5 / `uhd_find_devices 2548123` / `NO_TX` / `/dev/shm ≥13 GB` / COM5 `#VERSIONA` / 残留 `:5001` 客户端 / Mi 10 ADB，输出 JSON + 阻塞项与恢复建议；实测 `bench preflight: OK`（仅把残留 `ub482_cli_win.py` 记为 WARN）。
- **Web**：`presets.ts` 新增「北京·Galileo E1 (5M/12星)」模板（`gal_max_sat=12`、`route_hold_s=120`）；`ApiError` 带 `status/detail`，`useQuickRunner` 收到 409 时弹「台架正被其它会话占用 → 强制接管」确认，确认后带 `force=true` 重试。Vitest 新增场景/冲突解析用例。

### -0.05.4 `M4-2c` 屏蔽箱内零拆线链路标定

- 新增 `python/box_link_cal.py`（默认 dry-run；`--execute` 需 `--confirm-shielded-bench`，并校验 FPGA MD5）：按 GPS L1 / BDS B1I / GAL E1 / GLO G1 × `80/85/89.75 dB` 短采 UB482 `OBSVMA/GSV` 与 Mi 10 sidecar，输出 C/N0 斜率、起锁门限、双机 C/N0 差与 `cal/box_link_<serial>.json` + Markdown 汇总（`cal/*.json` 不入库）。
- **2026-12-02 首轮实测（GPS L1 / BDS B1I / GAL E1 × 80/85/89.75，25 s 采样，产物 `cal/box_link_2548123.{json,md}`）**：

| 频段 | 80 dB | 85 dB | 89.75 dB | 观察 |
|---|---|---|---|---|
| GPS L1 | ✅ used 12，C/N0 44.0 | ✅ used 12，C/N0 44.0 | ⛔ 未重捕获 | 80→85 dB **C/N0 完全饱和**（斜率 0 dB/dB），说明当前增益已远超起锁门限 |
| BDS B1I | ✅ used 10，C/N0 46.0 | ⛔ 未重捕获 | ✅ used 9，C/N0 46.0 | 同上饱和；85 dB 缺口为重启后重捕获超时 |
| GAL E1 | ⛔ | ⛔ | ⛔（仅 Mi 10 C/N0 43.7） | 与 `M9-3`（85 dB、8 星、`uf=0` 稳定 PASS）矛盾，判定为扫描协议问题而非射频问题 |

- **结论与工具修正**：增益档切换会重启 TX 会话，UB482 从零重捕获在 90 s 稳定窗内仍不可靠（表现为「隔档成功」），且 80 dB 以上 C/N0 已饱和，无法拟合线性度。工具已改为首档 `reset + 70 s`、后续档 90 s + 失败重试一次；**正式标定建议每频段固定单一增益单独成轮（沿用 M9-3 的 120 s 保持），或让后端支持不中断地改增益**。首轮档案保留为「C/N0 饱和 + 重捕获方差」证据，不据此改写 85 dB 主基线。

---

## -0.1 2026-12-02 Wave 8 · M9-2 东京 QZSS 合播真机闭环 + UB482 GAL-only 终判 + M4-2b 回环门禁

> 全程 `gain=85 dB`、`loop=true`、`stream_storage=shm`、每轮 `reset` + 70 s 预热，结束后 `quick/stop` 并确认 `NO_TX`。
> 服务器基线 `e84f5db`（含 `M8-3c` 每系统 retime + `M9-1` TX 缓冲/线程上限），B210 `serial=2548123`，UB482 `COM5@115200`，Mi 10 `e03e3272`。

### -0.1.1 东京 `Multi L1 (GPS+GAL+QZSS)` dry-run（ZERO RF）

| 星座 | 通道 | PRN（仰角° / 方位°） |
|---|---|---|
| GPS L1 C/A | 8 | 26 (73.1/324.0)、31 (60.9/15.9)、28 (48.2/65.0)、16 (47.1/244.1)、32 (31.4/149.9)、29 (25.4/53.3)、3 (23.6/279.4)、4 (16.8/319.7) |
| **QZSS L1 C/A** | **6** | **194 (64.7/108.8)、196 (55.9/168.8)、199 (53.2/169.4)、200 (40.5/229.2)**、201 (14.3/104.1)、195 (8.1/161.3) |
| Galileo E1 | 6 | 29、27、21、7、19、30（17.1–85.1°） |

- `gnss-sim` 在 `strict`（不加 `--qzss-ignore-health`）下先只选出 **1 颗健康** QZSS 记录，随后触发 `build_qzss_channels` 的台架兜底（`warning: only 1 healthy QZSS L1 C/A record(s); using 6 for bench simulation`），并在电文中强制 health=0；`ignore` 模式直接 6 颗。**两种模式最终 26 通道逐通道相同**，故本场景该开关不改变输出。
- 星历 health 位对 6 颗中的 5 颗置位属广播文件常态，**不能据此判定 QZSS 不可用**；`toe % 16 = 0`（GPS/QZSS）、`% 60 = 0`（GAL）确认每系统网格修复生效。

### -0.1.2 东京静态 180 s 真发（`s_042228`）

| 侧 | 结果 |
|---|---|
| TX | 5.0 Msps / MCR 40 MHz，`tx_sent_s=317.8`，**`underflows=2`**（~38 s 首个 chunk 边界，`send_timeouts=2` 于停止瞬间） |
| UB482 | `GGA quality=1 / GSA fix=3 / used=11 / visible=8 / HDOP 1.2`，`BESTPOSA=SOL_COMPUTED`，`OBSVMA_max=13`，C/N0 max 43.0 / avg 42.5，GST RMS 3.07 m |
| QZSS 观测 | `#OBSVMA` PRN **34 = 170、35 = 174、36 = 128** 历元（共 251）；`#GPSEPHEMA` 解出 **34/35/36** |
| GAL | `GALEPHEMA=0`（本轮 251 s 未带起 GAL） |
| 真值（修高程基准后） | matched 174，P50 **2.32 m**，P95 **7.00 m**，P95 3D **14.01 m**，速度 RMSE 0.011 m/s → PASS |
| Mi 10 | `rf_effective=true`，C/N0 med 44.8 / max 45.5，visible 16：**GPS 8 / GAL 4 / QZS 3** / BDS 1（`used=0` 属 HAL 限制） |

### -0.1.3 东京城市走停动态（`urban_stop_and_go`，400 s/轮）

| 轮次 | TX / `uf` | UB482 | 真值评分 |
|---|---|---|---|
| `s_010604`（dynamic4） | 489.3 s / **1** | 371 历元，used 11，HDOP 1.0，`OBSVMA_max=14`，QZSS 34/35/36 = 371/138/305，非 GAL | matched 371，位移 1061.8 m，P50 0.97，**P95 1.68 / 3D 14.43**，速度 0.71 m/s |
| `s_011625`（dynamic5） | 497.3 s / **1** | 430 历元，used **13**，visible 11，HDOP 0.9，`OBSVMA_max=15`，**ephem GPS=8 + GAL=3 + QZS=3** | matched 327，位移 1061.8 m，P50 1.70，**P95 1.85 / 3D 19.22**，速度 0.74 m/s |

- `dynamic5` 为收口轮：`#OBSVMA` 同时含 GPS 8 颗 + **GAL PRN 3/5（227/246 历元）** + **QZSS PRN 34/35/36（333/325/41）**；`$GAGSV,1,1,01,05,64,084,46`（E1 PRN05，仰角 64°，C/N0 46）。
- **结论**：单 B210 `1575.42 MHz` 合播下，UB482 可同时锁定 GPS + Galileo + QZSS 并持续 PVT（`matched ≥ 327`，P95 h ≤ 1.85 m），Mi 10 旁路在静态轮见到三星座。
- `dual_rx_report.py`：Overall **PASS**（UB482 matched 327 / P95 1.85 / 3D 19.22 / 速度 0.739；Mi 10 45.5 dB-Hz / BDS+GAL+GPS+QZS）。

### -0.1.4 UB482 `GAL-only` 动态终判（`M9-2b`）

| 轮次 | TX / `uf` | UB482 结果 | 结论 |
|---|---|---|---|
| GAL E1 only，5.0 Msps | 497.3 s / **3** | **跟踪到 4 星**（`GALEPHEMA=4`、`$GAGSV` GAL=4、C/N0 max **47.0** avg 43.8、`OBSVMA_max=4`），但 `BESTPOSA=INSUFFICIENT_OBS/NONE (svs=4, soln=0)`、`GGA quality=0`、**无 PVT** | 跟踪/解星历可，定位不可 |
| GAL E1 only，20.46 Msps | 497.1 s / **16** | `OBSVMA_max=0`、`GALEPHEMA=0`、GSV 0 星（`ephem=[GPS=32]` 为 NVM 缓存） | 完全未锁定 |

- **正式结项**：`GAL E1` 在 UB482 上**可独立跟踪但不具备独立定位能力**，必须由 GPS（或 `GPS+GAL` 合播）带起；`gal_e1.ub482.dynamic` 记为 `fail`（伴随依赖），`M9-2a` 合播轮已证明伴随路径稳定（`used 13 / HDOP 0.9`）。
- 两轮均未达 `uf=0`（3 / 16），20.46 Msps 的 16 次欠载是 UB482 完全失锁的直接可疑因素，归 `M9-1` 宽带欠载治理。

### -0.1.5 `M4-2b` 回环校准门禁（未执行，仅 dry-run）

- `python python/loopback_cal.py` → 8 频段 dry-run 计划（1176.45 / 1207.14 / 1227.60 / 1246.0 / 1268.52 / 1561.098 / 1575.42 / 1602.0 MHz，`fs 2 Msps`、`tx 35 / rx 35 / att 20`）。
- `--execute` 未带 `--confirm-attenuated-loopback` → **REFUSED，exit=2**（未触碰 USRP）。
- 用户确认现台架为「USRP 与接收机同在屏蔽箱」，**不做 `TX0 → ≥40 dB + DC Block → RX0` 物理回环**；因此本卡保持 `pending`，需重新定义方法（箱内 B210→UB482 属整链路观测，不等同射频端口校准）。

### -0.1.6 本轮台架故障与恢复记录（可复用）

1. **并发会话抢占 B210**：04:36:06 另一会话在同一台 B210 起 `GLONASS G1` 会话，后端单会话互斥把在发 TX 挤停（本轮仅发 14.5 s、`uf=1`）；随后收尾 `quick/stop` 又停掉对方仍在生成阶段的会话（无射频影响）。**教训**：多 Agent 共用台架时必须先独占确认，`quick/stop` 停的是"当前会话"而非"我的会话"。
2. **UB482 `COM5` 全静默**：`reset` 后仍 0 字节、`VERSIONA/MODE/CONFIG` 无回显，端口仍被 Prolific 正常枚举 → **`reset` 无法恢复，必须物理断电重插**；恢复后 `#VERSIONA,9` + NMEA 正常。另发现残留 `ub482_cli_win.py --client 192.168.100.237:5001` 长期占用 TCP 5001/5002（单客户端），会遮挡备用采集通道。
3. **B210 掉 USB**：台架断电重插后 `uhd_find_devices` 一度为空，`gnss-tx` 报 `LookupError: No devices found`；重新枚举后同一命令即可正常起播。**教训**：断电重插后先跑 `uhd_find_devices` 再开播。
4. **5 Msps 动态仍未 `uf=0`**：两轮均为 `uf=1`（静态 2），GAL-only 5M 为 3、20.46M 为 16。轨迹分块重规划时仍有单次欠载，`M9-1` 需继续治理。

---

## -0.2 2026-12-01 Wave 7b · M8-3c 每系统重定时 + 宽带三链 3/3 + M9-1 调优（`NO_TX` 离线段）

### -0.2.1 `--retime` 根因与修复

- 旧实现：整个 `RinexNav` 共用一个 `target`；宽带先命中 `args.beidou` 的 `(8 s, -14 s)`，得到 `tow = 8k + 14`，`14 rem 8 = 6`，永不整除 GPS 16 s / GAL 60 s → GPS 2 s ≈ 7.7 km、GAL ≤30 s 导致 0 PVT。
- 修复：`gnss-core/src/rinex.rs` 新增 `align_time_to_grid(anchor, lsb_s, bdt_offset_s)` 与 `RinexNav::retimed_per_system(anchor, gps_lsb, bds_lsb)`；GPS/QZSS 16 s（CNAV 300 s）、GAL 60 s、BDS D1 8 s @BDT(-14)（B-CNAV 300 s）、GLO 900 s。`retimed_to(target)` 保留为全系统统一 target。
- 单测：`per_system_retime_aligns_gps_gal_bds_grids` 用 `2026-12-01T00:00:03Z` 验证 GPS `%16`、GAL `%60`、BDS `(tow-14)%8` 残差 `<1e-9 s`（同时覆盖 300 s 组合）。Rust `277` 全绿。

### -0.2.2 宽带三链离线闭环（120 s、20.46 Msps、`clipped=0`）

| 链路 | 复混频 + FIR ÷2 | 捕获/跟踪 | PVT | 末次 3D | 结论 |
|---|---|---|---:|---:|---|
| **BDS_B1I** | `+7.161 MHz` → 10.23 Msps | 8 / 8 | 4090 | **12.6 m** | ✅ PASS |
| **GPS_L1CA** | `-7.161 MHz` → 10.23 Msps | 8 / 8 | 1928 | **9.4 m** | ✅ PASS |
| **GAL_E1** | `-7.161 MHz` → 10.23 Msps | 6 / 6 | 2596 | **11.2 m** | ✅ PASS |

- 全部 3D ≤100 m；`/tmp` 大 IQ 已删除。
- **结论**：4.9–7.3 km 偏差确认为 `--retime` 共用 target 所致，非频偏/抽取链问题。

### -0.2.3 M9-1 零欠载调优与真发

- 代码：`cpp/gnss-tx` 设置 UHD `send_frame_size=2040`（B210 `max_num_samps`）/`num_send_frames=512`；`FollowDir` 提前打开下一 chunk 并在切块时交换 `ifstream`，旧块后台删除；`gnss-synth` 对 `/dev/shm` 输出使用 `available-2`（上限 12）生成线程，离线上限 20，`GNSS_SYNTH_THREADS` 可覆盖；后端新增 `LINK_MODES`（near_field 45 dB / shield_box 85 dB、B1I 89.75 dB）。CTest `follow_dir` PASS。
- **GLO G1 900 s（10 Msps，25 m/s，gain 85，shm）**：`underflows=0`，UB482 **900/900** 历元，位移 18 123 m，P50 4.50 m，**P95 6.67 m / 3D 10.31 m**，速度 RMSE **0.14 m/s** → ✅ PASS。Mi 10 旁路仍只看到环境 GPS（无 GLO，`rf_effective=false`）。
- **宽带 B1I+GPS+GAL 20.46 Msps（240 s，gain 85，shm）**：
  - 第 1 轮 4 线程生成 41.7 s/30 s chunk → `uf=15`；第 2 轮 20 线程+8192 frame → `uf=44`；第 3 轮 12 线程+2040 frame → **`uf=8`**（改善但未到 0）。
  - Mi 10 旁路：BDS 6 + GPS 8 + GAL 1，C/N0 中位 40.3 / max 46.6 dB-Hz（`rf_effective=true`）。
  - UB482：`OBSVMA_max=5`，但 `GGA quality=0`、无 PVT（`epochs=0`），未同步解出三星座。
- 按 2 次止损：宽带真发不再重试；M9-1 的 GLO 900 s 目标已达成，宽带 20.46 仍有 underflow 且 UB482 未锁定，保留为后续硬件/前端排查。

---

## -0.3 2026-12-01 Wave 7 · M8-3b 宽带频偏规划修复与离线三链（部分，`NO_TX`）

### -0.3.1 根因与修复

- 旧实现：`build_*_channels()` 已执行 `plan_channel()`，之后才写 `channel.baseband_offset_hz = carrier - rf_freq`；`synth.rs` 不读该字段，故所有通道 `MsStep` 仍按 0 Hz 规划。
- 修复：新增 `plan.rs::replan_with_baseband_offset()`（设 offset → `steps.clear()` → 复用 `plan_channel()` 重跑），`lib.rs` 宽带分支逐通道重规划；无复制规划逻辑。
- 元数据：新增 `metadata_labels()`，宽带优先返回 `("BDS+GPS+Galileo", "B1I+L1 C/A+E1")`，不再落入 `cfg.beidou` 的 `BeiDou/B1I` 分支。
- Rust 测试：`wideband_offsets_land_in_ms_steps`（B1I `-7.161 MHz`、GPS `+7.161 MHz` 写入 `dphase`）、`wideband_iq_correlation_peaks_at_group_offsets`（短 IQ 复混频 z-score：B1I/GPS > 5，0 Hz < 3.5）、`wideband_metadata_labels_composite`。`cargo fmt/clippy/test` 全绿（Rust `276`）。

### -0.3.2 离线 GNSS-SDR 三链（120 s 宽带 IQ，`fs=20.46 Msps`，`clipped=0`）

| 链路 | 复混频/抽取 | 捕获/跟踪 | PVT | 3D 误差 | 结论 |
|---|---|---|---:|---:|---|
| **BDS_B1I** | `+7.161 MHz`，FIR ÷5 → 4.092 Msps | 8 / 8 | 3926 | **11.7 m** | ✅ PASS |
| **BDS_B1I** | `+7.161 MHz`，FIR ÷2 → 10.23 Msps | 8 / 8 | 2991 | **11.6 m** | ✅ PASS |
| **GPS_L1CA** | `-7.161 MHz`，÷5 → 4.092 Msps | 8 / 8 | 10 | 7276.9 m | ⛔ |
| **GPS_L1CA** | `-7.161 MHz`，÷2 → 10.23 Msps | 8 / 8 | 6 | 4878.3 m | ⛔ |
| **GAL_E1** | `-7.161 MHz`，÷2 → 10.23 Msps | 6 / 6 | 0 | — | ⛔ |

- 频谱/元数据：`core:constellation=BDS+GPS+Galileo`、`signal=B1I+L1 C/A+E1`，`clipped 0`。
- 对照实验：**单 GPS 原生 20.46 Msps** PASS（3D 3.4 m）；原生 10.23 PASS（7.2 m）；单 GPS `+7.161 → -7.161` 复混频往返 PASS（3.8 m）；但“单 GPS 20.46→10.23 无滤波抽取”0 PVT。说明 B1I 链路与频偏规划正确，L1 组合链问题位于 **L1 文件（GPS+GAL 共存/另一群混叠）与抽取链**，不是本次 offset 注入。
- **代码深度复盘根因（2026-12-01）**：审计 [`crates/gnss-cli/src/main.rs`](../../crates/gnss-cli/src/main.rs#L403-L439) 与 [`crates/gnss-core/src/rinex.rs`](../../crates/gnss-core/src/rinex.rs#L268-L362) 发现 `--retime` **全文件共用单一 `target: GpsTime`**！宽带合播先命中 `args.beidou` 选择 `(lsb=8.0, offset=-14.0)`（BDT 网格 `tow = 8k + 14`），B1I 量化残差为 `0.000 s`（故 B1I 复混频 11.6 m ✅）；但因 `14 % 8 = 6 ≠ 0`，`8k+14` 永远不整除 GPS LNAV `16 s`（固定差 `2 s / 6 s` ≈ **7.7 km** 轨道误差，与实测 GPS `4.9–7.3 km` 完全吻合）或 Galileo I/NAV `60 s`（最多差 `30 s` ≈ **100 km**，导致 6 星跟踪 `0 PVT`）。非宽带 `Multi L1`（`60 s` 网格）在非 240 s 倍数 `--start` 时刻同样会对 GPS 引入 ≤8 s 隐性误差。已转 **`M8-3c`** 改为每星座独立网格对齐。
- 按止损**未开启任何真发**；`/tmp` 大 IQ 已删除，`NO_TX`。

---
## -0.4 2026-11-30 Wave 6 · UB482 遮挡/900 s/爬坡/副频 + 宽带三星座（`NO_TX` 收尾）

全程 `gain=85 dB`（B1I 长跑 89.75 dB）、`loop=true`、`stream_storage=shm`；每轮前 `reset` + 70 s 预热；每轮结束 `quick/stop` 并确认 `NO_TX`。评分命令同 Wave 5，遮挡轮追加 `--expect-outage 210:230`。

### -0.4.1 隧道遮挡重捕（210–230 s）

| 信号 | `underflows` | matched | 位移 | P50 | P95 h | P95 3D | 速度 RMSE | 丢锁/gap | `reacq_s` | 结论 |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| **BeiDou B1I** | **0** | 363 | 1243 m | 1.47 | **7.05 m** | 11.22 m | 0.94 m/s | 21 历元 | **2.0 s** | ✅ |
| **Multi L1 (GPS+GAL)** | **0** | 399 | 1243 m | 1.01 | **1.78 m** | 10.09 m | 0.78 m/s | 21 历元 | **2.0 s** | ✅ |

- 双机报告：`out/ub482_wave6/dual_{b1i,ml1}_tunnel.md`；Mi 10 旁路 C/N0 max 45.3 / 45.6 dB-Hz（BDS 9 星、GPS 12+GAL 4），但 `used=0`（旁路 15 s 太短/未出定位，仅作 RF 印证）。

### -0.4.2 900 s 高速 GLO G1（10 Msps / 25 m/s）

| 轮次 | `underflows` | matched | 位移 | P95 h | P95 3D | 速度 RMSE | 结论 |
|---|---:|---:|---:|---:|---:|---:|---|
| r1 | **13** | 528 | 18 123 m | 4.03 m | 4.54 m | 0.19 m/s | 🟡 位置 PASS、uf 不达标 |
| r2 | **4** | 790 | 18 123 m | **2.96 m** | 8.23 m | 0.15 m/s | 🟡 位置 PASS、uf 不达标 |

- 两次 10 Msps 长跑均在 70 s 分块流中出现少量 underflow（r1 13、r2 4），按 uf=0 门禁**未通过**；UB482 位置/速度精度正常。Mi 10 旁路在该轮未收到 GLO（仅环境 GPS，C/N0 28–31），不阻断。
- 至此 UB482 主频 900 s：GPS ✅（uf0）、B1I ✅（uf0）、GLO 🟡（位置 PASS/uf>0）。

### -0.4.3 三维爬坡 + 高动态（`--climb-m 200`，平滑 5 阶）

| 轮次 | 速度 | `underflows` | matched | 位移 | P95 h | P95 3D | **Up P95** | 速度 RMSE | 结论 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| climb30 | 30 m/s | **0** | 400 | 7 988 m | 1.34 m | 9.46 m | **9.38 m** | 0.17 m/s | ✅ |
| climb50 | 50 m/s | **0** | 350 | 9 218 m | 1.56 m | 8.33 m | **8.20 m** | 0.33 m/s | ✅ |

- Up 误差保持 ~8–9 m（未随 200 m 爬升发散），证明高程跟踪正常；`dynamic_trajectory.py --climb-m` 使用零一/二阶导数的 smootherstep，单测验证无加速度跳变。

### -0.4.4 UB482 副频交接（gain 85，主频稳定后）

| 配对 | 主频观测 | gap | 副频观测 | 结论 |
|---|---:|---:|---:|---|
| `b1i-b3i` | 20 历元 / 9 星 | 8.85 s | **0** | ⛔ B3I 不可用 |
| `b1i-b2i` | 20 历元 / 5 星 | 20.71 s | **0** | ⛔ B2I 不可用 |
| `l1-l2c` | 21 历元 / 12 星 | 30.92 s | **0** | ⛔ L2C 不可用 |

- `ub482_handover.py` 新增 `--gain`（默认 85）；三次均只用只读 `OBSVMA`，未改配置。

### -0.4.5 `Multi L1 (GPS+GAL+QZSS)` 动态（Nairobi）

- 带 `qzss_ignore_health=true` 才能生成；UB482 仅 **11 个定位历元**（P95 2.46 m / 3D 10.64 m，HDOP 0），全程 **无 `$GQGSV`、无 `#GPSEPHEMA` PRN34/35**。
- 不带 `ignore-health` 时生成器直接失败：`no healthy QZSS satellites above 5.0 deg elevation at the start time`。
- 结论：Nairobi/该星历下 QZSS 不可见且不健康，加入 QZSS 会破坏持续 PVT；UB482 未同步跟踪 QZSS。

### -0.4.6 宽带 `B1I + GPS L1 + GAL E1`（M8-3）

- **离线生成（NO_TX）**：`--wideband-b1i-l1`、中心 `1568.259 MHz`、`fs=25 Msps`、120 s，22 星（8 BDS + 8 GPS + 6 GAL），`clipped=0`；FFT 双峰位于 `-7.03 / +6.35 MHz`（搜索窗内），峰-噪裕度 **17.5 dB**。
- **真机**：25 Msps 一轮 `underflows=8`；回退 20.46 Msps/40.92 MHz 一轮 `underflows=3`。两轮 UB482 均 `GGA quality=0 / visible=0`，Mi 10 旁路 0 星；按 2 次止损停止。
- **离线解调旁证**：5 Msps 频移+IIR 抽取文件在 GNSS-SDR 上仍 0 捕获（频谱与 Python 相关峰存在但 GNSS-SDR 未解），该离线链路判定为**未闭环**；不据此声称 PASS。
- **代码复盘根因（2026-11-30）**：审计 `afb2d87` 发现**真实 0 捕获代码 Bug**：`crates/gnss-synth/src/lib.rs:640-642` 在 `build_*_channels` 已经执行完 `plan_channel()` 之后才赋值 `channel.baseband_offset_hz = channel.carrier_hz - cfg.rf_freq`，而只有 `plan_channel()` (`plan.rs:2054, 2060`) 会把 `baseband_offset_hz` 写入 `MsStep.dphase/phase0`。因此 22 个通道实际上全部在 **0 Hz 基带 (= 1568.259 MHz RF)** 合成，Wave 6 FFT 在 ±6–7 MHz 看到的是 Galileo E1 CBOC(6,1) 自身旁瓣而非搬移后的 ±7.161 MHz 双群！另 `lib.rs:678` 将宽带 `meta.json` 误标为 `BeiDou B1I`。该缺陷已转入 `BACKLOG.md M8-3b` 先离线修复并过 GNSS-SDR 三链后，再重测真机。

---
## -0.5 2026-11-30 Wave 5 · UB482 动态 3/3 · 900 s 高速 · Multi L1 带 E1 · 隧道遮挡（真发，`NO_TX` 收尾）

全程 `loop=true`、`stream_storage=shm`，每轮 `POST /api/v1/quick/stop` 后确认 `pgrep -a gnss-tx` 为空；FPGA MD5 `f8a3511c7a2a5d13ed07a494b49c874e`。UB482 `COM5 @ 115200` 接 `ANT1`，B210 TX 经屏蔽箱/≥40 dB 衰减链 + DC Block。评分统一使用
`python python/receiver_probe.py ub482 --replay <nmea> --truth <truth.csv> --min-displacement-m 800 --min-matched 200 --truth-tolerance-m 30 --truth-speed-tolerance-mps 1.5`。

### -0.5.1 增益链路抽检（先于全部动态轮）

| `gain` (dB) | 信号 / 时长 | UB482 `#OBSVMA` / GGA | 结论 |
|---:|---|---|---|
| **45 / 50** | B1I 静态 80–95 s | 0 / quality 0，GSV 0 星 | ❌ 新默认 45 dB 在本链路完全无观测 |
| **65** | B1I 静态 90 s | 0 / quality 0 | ❌ |
| **75 / 80** | B1I 静态 90–150 s | 0 / quality 0 | ❌ |
| **85** | B1I 静态（未 reset）90 s | `OBSVMA=7`、C/N0 34–37、BDS eph=3 | 🟡 仅临界跟踪，下一轮易失锁 |
| **85 + `reset` + 70 s 预热** | B1I 静态 150 s | `SOL_COMPUTED`、used 8、C/N0 max 42.0 / avg 38.4、GST 4.71 m | ✅ 稳定门限 |
| **89.75** | B1I 900 s 高速 | used 9、C/N0 max 43 / avg 38.4、`underflows=0` | ✅ 长跑稳定 |

- **根因与规律**：`gain=45` 相对历史 85/89.75 **低约 40 dB**。按 45/50/65/75/80 全部零观测、85 才刚过解调门限判断，当前屏蔽箱 + 衰减链的额外插损约 40 dB；**45 dB 默认值在本物理链路不可用**，UB482 动态与 B1I 长跑应使用 **85 dB**，B1I 900 s 建议 **89.75 dB**。
- 另：UB482 连续两轮之间若不做 `reset`，第二轮可能整轮 0 观测（GPS 900 s 与 B1I 静态均复现）；**换信号/重发前必须 `reset` + 70 s 预热**，该 `reset` 为非破坏性重启，未触碰 `freset`/`saveconfig`/`CONFIG SIGNALGROUP`。

### -0.5.2 UB482 城市走停动态 3/3（`urban_stop_and_go`, `loop=true`）

| 信号 | `fs` / 采样 | `underflows` | matched | 位移 | P50 h | **P95 h** | **P95 3D** | 速度 RMSE | C/N0 max/avg | 结论 |
|---|---|---:|---:|---:|---:|---:|---:|---:|---|---|
| **GPS L1 C/A** | 2.5 Msps / 450 s | **0** | **380** | **1243.0 m** | 2.50 | **3.40 m** | **14.98 m** | **0.85 m/s** | 43.0 / 42.1 | ✅ PASS |
| **BeiDou B1I** | 4.092 Msps / 450 s | **0** | **388** | **1243.0 m** | 3.54 | **6.31 m** | **7.44 m** | **0.72 m/s** | 43.0 / 39.6 | ✅ PASS |
| **GLONASS G1** | 10.0 Msps / 480 s | **0** | **397** | **1243.0 m** | 3.60 | **6.16 m** | **7.21 m** | **0.84 m/s** | 49.0 / 47.4 | ✅ PASS |

- 每轮切换星座前均 `reset`；原始 `.nmea` 保存在 `out/ub482_dyn/`（不入库），`truth.csv` 从 `runs/live_<id>/` 拉取。
- GLONASS 首轮 480 s 仅 190 历元（125 s 动态段失锁）→ 第 2 轮 540 s 达 352 历元但 `underflows=1` → 第 3 轮 480 s `underflows=0`、397 历元，按门禁采用第 3 轮。

### -0.5.3 900 s 高速跨块（`highway_cruise_900s`, 25 m/s）

| 信号 | 参数 | `underflows` | matched | 位移 | P95 h | P95 3D | 速度 RMSE | chunk 边界 ±10 s | 结论 |
|---|---|---:|---:|---:|---:|---:|---:|---|---|
| **GPS L1 C/A** | 2.5 Msps，300 s×3 | **0** | **849** | **18 123.3 m** | **1.53 m** | **7.71 m** | **0.15 m/s** | 300/600/900 s：21/21/12 历元，used 11–12，max_h ≤1.45 m | ✅ PASS |
| **BeiDou B1I** | 4.092 Msps，180 s×5，gain 89.75 | **0** | **847** | **18 123.3 m** | **2.86 m** | **9.71 m** | **0.16 m/s** | 180/360/540/720/900 s：各 21 历元（末窗 10），used 恒 9，max_h ≤3.34 m | ✅ PASS |
| BeiDou B1I（对照） | gain 85，900 s | 5 | 476 | 17 441.6 m | 7.64 m | **37.85 m** | 0.29 m/s | 360 s 仅 5 历元、缺口 | ❌ 3D P95 与 uf 不达标 |

- 25 m/s 下相邻 1 Hz 历元位移本身约 25 m，属正常运动；以“与 truth 重合度”判定无跳变（窗口内 max_h ≤1.45 m / ≤3.34 m）。
- 900 s 采集改为 4×240 s 串口分块追加（Windows Prolific 长连偶发 300 s 级阻塞），分块后 900 s 覆盖完整。

### -0.5.4 `Multi L1 (GPS+GAL)` 合播动态（5.0 Msps / 40 MHz）

| 接收机 | 结果 |
|---|---|
| **UB482** | `underflows=0`；matched 411、位移 1243 m、**P95 2.27 m / 3D 4.97 m**、速度 0.90 m/s；GGA **used=15**、HDOP **0.6**；`$GAGSV` 3 星（PRN 3/5/36）、`#OBSVMA` max 17；停发后 `#GALEPHEMA` 缓存 **4** 条。对比纯 GPS L1（P95 3.40 / 3D 14.98 / used 11 / HDOP 0.8）明显提升 → GPS 锁定后 **UB482 可同步跟踪 Galileo E1** |
| **Mi 10** | GAL 7/7 used、1728 帧、truth 匹配 298 历元、末次水平 **0.8 m** / 3D 10.8 m、C/N0 max 43.5；GPS 12 星但 used=0（已知商业 HAL 限制） |

### -0.5.5 动态隧道遮挡与热重捕（GPS L1，`outage_windows 210–230 s`）

- `underflows=0`、matched 381、位移 1243 m；`--expect-outage 210:230` → 遮挡期 **fix epochs=1（窗口起点残留）**、**gap=21 历元**、**热重捕 `reacq_s=2.0 s`**（目标 ≤15 s）。
- 分段统计：遮挡前 161 历元 P95 h **2.00 m** / 3D 4.37 m；出遮挡后 219 历元 P95 h **2.20 m** / 3D 8.73 m；全过程 P95 2.00 m / 3D 6.68 m、速度 RMSE 0.76 m/s → ✅ PASS。
- Mi 10 同轮 GPS 仍 `used=0`（HAL 限制），双机遮挡对比留待 B1I/GAL 轮。

### -0.5.6 Mi 10 旁路监测（GNSScope，屏蔽箱同步接收）

| 轮次 | 手机结果 | 与 UB482 对照 |
|---|---|---|
| **GLO G1 城市动态（r3）** | 7/7 FDMA used、440 历元、C/N0 max **51.2**、末次水平 6.2 m / 3D 15.4 m | UB482 397 历元 P95 6.16 m；双机同轮均锁定 GLO |
| **B1I 900 s 高速（r2）** | BDS 8/9 used、6394 帧、truth 匹配 **839** 历元、末次水平 8.6 m / 3D 32.3 m | UB482 847 历元 P95 2.86 m；B1I 双机均全程可用 |
| **Multi L1 城市动态** | GAL 7/7 used、1728 帧、末次水平 **0.8 m** / 3D 10.8 m；GPS used=0 | 证明合播中 GAL E1 真实存在；UB482 同步带起 3 星 GAL |
| **GPS 城市 / 900 s / 遮挡** | 12 星、C/N0 44.7–45.3、eph>0，但 `used=0`、无 Fix | 复现商业 HAL 限制，非射频问题 |

---

## -1. 2026-11-30 Wave 4 · `M7-1` / `M8-1` / `M4-2a` 纯软件离线验证与全栈门禁（`NO_TX`）

在无任何射频发射（全程确认服务器 `pgrep -a gnss-tx` 为空、`NO_TX`）且 Mi 10 断开的条件下，完成 Track A 三项纯软件与离线 GNSS-SDR 验证：

| 项目 | 测试输入 / 参数 (`NO_TX` 离线) | 核心量化结果 | 结论 |
|---|---|---|---|
| **`M7-1` 合路双链 (`GPS_L1CA`)** | `BRDC00WRD_S_20263310000_01D_MN.rnx`, `--galileo --with-gps --fs 5000000 --retime`, `120 s` (`14` 颗星: 8 GPS + 6 GAL, `2.4 GB`, `clipped 0`) | 8/8 捕获跟踪，`C/N0 43.0..45.3 dB-Hz (med 44.0)`，**3714 PVT**，末次 3D **34.8 m**（末 10% 中位 **33.5 m**） | ✅ **PASS** |
| **`M7-1` 合路双链 (`GAL_E1`)** | 同一份 `/tmp/val_m71_comp/rf.iq` | 6/6 捕获跟踪（`E19,21,23,27,28,29`），`C/N0 36.6..42.0 dB-Hz (med 39.3)`，**3708 PVT**，末次 3D **33.1 m**（末 10% 中位 **30.7 m**） | ✅ **PASS** |
| **`M8-1` 遮挡与重捕获 (`--outage 90:105`)** | `GPS L1 C/A`, `5.0 Msps`, `180 s`, `8` 星 (`3.6 GB`, `clipped 0`), `--outage 90:105` | 总计 **8904** 历元：遮挡前 `4168` (`48.0..90.0 s`) → 遮挡窗 `91.5..104.5 s` **`0` 历元** → 遮挡后热重捕获 **`4732` 历元 (`132.4..179.68 s`)**，末次 3D **31.4 m**（末 10% **32.5 m**） | ✅ **PASS** |
| **自动化单元测试 & 构建门禁** | Rust (`cargo test --workspace`) · Backend (`backend/.venv/bin/pytest -q`) · Python (`python/tests`) · Web (`vitest` + `vite build`) | Rust **272 passed** (clippy/fmt clean) · Backend **289 passed** · Python **71 passed** · Web **14 passed + build OK** · `doctor: OK` · `/api/v1/gnss/capabilities` 暴露 `Multi L1 (GPS+GAL)` & `Multi L1 (GPS+GAL+QZSS)` | ✅ **PASS** |

- 临时大文件处理：`/tmp/val_m71_comp` 与 `/tmp/val_m81_outage` 在提取上述日志后当场 `rm -rf` 清除；`loopback_cal.py` 默认 dry-run 覆盖 8 频段，`--execute` 未带 `--confirm-attenuated-loopback` 拒绝执行（exit code 2）。

---

## 0. 2026-11-28 Wave 2 · `/dev/shm` `loop=true` UB482 边界摸底 & Mi 10 `M2-2` 城市走停转弯

### 0.1 `/dev/shm` tmpfs 流式 (`loop=true`) 与 UB482 `M3-4` / `M3-5` / `M3-6` 实测

清理 `/dev/shm` 陈旧测试目录（释放至 `16G` 可用）后，后端 `quick_live` 路径自动落入 `/dev/shm/gnss_live_*`：

| 信号 | 参数 (`fs` / `gain` / 地点 / 模式) | `tx.log` underflows | UB482 (`COM5`) 结果 | 同步对照 / 结论 |
|---|---|---:|---|---|
| **GLONASS G1 C/A** | 10.0 Msps / 85 dB / Moscow / `loop=true` 150 s | **0–2**（较磁盘 `489` 大幅消除） | 解出 **6 条最新 `#GLOEPHEMA`**（PRN `39,47,48,49,54,55`, `toe=538218`），无 `OBSVMA` / PVT | 同期 **Mi 10 实现 8/8 星 3D Fix（`C/N0 49.7`, `HDOP 0.9`）**，证明 `/dev/shm` G1 射频正常，UB482 未在无 `reset` 缓存下出观测 |
| **Galileo E1** | 20.46 Msps 全 CBOC / 85 dB / Nairobi / `loop=true` 150 s | **5** | `#GALEPHEMA` PRN 26 刷新至 `toe=538800`，`OBSVMA=0` | 确认全带宽 CBOC 可触发 UB482 星历解码，观测输出仍待进一步查验 |
| **BeiDou B2I** | 4.092 Msps / 89.75 dB / Beijing / `loop=true` 120 s | **0** | `OBSVMA=0`，星历未新增 | 独立单发 B2I 未获 UB482 锁定 |
| **GLONASS G2 C/A** | 10.0 Msps / 85 dB / Moscow / `loop=true` 120 s | **0** | `OBSVMA=0` | 独立单发 G2 未获 UB482 锁定 |
| **Galileo E5b** | 20.46 Msps / 85 dB / Nairobi / `loop=true` 120 s | **5** | `OBSVMA=0` | 独立单发 E5b 未获 UB482 锁定 |
| **GPS L1 → L2C** | L1 60 s 热身 (`OBSVMA=6`, `vis=4`, `42.0 dB-Hz`) → L2C 2.046 Msps 120 s | **0** (L2C) | L2C 阶段 `OBSVMA=0` | 已有 GPS L1 星历/时间缓存后单发 L2C 仍未保持跟踪 |
| **BeiDou B3I** | 20.46 Msps / 89.75 dB / Beijing / `loop=true` 120 s | **1** | `OBSVMA=0` | 注意 `CONFIG SIGNALGROUP 2` 返回 `MISSING FIELD`（需双参数格式），B3I 频组尚未实际切换，留待补测 |

- 额外工程发现：UB482 `reset` 命令为读取 Flash 的热重启而非清空星历；且 `read_ub482_serial()` 查询 `#GLOEPHEMA`/`#BDSEPHEMA` 时 `0.7 s` 超时易漏包，已放宽至 **`1.3 s`**。

### 0.2 小米 Mi 10 (`e03e3272`) `M2-2` 城市走停 + 90° 转弯动态实测

按 `presets/scenes/urban_stop_and_go.json`（`car_city`, `route_hold_s=120`, 10 m/s → 停 20 s → 90° 转 6 m/s → 停 15 s → 12 m/s → 终点停 30 s，`duration_s=400`, `loop=false`）：

| 信号 | 城市路线 | 匹配 Fix 历元 | 末次水平误差 | 最大水平误差 | 末次 3D 误差 | 末次速度误差 | 结论 |
|---|---|---:|---:|---:|---:|---:|---|
| **Galileo E1** (`5.0 Msps`) | Nairobi | **58** | **3.8 m** | 12.1 m | 19.5 m | **−0.00 m/s** | ✅ **PASS**（5/5 used, `eph=419`, `C/N0 46.0`） |
| **BeiDou B1I** (`4.092 Msps`) | Beijing | **227** | **11.5 m** | 27.2 m | 42.0 m | **+0.00 m/s** | ✅ **PASS**（7/10 used, `eph=1624`, `C/N0 49.3`） |
| **GPS L1 C/A** (`2.5 Msps`) | Nairobi | 0 | — | — | — | — | 🟡 12 星 `C/N0 49.3`、`eph` 齐全但仅 1 颗有 `el`（见 0.3；`P0-1` 历书 `δi` 已修但手机未采用广播历书） |
| **GLONASS G1** (`10.0 Msps`) | Moscow | **361** | **2.5 m** | 18.3 m | 30.8 m | **+0.00 m/s** | ✅ **PASS**（8/8 FDMA 频点，`eph=361`，`C/N0 49.7`，`underflows=0`） |

- **2026-11-28 17:37Z GLO G1 复测（`loop=true` / `/dev/shm`，10 Msps / gain 85 / cn0 50 / `route_hold_s=150`，456 s）**：8/8 FDMA 频点全部 `used`，`underflows=0`、停止瞬间 `send_timeouts=2`；**361 个 truth 匹配历元**，末次水平 **2.5 m**、3D 30.8 m、速度 **+0.00 m/s**，手机终点 `55.76078,37.62729` 与轨迹终点一致 → **M2-2 GLO G1 PASS**。
- 额外修复发现：`--duration` 与 10 Hz 轨迹末端若仅差 `0.004 s`（如 `365.096 s` vs `365.1 s`），`gnss-sim` 会报 `trajectory ends at 365.096 s but --duration is 365.1 s`；在请求中显式指定齐整 `duration_s`（如 `400`）可由 `extend_hold()` 稳定对齐。
  - **后续（同日 Wave 3）**：已在 `backend/app/services/quick.py` 固化 `_align_route_duration()`：非流式路线按 `ceil(duration_s * 10) / 10` 向上对齐，并 `extend_hold(path, duration + 0.2)` 追加 0.2 s 静止尾段，不再要求操作者手工指定齐整时长；回归测试 `backend/tests/test_quick_stream_truth.py` 已覆盖 365.096 → 365.1（尾段 365.3）与用户时长 400（尾段 400.2）两条路径。

---

## 0.3 2026-11-28 GPS L1 冷启动长期无 Fix 根因：SF4/5 历书 `δi` 编码错误

同日为 `M2-2` 补测 GPS L1 时，连续 4 轮出现“星多、C/N0 足够、星历齐全，但始终 `fix=0 / used=0`”：

| 轮次 | 发射参数 | 手机统计 | 无 Fix 的关键观测 |
|---|---|---|---|
| 16:31 live 400 s | 2.5 Msps / cn0 48 / gain 87 / `/dev/shm` | 12 可见，C/N0 47.4，`eph=3787`、`alm=1680` | 仅 PRN 19/21/22 的 `el/az` 非 0（3 颗，<4） |
| 16:41 live 540 s（预热） | 同上 | 12 可见，C/N0 47.3，`eph=2870` | `el>0` 仍 ≤3 |
| 16:54 非流式 600 s | 2.5 Msps / cn0 50 / gain 85 | 12 可见/15 PRN，C/N0 48.9，`eph=4156` | 仍 `fix=0`；`el>0` 仅 1–2 颗 |
| 17:08 非流式 600 s · `start=09:30Z` | 同上，按 PRN 20 升起时隙 | 12 可见/21 PRN，C/N0 49.7，`eph=6169` | 终态仅 PRN 19/20 有 `el`，21/22 变 0，仍 <4 |

- **对照成功样本**：`2026-11-27 17:21` 的 GPS 600 s 路线在 **418 s** 首次 3D Fix，当时恰好 **PRN 19/20/21/22 四颗** 有 `el/az` 且 `usedInFix=true`；`truth.csv` 显示当日发射的 12 颗均在正仰角（8–63°），排除几何遮挡。
- **根因**：`crates/gnss-core/src/lnav.rs` 的 `almanac_words()` 把完整倾角 `i0/PI` 直接塞进 16-bit signed 的历书 `δi` 字段。IS-GPS-200 规定该字段为 `δi = i0 - 0.30` semicircles（LSB `2^-19`），完整 `i0≈0.305` 会 16-bit 环绕，导致所有自研历书轨道不可用；手机只对本地缓存历书中当时可见的少数 PRN 能算出方位/仰角，故常只有 1–3 颗可用，永远凑不满 4 星。
- **修复**：改为 `signed(eph.i0 / PI - 0.30, 2^-19, 16)`，新增单测 `gps_almanac_inclination_uses_delta_i_reference` 直接解包校验；`cargo test` 269 passed。
- **复测**：待服务器重建 `gnss-sim` 后按 `start=09:30Z`（PRN 19/20/21/22 同时在空）复跑，结果补记于本节。
- **δi 修复后复测（17:25Z，600 s，起始贴近实时 UTC）**：12 可见/25 PRN，`C/N0 49.3`，`eph=6768`，但**仍只有 PRN 19 给出 `el`**，`fix=0`。说明手机在 600 s 内未采用广播历书（25 页完整周期 = **750 s**），或高通 GNSS HAL 只使用本地缓存历书。按 2 次止损规则**停止继续修改 GPS 编码**；下一步用 `M2-1` 的 900 s 轮次验证“≥750 s 历书完整周期”假设，并保留 `GnssStatus` 原始记录。

---

## 0.4 2026-11-28 `M2-1` · Mi 10 跨分块 900 s 持续流

> **范围说明**：本节 900 s 数据是有效长稳验证结果；`LIVE_TX_CAP_S=1800 s` 只是防遗留进程的安全上限，不限制 900 s 轮次。

统一条件：`loop=true`、`/dev/shm`（`stream_storage=shm`）、`mode=route`、`preset=car_highway`（25 m/s，起点静止 120 s，终点停 30 s），手机飞行模式 + 位置开启，换星座前 `adb reboot`。

| 信号 | 参数 | TX / chunks | underflows | truth 匹配 | 末次水平 | 末次 3D | 速度误差 | 跨块 ±10 s Fix | 结论 |
|---|---|---:|---:|---:|---:|---:|---:|---|---|
| **BeiDou B1I** | 4.092 Msps / cn0 50 / gain 89.75 / Beijing 向东 17 km | 948.8 s / 8 | **1**（861.9 s 处，非边界） | **803** | **4.8 m** | 18.1 m | **+0.00 m/s** | 180/360/540/720 s 均 20/20，`used=8` | ✅ 定位 PASS；⛔ `underflows=1` 需补跑或说明 |
| **Galileo E1** | 5.0 Msps / cn0 48 / gain 85 / Nairobi 向东 18 km | 950.8 s / 9 | **0** | **811** | **2.2 m** | 19.1 m | **+0.00 m/s** | 150/300/450/600/750/900 s 均 20/20，`used=7–8` | ✅ **PASS** |
| **GLONASS G1** | 10 Msps / cn0 50 / gain 85 / Moscow 向东 14 km | 949.8 s / 16 | **0** | **849** | **7.2 m** | 20.9 m | **+0.00 m/s** | 70…910 s 每个 70 s 边界均 20–21/21，`used=8` | ✅ **PASS** |
| **GPS L1 C/A** | 2.5 Msps / cn0 50 / gain 85 / Nairobi | 930.5 s / 4 | **0** | 0 | — | — | — | — | ⛔ 12 星 C/N0 49.8，但 `eph=0`、`el=0`，950 s 无 Fix；GPS 长时尝试按止损结束 |

- BDS 合并 `truth.csv`：144,010 行 / **14,401 个唯一 UTC**（08 个 180 s chunk，边界无重复）。
- `send_timeouts=3`（停止瞬间）；`tx_sent_s≈948.8`，手机末次 Fix `39.90421972,116.60744982` 位于路线终点。
- GAL E1 / GLO G1 / GPS L1 结果续记于本表。
- **硬件阻塞（10:06Z）**：Mi 10 重启后 Windows 端 `adb devices` 为空且 PnP 无 USB 设备（仅剩 `Xiaomi Bus Enumerator`），需人工检查数据线/重启手机后继续；服务器已 `NO_TX`。

---

## 0.5 2026-11-28 `M3-6` Step 1 · UB482 GLO G1：实时星历/跟踪正常但伪距为负

零配置修改，只读采集（`receiver_probe.py ub482 --serial COM5` + 25/60 s 原始串口）：

| 阶段 | `GLOEPHEMA` | `$GLGSV` | `#OBSVMA` 观测数 | C/N0 | `#BESTPOSA` |
|---|---:|---:|---:|---:|---|
| 发射前（基线） | **0** | 0 | 0 | — | `INSUFFICIENT_OBS` |
| GLO G1 `loop=true` 10 Msps / 120 s | **8**（实时解码） | 8 星 | **8** | 46.8 | `INSUFFICIENT_OBS`，`svs=8`，`soln_svs=0` |

- 原始 `#OBSVMA`（每历元 8 条）示例：`psr=-40,614,994.595 m`、`adr=216,500,775.86 cycles`、`dopp=303.168 Hz`、`C/N0=47.64 dB-Hz`、`locktime=25.02 s`、`status=0x08191c24`。
- `status` 按 Table 1-62 解析：bit10（载波）与 bit12（伪距）均为 1，即接收机自认观测“有效”，但**伪距为负**（约 −40,600 km，恰为 2×20,300 km 量级），PVT 仍报 `INSUFFICIENT_OBS`。
- **与仿真真值逐星对比**：同一时段 `truth.csv` 的 GLO `range_m` 为 19.6–24.0 Mm；OBSVMA `|psr|` 正好约为其 **2 倍**（例：PRN14 真值 20.322 Mm → psr −40.615 Mm），且 `adr × λ` 等于 `|psr|`。即接收机测得的伪距被整体放大 2 倍（载波与伪距自洽），不是随机噪声或解析错位。
- 初判：GLO 星历为 live 解码、跟踪/观测存在，怀疑伪距/时标；**该初判已被下方 2026-11-29 复测修正**——负伪距只是锁定前瞬态，预热 55 s 后 PVT 正常。
- **2026-11-29 复测（关键修正）**：同一 GLO 信号发射 120 s，先预热 **55 s** 再采集 60 s，`receiver_probe ub482` 得到 **`SOL_COMPUTED/SINGLE`、`svs=8 / soln=8`、`55.75581491,37.61728554,113.84 m`、`GST RMS 3.54 m` → PASS**；同期 `OBSVMA=8`、`GLOEPHEMA=8`。
  - 另一次预热 80 s 后的原始 OBSVMA 显示 `psr=19.9–23.8 Mm`（与 truth 19.8–23.7 Mm 一致，正值），`adr` 为负，符合历史正常记录。
  - 因此 10:19 的“`psr≈−2×truth`”是**锁定建立前的瞬态/错误锁定**，不是稳定的伪距定义问题；UB482 GLO 需要约 55 s 预热后再判定，早期 `INSUFFICIENT_OBS` 不应作为硬件失败结论。
- **2026-11-29 E1 两次短测（止损）**：
  - 5.0 Msps / 预热 55 s：`GALEPHEMA=0`，`$G*GSV`/OBSVMA 均 0，`BESTPOSA=INSUFFICIENT_OBS`。
  - 20.46 Msps / 预热 85 s：仅 `GALEPHEMA=1`（实时解出 1 条），`OBSVMA=0`、0 可见星、无 PVT。
  - 结论：UB482 对自研 E1（CBOC/E1B+E1C）尚未建立稳定跟踪；按 2 次止损停止调参，转 QZSS/B3I 或接收机对比，不再盲改 E1 编码。

---

## 0.6 2026-11-29 Mi 10 TTFF / hAcc（今日 M2-1/M2-2 日志回放）

`python/ttff_bench.py` 以 `session_start.utc` 为锚点（因此 TTFF 为上限值），稳定窗 30 s：

| 信号 | 会话 | TTFF | hAcc P50 / P90 / Max |
|---|---|---:|---|
| BeiDou B1I | `m21_bds_b1i` 900 s | **33 s** | 8.92 / 10.40 / 16.26 m |
| Galileo E1 | `m21_gal_e1` 900 s | **82 s** | 5.46 / 14.51 / 33.66 m |
| GLONASS G1 | `m21_glo_g1` 900 s | **59 s** | 3.79 / 4.00 / 5.87 m |
| GLONASS G1 | `m22_glo_g1` 走停转弯 | **61 s** | 3.79 / 4.76 / 7.09 m |

- 结果 JSON：`out/ttff_bench/m21_bds.json`、`m21_gal.json`、`m21_glo.json`、`m22_glo.json`（非 Git）。
- 结论：BDS/GAL/GLO 冷启动 TTFF 均 < 120 s 门禁；GPS 未进入统计（长时无 Fix 已止损）。M2-3 的 4×10 批量统计仍需专项冷启动轮次。

---

## 0.7 2026-11-29 M2-4 · GPS LNAV 离线逐 bit 审计（未发射、未改码）

对照 IS-GPS-200 对 `crates/gnss-core/src/lnav.rs` 做静态审计：

| 区域 | 字段 | 结论 |
|---|---|---|
| SF1 W3 | WN(10) / L2 codes(2) / URA(4) / health(6) / IODC MSB(2) | ✅ 位宽与 LSB 一致 |
| SF1 W4–W10 | L2P、TGD(2⁻³¹)、toc(16 s)、af2(2⁻⁵⁵)、af1(2⁻⁴³)、af0(2⁻³¹) | ✅ 一致 |
| SF2 | IODE、Crs、Δn、M0、Cuc、e(2⁻³³)、Cus、√A(2⁻¹⁹)、toe、fit、AODO | ✅ 一致（W10 22-bit 右对齐正确） |
| SF3 | Cic、Ω0、Cis、i0、Crc、ω、Ω̇、IODE、IDOT | ✅ 一致 |
| SF4/5 历书 | `δi = i0 − 0.30` semicircles | ✅ 已由 `P0-1` 修复，并有解包单测 |

- **候选根因（待短采验证）**：`bit_at()` 的 page 序列为 `(frame_index + PRN) mod 25 + 1`，每颗星每帧只发 1 个 SF4/5 历书页，因此单星 **page18/25 约每 25 帧（750 s）才出现一次**；而 `SIGNAL_ENGINE_GUIDE.md` 要求“每 30 s 帧都含可解 page18/25，否则手机冷启动极慢或 `eph=0`”。
- 现状：SF1–3 每帧都在播，理论上 30–60 s 可解星历；但 2026-11-28/29 的 Mi 10 GPS 长采出现 `eph=0`，与 page18/25 稀疏、接收机等待 UTC/iono 校验的行为吻合。
- **下一步（M2-4 规定）**：批跑结束后仅做 **1 次 ≤150 s GPS L1 短采 + `adb logcat`**，确认高通 HAL 是否因 page18/25/UTC 缺失而拒收；在拿到 logcat/单元测试证据前**不修改 LNAV 编码**。

---

## 0.8 2026-11-29 M2-3 自动冷启动批测（部分完成）

`python/ttff_runner.py`：每轮 `adb reboot` → 静态 `loop=true` 发射 → GNSScope 190 s 采集 → `try/finally quick/stop` → 按 TX 起始 UTC 计 TTFF；连续 2 轮 >150 s 止损。

| 信号 | 尝试 | Fix | no_fix | 基础设施 error | TTFF P50 / P90 / Min / Max |
|---|---:|---:|---:|---:|---|
| **BeiDou B1I** | 10 | **10** | 0 | 0 | **61.2 / 67.0 / 44.8 / 75.0 s** |
| **Galileo E1** | 10 | **9** | 1 | 0 | **89.6 / 107.3 / 60.0 / 107.5 s** |
| **GLONASS G1** | 10 | **10** | 0 | 0 | **58.8 / 68.7 / 48.4 / 68.8 s** |

- 合计 **29/30 = 96.7%**，达到 ≥95% 门禁；所有 Fix 轮 TTFF <120 s（GAL run9 首轮 179.7 s 已通过补跑替换为 76.8 s）。
- GAL run1 两次冷启动均 no_fix（190 s 内），其余 BDS/GAL/GLO 全部成功；无“连续 2 轮 >150 s”止损。
- 中途 Mi 10 USB 掉线一次，`--resume` 重试 error 轮后完成；GAL run1 的 no_fix 为真实冷启动失败，不计为基础设施错误。
- 原始结果：`out/ttff_runner_full/results.json` / `results.csv`（非 Git）。

---

## 0.9 2026-11-29 M2-4 · GPS L1 150 s 短采 + logcat（仅一次）

条件：静态 Nairobi，2.5 Msps / cn0 50 / gain 85，`loop=true`，150 s 采集；`adb logcat -c` 后全程抓 logcat。

| 指标 | 结果 |
|---|---|
| 可见 GPS | 12–13 颗，C/N0 max **49.7** |
| `eph=true` | 60 s 后 11 颗，末态 **12 颗** |
| `alm=true` | 末态 **12 颗** |
| `el>0` | **0 颗** |
| `usedInFix` / `fix` | **0 / 0** |
| logcat `GnssHAL`/`Izat`/`GnssNavigationMessage` | 无拒收/错误记录 |

- 结论：**SF1–3 星历可正常解出**，`eph/alm` 标志均为 true，但高通 HAL 既不算方位/仰角，也不把任何星用于定位；不是电文位级编码错误（`δi` 已修，SF1–3 审计通过）。
- 符合“商业基带/HAL 对合成星历的可用性判定”特征；按任务止损规则**不再修改 LNAV 编码**，GPS 保持“历史 600 s 基线 + 当前 HAL 限制”结项。
- 证据：`out/m24_gps/pull/logs/session_20261129_142354.ndjson`、`out/m24_gps/logcat.txt`（非 Git）。

---

## 0.10 2026-11-29 M3-5 · UB482 主→副频短间隙交接

工具：`python/ub482_handover.py`（只读 OBSVMA，不发任何接收机命令）。

| 组合 | 主频预热 | 实测 gap | 主频有效历元 | 副频有效历元 | 结论 |
|---|---:|---:|---:|---:|---|
| **G1 → G2** | 75 s | **13.659 s** | 4（PRN40） | **16（7 颗：39/40/41/48/49/50/57）** | ✅ **副频被带起** |
| B1I → B3I | 60 s | 10.812 s | 0 | 0 | 主频未起，无效轮 |
| B1I → B3I | 90 s | 11.201 s | 0 | 0 | 主频仍未起，无效轮 |
| L1 → L2C | 65 s | 28.862 s | 0 | 0 | 主频未起，无效轮 |

- G2 副频观测的 `psr` 为 **+19.4～23.4 Mm**（正常正值），说明交接后观测链路可用。
- G1 主频首历元 `psr` 仍出现负值（锁定前瞬态），但后续副频正常。
- B1I/L1 在主频阶段 0 观测：接收机在前序 GLO 会话后未在 60–90 s 内重新捕获 BDS/GPS，或单台 B210 的副频生成间隙（10.8–28.9 s）过长。
- 结论：**“主频伴随后可出副频观测”在 G1→G2 上成立**；B3I/L2C 需要更长的接收机静置/预热或 `M6-2` 双 LO 同时发射，不能据此改 GLO/BDS/GPS 编码。全程未执行 `CONFIG SIGNALGROUP`/`freset`/`saveconfig`，结束 `NO_TX`。

---

## 0.11 2026-11-29 M4-1 · GNSS-SDR 动态批量验证（10 信号）

脚本：`scripts/validate_dynamic_batch.sh`（120 s 静态 + 15 m/s 加速/90° 转弯，逐信号生成→验证→删除 IQ）；门禁：末点 3D ≤100 m 且跟踪位移 ≥1000 m。

| 信号 | 动态结果 | 跟踪位移 | 末点 3D | 备注 |
|---|---|---:|---:|---|
| GPS L1 C/A | ✅ PASS | 1338 m | 9.8 m | |
| GPS L2C | ✅ PASS | 212831 m* | 17.2 m | *PVT 含离群，末点正常 |
| GPS L5 | ⛔ FAIL | 136542 m* | 338.8 km | 末点严重离群/失锁 |
| GLONASS G1 | ✅ PASS | 1333 m | 13.6 m | |
| GLONASS G2 | ✅ PASS | 1337 m | 4.9 m | |
| BeiDou B1I | ⛔ FAIL | 256 m | 1137 m | PVT 未随轨迹北移 |
| BeiDou B2I | ✅ PASS | 1266 m | 51.4 m | 基带等效链 |
| BeiDou B3I | ⛔ FAIL | 1804 m | 688.8 m | 北向滞后；已修 `--beidou-b3i` 生成参数 |
| Galileo E5a | ⛔ FAIL | 1.21 Mm* | 1.41 Mm | 末点离群；尾 10% 中位 70 m |
| Galileo E5b | ✅ PASS | 1941 m | 14.2 m | |

- 加上此前已 PASS 的 Galileo E1，动态合计 **7/11**；4 项保留 `partial`，未放宽 100 m 门禁。
- BDS B3I 首次为 `generation rc=1`（缺 `--beidou`），修复后重跑仍动态 FAIL；BDS B1I/L5/E5A 为 PVT 离群或跟踪滞后，属接收链/动态参数问题，需后续单独调 PLL/DLL 或轨迹速度。
- 原始日志：服务器 `out/gnss_sdr_dyn/results.ndjson` 与各信号 `validate.log`（非 Git）；单次 IQ 已删除。

---

## 0.12 2026-11-29 M3-5 Part B · Galileo / QZSS 离线 ICD 审计（未发射、未改码）

对照 Galileo OS SIS ICD v2.1 与 IS-QZSS-PNT，只读检查实现：

| 检查项 | 实现位置 | 结论 |
|---|---|---|
| E1B/E1C CBOC(6,1,1/11) 分量符号 | `gnss-synth/src/plan.rs` `Subcarrier::CbocB/C` | ✅ E1B = α·sc(1.023) + β·sc(6.138)，E1C = α·sc(1.023) − β·sc(6.138) |
| CS25 二次码长度/极性/100 ms 对齐 | `galileo_codes.rs::e1c_secondary`；`plan.rs` `GalileoPilotSecondary { chip_ms: 4.0 }` | ✅ 25 chips，逻辑 1→−1/0→+1，25×4 ms = 100 ms 周期 |
| I/NAV 页同步字 | `galileo.rs::INAV_SYNC = 0101100000` | ✅ 与 ICD 10-bit 同步模式一致 |
| I/NAV 奇偶页/30 s 页序 | `page_symbols()`、`E1_WORD_ALLOCATION`、奇偶页 SSP | ✅ 2 s 页、30 s 循环、even/odd part 450/500 symbols 结构正确 |
| SISA | `GalileoEph::sisa_index()` 8-bit | ✅ 按米值映射到 8-bit SISA |
| DVS / HS | `galileo.rs` Table 44 布局：E5b_HS@67、E1B_HS@69、E5b_DVS@71、E1B_DVS@72 | ✅ RINEX health 位掩码映射正确 |
| QZSS PRN 193–202 C/A 码 | `ca.rs::QZSS_INITIAL_G2` / `ca_code_qzss()` | ✅ 按 IS-QZSS-PNT Table 3.2.2-2 初始 G2，非 GPS 1–10 码 |
| QZSS 健康字/告警位 | `lnav.rs` QZSS 历书页 health=0；HOW alert/A-S=0 | ✅ 台架默认健康；`--qzss-ignore-health` 仅影响星历健康 |
| QZSS PRN/Doppler 映射 | truth/QZSS 193–202；UB482 `#GPSEPHEMA` 记 34/35 | ✅ 映射与观测一致；UB482 无 PVT 属接收机侧行为 |

- **结论**：未发现 Galileo E1 CBOC/CS25/I-NAV 或 QZSS L1 C/A 的明确比特级 ICD 违规；UB482 E1/QZSS 的 `OBSVMA=0` 不能由这些字段解释。按任务要求**不修改已通过 GNSS-SDR/Mi 10 的编码**，后续只做接收机/射频侧对比。
- 无新增测试（纯审计）；原始代码位置见上表。

---

## 0.13 2026-11-29 M4-1b · 平滑轨迹重跑 5 信号

平滑轨迹（余弦加速/15 s 转弯/减速）重跑 M4-1 的 5 个关注信号；门禁保持末点 3D ≤100 m、起末位移 ≥1000 m、与 truth 终点偏差 ≤100 m。

| 信号 | 15 m/s 结果 | tracked / expected 位移 | 末点 3D | 8 m/s 对比 |
|---|---|---:|---:|---|
| BDS B1I | ✅ PASS | 1231.9 / 1209.7 m | 78.4 m | — |
| GPS L2C | ✅ PASS | 1868.4 / 1842.5 m | 40.8 m | — |
| GAL E5A | ✅ PASS | 1843.4 / 1842.5 m | 22.2 m | — |
| GPS L5 | ⛔ FAIL（PVT 离群 731 km） | 643424 / 1842.5 m | 731.6 km | ✅ `validate_iq.sh PASS`：960.9 / 982.7 m，末点 **26.2 m** |
| BDS B3I | ⛔ FAIL（北向滞后） | 1471.4 / 1842.4 m | 784.2 m | ✅ `validate_iq.sh PASS`：969.4 / 982.7 m，末点 **21.6 m** |

- **结论**：BDS B1I 与 GAL E5A 已由平滑轨迹修复为 15 m/s PASS；GPS L5/BDS B3I 在 8 m/s 下 `validate_iq.sh` PASS 且与期望位移偏差 <25 m，说明是窄带/高动态跟踪速度上限，不是编码错误。
- 低速 8 m/s 的期望位移本身仅 982.7 m，故绝对 1000 m 门禁不适用于该对比；未修改脚本门禁、未删除原始日志。
- M4-1 最终：**15 m/s 严格门禁 9/11 PASS**；L5/B3I 保留 partial，附 8 m/s 证据。
- 原始结果：服务器 `out/gnss_sdr_dyn_m41b/results.ndjson` 与 `out/gnss_sdr_dyn_m41b_s8/results.ndjson`（非 Git）；IQ 已删除。

---

## 1. 2026-11-28 · 屏蔽箱双接收机联动实测（Mi 10 + UB482 `COM5`）

在同一屏蔽箱安全射频环境下，先以 `receiver_probe.py ub482` 新增 `COM5` 串口支持（含 `reset` 清缓存、`#OBSVMA`/`#BESTPOSA`/`#*EPHEMA` 解析），随后串行发射 5 个主频信号并同步双端采集：

| 信号 | 参数 (`fs` / `gain` / 地点) | 小米 Mi 10 (`e03e3272`) 结果 | UB482 (`COM5`) 结果 | 核心发现与诊断 |
|---|---|---|---|---|
| **GPS L1 C/A** | 2.5 Msps / 85 dB / Nairobi | 11 星可见，C/N0 45.1，**`eph=616`**, `alm=116`，140 s 未收敛 | ✅ **3D Fix** (`SOL_COMPUTED` 8/8 星，C/N0 42.0，**3D 误差 5.2 m**，`GST 1.67 m`) | 确认 UB482 + Mi 10 双端均进入屏蔽箱收星；Mi 10 跨城需要更多冷启动时间或清 aiding |
| **BeiDou B1I** | 4.092 Msps / 89.75 dB / Beijing | ✅ **3D Fix** (`9/12 used`, C/N0 50.3, `eph=705`, **3D 误差 14.8 m**) | ✅ **3D Fix** (`6/6 used`, C/N0 45.0, **`#BDSEPHEMA=6`**, **3D 误差 4.2 m**, `GST 3.96 m`) | 最新 `main` 已直接打通 UB482 B1I 独立 3D Fix（此前 `INSUFFICIENT_OBS` 已被 BDT 修复解决，暂无需改 `TGD1`） |
| **Galileo E1** | 5.0 Msps / 85 dB / Nairobi | ✅ **3D Fix** (`4/6 used`, C/N0 45.2, `eph=84`, **3D 误差 24.7 m**) | ⛔ 无 Fix (`OBSVMA=0`)，但解出 **`#GALEPHEMA` PRN 26/33 (`toe=534300`, `FINE` 时标)** | 5.0 Msps 使 UB482 成功解出 I/NAV 星历与 FINE 时间；该轮 `tx.log` 有 `6` 次 underflow / `2` 次 `send_timeout` |
| **GLONASS G1** | 10.0 Msps / 85 dB / Moscow | ✅ **3D Fix** (`7/8 used`, 8 FDMA 频点全通, C/N0 49.5, **3D 误差 24.9 m**) | 🟡 **6/6 跟踪 + 解算出坐标**（`GSA fix=3`, `HDOP=1.4`, `#GLOEPHEMA=2`, `55.75575, 37.61720`，平面 ~8 m），被标 **`VARIANCE`** | `loop=false` 从 `runs/` 磁盘读 10 Msps 导致 **`489` 次 underflow** (`avg=8.409 Msps`)，拉大方差触发 `VARIANCE`；需改 `/dev/shm` 重测 |
| **QZSS L1 C/A** | 2.5 Msps / 85 dB / Tokyo (`qzss_ignore_health`) | ✅ 频段 PASS（`QZS` 5 PRN，`seen=316`, C/N0 49.8；`eph=0`） | ⛔ 无 Fix (`OBSVMA=0`)，但在 `#GPSEPHEMA` 中解出 **PRN 34/35 (`a=4.22e7 m`, `e=0.0755`, `toe=535136`)** | 证实 UB482 将 QZSS 194/195 映为 PRN 34/35 且能解码 LNAV 星历；未形成 PVT（仅 2 颗解出 + 非 `/dev/shm` 流偶发 underflow） |

关键工程发现：
- **非持续模式 (`loop=false`) 磁盘 I/O 风险**：今日全部 5 轮 `loop=false` 从 `runs/` 磁盘直读均出现 `send_timeouts=2` 与 `underflows=3..489`（10 Msps 达 489 次）；而历史 `loop=true` 走 `/dev/shm` tmpfs 保持 `underflows=0`。后续高采样率/精准定位验证应尽量先将 `rf.iq` 放入 `/dev/shm` 或使用 `loop=true`。
- **UB482 QZSS 存储号段**：`#GPSEPHEMA` 内 PRN `34` / `35` 对应 QZSS PRN `194` / `195`（半长轴 42,158–42,169 km，偏心率 0.075）。

### 1.1 早先 UB482 串口空载基线诊断 (`COM5 @ 115200`)

直接连接本机 `Prolific USB-to-Serial Comm Port (COM5, VID:PID=067B:2303)` 查询读数：

- **`#VERSIONA`**：`"UB482","R3.00Build20655","B123G12R12E15bS1Z12-HRBMDFS0011N1-S20-P20-A3L:2121/Jan/4","2330320000023-GN1201202700918","2071261863753","2019/Aug/27"`
  - 证实授权覆盖：BDS B1/B2/B3、GPS L1/L2、GLO G1/G2、GAL E1/E5b、SBAS S1、QZSS L1/L2。
- **`mask`**：`$CONFIG,MASK,MASK -0.000000*3D` —— 未屏蔽任何星座/信号，推翻早先“被 mask 锁死”的猜测。
- **`mode`**：`#MODE,98,GPS,UNKNOWN,0,0,0,0,18,504;mode rover,HEADINGMODE FIXLENGTH*51`。
- **`config signalgroup`**：返回 `$command,config signalgroup,response: PARSING FAILD MISSING FIELD,*0D`（指令存在，需传参，对应手册注释中 BDS B1I/B2I vs B1I/B3I 频组切换）。
- **`antennaa` & `bestposa`**：`#ANTENNAA,...,;OFF,OFF,OFF,0`；`#BESTPOSA,...,;INSUFFICIENT_OBS,NONE,...`；`loglist` 显示 `COM1`、`ICOM1`、`ICOM2` 均已开启 `OBSVMA` 与 `GNGGA/GPGGA/GNGSA/GNGSV` (1 Hz)。
- **`gpsephema / bdsephema / galephema / gloephema`**：NVM 中缓存有 **17 条旧 GPS 星历（PRN 1,2,3,4,7,8,9,10,16,17,23,25,26,27,28,29,30；Week 2446）**；其余三个系统当前为空。

> **排查结论**：UB482 未在固件层面屏蔽 BDS/GAL/GLO/QZSS。后续重点排查：1) RF 是否接入 `ANT1`；2) 测试非 GPS 前发 `reset` 清旧缓存；3) BeiDou B1I `BeidouEph::as_ephemeris()` 硬编码 `tgd: 0.0` 与 D1 子帧 1 广播真实 `tgd1` 不一致导致的 RAIM `INSUFFICIENT_OBS` 假设；4) Galileo E1 提升采样率至 `≥5.0 Msps`；5) 首次实测 GLONASS G1 与在线重测 QZSS。

---

## 2. 2026-11-27 · 小米 Mi 10 (`e03e3272`) 600 s 单系统路线实测

方法：非 loop 单次生成 600 s IQ（附 `truth.csv`），B210 传导发射，`phone_validate.py --truth ... --truth-tolerance-m 50 --truth-speed-tolerance-mps 2`。

| 信号 | 场景地点 | 匹配 Fix 历元 | 末次水平误差 | 末次 3D 误差 | 速度误差 | 结论 |
|---|---|---:|---:|---:|---:|---|
| **GPS L1 C/A** | Nairobi (`-1.2864, 36.8172`) | 5 | 4.7 m | 32.9 m | −0.02 m/s | ✅ PASS |
| **Galileo E1** | Nairobi | 333 | 1.0 m | 25.8 m | +0.02 m/s | ✅ PASS |
| **BeiDou B1I** | Beijing (`39.9042, 116.4074`) | 272 | 9.3 m | 10.8 m | −0.12 m/s | ✅ PASS（需先 `adb reboot`） |
| **GLONASS G1** | Moscow (`55.7558, 37.6173`) | 196 | 8.4 m | 23.3 m | −0.88 m/s | ✅ PASS（静态 7 used / C/N0 50.6） |

重要发现：
- **跨星座状态卡死**：Galileo E1 → BeiDou B1I 首轮 600 s 可见 11–13 颗 C/N0 49.7 但 `eph=0 / used=0`（同一时段 IQ 在 GNSS-SDR 2374 PVT PASS）；`adb reboot` 后同一信号重跑立即 272 历元 PASS。
- **副频与不支持频点（2026-11-27）**：
  - GLONASS G2（Moscow, 200 s）与 BeiDou B2I（Beijing, 200 s）在 Mi 10 上分别 1246 MHz / 1207.14 MHz 完全不可见（手机硬件不支持）。
  - GPS L5 / Galileo E5a / BeiDou B2a（20.46 Msps, USB3 `underflows=0`）单发在 Mi 10 上未捕获 1176.45 MHz（需主频同时在播辅助，单台 B210 共 TX LO 无法实现）。
  - QZSS L1 C/A（Tokyo `35.6762, 139.6503`）：经 `826637b` 回退选星修复后东京可见 6 颗发播，Mi 10 见 3 颗、C/N0 最高 54.5，但 QZSS-only 仍 `eph=0 / used=0`（单系统未适配）；`--with-gps` 诊断组合可得 QZS 3/3 used + 3D Fix（不计入单系统）。

---

## 3. 2026-11-25 ~ 2026-11-27 · GNSS-SDR 文件级验收 (11/16 PASS)

使用 `scripts/validate_iq.sh` 对生成的 `sc16` IQ 文件进行离线软件接收机验证：

| 信号 | 采样率 (Msps) | 跟踪星数 / 特性 | PVT 个数 | 末次 3D 误差 | 关键配置修正常识 |
|---|---:|---|---:|---:|---|
| **GPS L1 C/A** | 2.5 | 7+ 颗 | 连续 | ~10 m 级 | 基线模板 `gnss-sdr_GPS_L1_ishort.conf` |
| **GPS L2C** | 2.046 | 6 颗 (CM, C/N0 42.6) | 3904 | 26.9 m | 采集多普勒步长需 10 Hz（避免 PLL 拉偏） |
| **GPS L5** | 20.46 | 5 颗 (I5/Q5 CNAV) | 1495 | 80.3 m | `Tracking_L5.extend_correlation_symbols=10` |
| **Galileo E1** | 2.5 | 5+ 颗 (静态 + 动态均 PASS) | 连续 | ~10 m 级 | 4 ms 码周期累计偏移 + Word 7–10 历书已保存 |
| **Galileo E5a** | 20.46 | 8 颗 (CS100 + 30 页 F/NAV) | 900 | 12.8 m | `Tracking_5X` F/NAV 解调 |
| **Galileo E5b** | 20.46 | 6 颗 (I/NAV 复用) | 586 | 36.5 m | 启用 PVT averaging |
| **BeiDou B1I** | 4.092 | 7–12 颗 (D1 + 72 页历书) | 2374–3209 | 22.2 m | BDT `toe` 17-bit + `AmEpID=3` 解出扩展历书 SV31 |
| **BeiDou B2I*** | 4.092 | 12 颗（**B1I 基带等效**） | 1929 | 66.7 m | 2D 18.2 m；仅代表基带，1207.14 RF 待 UB482 |
| **BeiDou B3I** | 20.46 | 7 颗 (D1/NH20) | 3784–6956 | 11.4 m | `Tracking_B3.extend_correlation_symbols=20` |
| **GLONASS G1** | 10.0 | 6 颗 (FDMA 1602 中心) | 4155 | 10.1 m | 2D 2.0 m；垂直 −10 m 为 PZ-90/WGS84 未做 Helmert 正常现象 |
| **GLONASS G2** | 10.0 | 7 颗 (FDMA 1246 中心) | 7275 | 25.9 m | 2D 1.1 m；`2G` 链 |

- **自检信号（无 GNSS-SDR 接收链）**：`GPS L1C`、`BeiDou B1C`、`BeiDou B2a`、`BeiDou B2b`、`QZSS L1 C/A` 均通过 `gnss-core`/`gnss-synth` 编码与往返解码自检单元测试（含 B2b GF(64) LDPC 7/7 帧与 B1C FFT 峰值/中值 17）。

---

## 4. 2026-11-26 · UB482 早期 TCP 测试与故障快照

- 测试点 `37.678960554, -87.388600711, 1795 m`（TCP `5001/5002`）：
  - `04:44–04:48 UTC` GPS L1 C/A：`2.5 Msps / MCR 40 / gain 85`，**10 星 / 3D Fix / C/N0 42 / 3D 误差 24 m**；
  - `04:41–04:44 UTC` GPS L2C：`2.046 Msps / MCR 40.92`，0 星；
  - `04:48–04:58 UTC` Galileo E1：`2.5 Msps / MCR 40`，0 星；
  - `04:59–05:10 UTC` BeiDou B1I：`4.092 Msps / MCR 40.92`，**8 星 C/N0 45–47 / `BDGSA 3D`**，GGA quality=0，`BESTPOSA=INSUFFICIENT_OBS`；
  - `05:12 UTC` 之后 GPS/B1I 复测均 0 星，`#ANTENNAA` 返回 `OFF,OFF,OFF,0`（天线/射频线已断开）。
  - 同时期 B210 曾意外降级为 USB 2.0 (480M) 导致 20.46 Msps 丢样，**已于 2026-11-26 晚恢复 USB 3.0 `5000M`**（20.46 Msps 实测 `underflows=0`）。
