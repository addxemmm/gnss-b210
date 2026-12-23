# 测试与验证标准操作规程 (`VALIDATION_SOP.md`)

**简体中文** · [English](VALIDATION_SOP.en.md)

> 更新：2026-12-03。本 SOP 覆盖三条接收验证链：**GNSS-SDR（文件级）**、**Xiaomi Mi 10（历史验收 + 轻量旁路 `phone_sidecar.py`）**、**Unicore UB482（串口 `COM5` / TCP `5001` 主验收板）**，全栈门禁脚本为 `./scripts/check_all.sh`。

---

## 1. GNSS-SDR 文件级验证 (`scripts/validate_iq.sh`)

只读 IQ 文件，不打开 USRP、不发射 RF。模板位于 [`../../presets/gnss-sdr/`](../../presets/gnss-sdr/) 与 `/usr/share/gnss-sdr/conf/`。

```bash
cd /home/emba/workspace/gnss/app

# 示例 1：Galileo E1 静态文件验证（自动读取同目录 truth.csv）
scripts/validate_iq.sh /tmp/val/gal_e1/rf.iq GAL_E1 2500000 \
  --lat -1.2864 --lon 36.8172 --alt 1795

# 示例 2：GPS L5 / BeiDou B3I 需指定 PRN 列表以加速扫描
scripts/validate_iq.sh /tmp/val/b3i/rf.iq BDS_B3I 20460000 \
  --prns 14,19,21,22,31,34,35,42 --truth /tmp/val/b3i/truth.csv
```

- **PASS 条件**：`gnss-sdr` 返回 0、存在至少 1 个 PVT、最终历元及最新 TOW 历元 3D 误差均在 `--tolerance-m`（默认 100 m）以内。
- **10 m 内高精度 A/B 判读注意（`M15-1` 发现）**：`scripts/validate_iq.sh` 从 GNSS-SDR INFO 日志解析经度时仅保留 3 位小数（如 `116.407` vs 真值 `116.4074`，在 39.9°N 固定制造 `E −34.2 m` 量化伪影）；比较大气模型开关等亚 10 米误差收敛时，应直接从控制台 6 位小数 PVT 行或 `PVT.dump` 重算 ENU（脚本 PASS/FAIL 结论仍有效）。
- **自检信号**（`GPS_L1C`、`BDS_B1C`、`BDS_B2A`、`BDS_B2B`、`QZSS_L1CA`）：GNSS-SDR 0.0.19 无接收链，脚本明确返回 `SELF-CHECK ONLY`（退出码 2/3），改为跑 `cargo test -p gnss-core`。

---

## 2. 小米 Mi 10 真机验证 (`python/phone_validate.py`)

### 2.1 测试前准备（必做）
1. **安全链路**：B210 TX0 → ≥40 dB 衰减 → 屏蔽箱/近距离耦合（禁空口）。
2. **手机状态**：飞行模式（关蜂窝/Wi-Fi/蓝牙辅助定位），仅打开位置信息。
3. **跨星座必重启**：如果上一轮测了别的星座（如 GAL → B1I），先执行：
   ```powershell
   adb -s e03e3272 reboot
   adb -s e03e3272 wait-for-device
   ```

### 2.2 一键采集与判定
```powershell
# 1) 链路与锁屏采集自检（纯可见性/C/N0 判定）
python python/phone_validate.py --serial e03e3272 --seconds 60 --tag smoke_gps --screen-off \
  --band-only --require GPS:1575.42 --min-cn0 15

# 2) 带 truth.csv 的静态/动态端到端定位精度判定
python python/phone_validate.py --serial e03e3272 --seconds 920 --screen-off \
  --tag m2_1_b1i --truth path\to\truth.csv \
  --truth-tolerance-m 50 --truth-speed-tolerance-mps 2 --json-out logs\m2_1_b1i.json
```

- 链路增益与推荐采样率：近场安全基线默认 `gain=45 dB`，现屏蔽箱 + ≥40 dB 衰减传导链实测须使用 **`gain=85 dB`**（B1I 900 s 用 **`89.75 dB`**；见 3.5）。核心采样率与星数：`GPS L1` (`2.5 Msps / MCR 40`)、`GAL E1` (**`5.0 Msps / MCR 40 / gal_max_sat=12`**，兼容 UB482 2019 固件)、`BDS B1I` (`4.092 Msps / MCR 40.92 / C/N0 50 / bds_max_sat=10`)、`GLO G1` (`10 Msps / MCR 40 / C/N0 50`)。
- **多段路线时长对齐**：`P0-0` 已固化 `_align_route_duration()`（0.1 s 向上对齐 + 0.2 s `extend_hold`），无需再手工凑整；若排查旧版本仍可显式传 `"duration_s": 400`。
- **拉取手机最新会话对表真值命令**：
  ```powershell
  python python/receiver_probe.py phone --log path\to\pulled\logs --latest 2 --since "2026-11-28 06:00:00" `
    --truth path\to\truth.csv --truth-tolerance-m 30 --truth-speed-tolerance-mps 2.5 --json-out out\report.json
  ```

### 2.3 TTFF / hAcc 基准 (`python/ttff_bench.py`)

`M2-3` 冷启动统计工具，直接读取 GNSScope NDJSON，不需要额外依赖：

```powershell
python python/ttff_bench.py --log path\to\pulled\logs --tag gps_l1_01 `
  --start "2026-11-28 09:00:00 UTC" --stable-s 30 `
  --json-out out\ttff_bench\gps_l1_01.json --csv-out out\ttff_bench\gps_l1_01.csv --max-ttff-s 120
```

- `--start` 为发射起始 UTC；省略时回退到 `session_start.utc`，再回退到首个 `state.utc`，并在 `anchor_source` 中标注。
- TTFF 以首个 `fix>=3`（缺字段时才看 `solution=="3d"` / `location_fix` / `gga_fix`）为准；hAcc 取首 Fix 后 `--stable-s` 窗口内 `location.hacc_m` 的 P50/P90/Max，缺失字段返回 `null` 并给出原因。
- 退出码 0 表示所有选中会话均 Fix 且不超过 `--max-ttff-s`，1 表示失败；4 信号 × 10 次冷启动汇总写入 `out/ttff_bench/`（不入库）。

### 2.4 GNSS-SDR 动态批跑 (`scripts/validate_dynamic_batch.sh`)

```bash
ssh gnss-b210 'cd /home/emba/workspace/gnss/app && \
  ./scripts/validate_dynamic_batch.sh \
  --signals BDS_B1I,GPS_L5,GAL_E5A,BDS_B3I,GPS_L2C \
  --work /tmp/val_dyn --out out/gnss_sdr_dyn'
```

- 每个信号生成 120 s 静态 + 平滑加速/90° 转弯/减速动态 IQ；脚本从 `First fix` 到 `Last fix` 计算**跟踪位移**，要求 ≥1000 m 且末点 3D ≤100 m，逐信号删除 `rf.iq`。
- 高动态仍滞后时可设 `SPEED_MPS=8 ./scripts/validate_dynamic_batch.sh --signals <sig>` 做低速对比（同一信号最多 2 次，保留原始日志）。
- 结果写 `out/gnss_sdr_dyn/results.ndjson`；不含任何 TX 操作，可随时离线复跑。

---

## 3. Unicore UB482 硬件验证（本地串口 `COM5` / TCP `5001`）

### 3.1 物理与模式检查
- **端口**：USB 转串口连接 Windows 本机 **`COM5 @ 115200`**（或直连网口 `192.168.100.237:5001` NMEA / `5002` 命令）。
- **射频口**：传导衰减输出通过 DC Block 接入 UB482 **主天线口 `ANT1`**（勿插从口 `ANT2`）。
- **配置保护规范**：**禁止发 `freset` 或 `saveconfig`**。`reset` 为硬件重启并重载 NVM Flash 星历。**禁止执行 `CONFIG SIGNALGROUP`**：它是 Nebulas-IV（UM980/982）命令，UB482 无只读查询、修改会自动保存并可能重启，且所有频组都含 B3I，不能用于本项目的信号开关。

### 3.2 探针运行命令
```powershell
# 读当前配置/天线/NMEA/星历状态（只读诊断脚本）
python ..\ub482\ub482_serial_probe.py

# 使用通用串口探针（COM5 @ 115200；已内置 1.3 s 星历查询窗与 QZSS PRN>=33 归类）
python python/receiver_probe.py ub482 --serial COM5 --baud 115200 --seconds 120 `
  --expect-lat 39.9042 --expect-lon 116.4074 --expect-alt 50 --tolerance-m 100 `
  --save out\ub482.nmea --json-out out\ub482.json

# 或通过局域网 TCP 5001
python python/receiver_probe.py ub482 --seconds 30 `
  --expect-lat -1.2864 --expect-lon 36.8172 --expect-alt 1795 --tolerance-m 30
```

- 关键排障字段：
  - `#ANTENNAA` 显示 `OFF,OFF,OFF,0` 时若使用无源传导线属正常，应观察 `#OBSVMA` 是否出现伪距观测及 `$G*GSV` C/N0；
  - 若 `#GLOEPHEMA` / `#GALEPHEMA` 已更新至本次仿真 `toe` 但 `OBSVMA=0`，说明射频与解调门限未同步成测距观测，应保留完整 `--save` 原日志以便协议层对比分析。

### 3.3 UB482 动态真值评分（离线回放 / 实时采集）

`receiver_probe.py ub482` 会把同一秒 `$G*GGA`（经纬高/质量/星数）与 `$G*RMC`（日期/航速 knots→m/s/航向）融合为逐历元 `fix_samples`；RMC 缺日期时用 `truth.csv` 首历元日期锚定并处理跨日。

```powershell
# 停发后，从服务器拉 runs/live_<id>/truth.csv，再离线评分（推荐，零射频）
python python\receiver_probe.py ub482 `
  --replay out\ub482_dyn\gps.nmea --truth out\ub482_dyn\gps_truth.csv `
  --min-displacement-m 800 --min-matched 200 `
  --truth-tolerance-m 30 --truth-speed-tolerance-mps 1.5 `
  --json-out out\ub482_dyn\gps.json

# 实时串口采集（必须 reset + 预热；增益按 3.5 实测门限）
python python\receiver_probe.py ub482 --serial COM5 --seconds 120 --cold-reset `
  --truth runs\live_xxx\truth.csv --json-out out\ub482_dyn\live.json
```

- `--json-out` 的 `truth` 字段：`matched`、`displacement_m`、`p50_horizontal_m`、`p95_horizontal_m`、`max_horizontal_m`、`last_horizontal_m`、`p95_3d_m`、`last_3d_m`、`speed_rmse_mps`、`max_speed_error_mps`、`outage_gap_epochs`、`reacq_s`，以及逐门禁 `gates`。
- **高程基准**：`GGA` 高度是 MSL，`truth.csv` 是 WGS84 椭球高。`receiver_probe.py` 自 2026-12-02 起读取 `GGA` 第 12 字段（geoid separation `N`）并按 `h = H + N` 换算后再评分，报告同时给出 `nmea.alt`（MSL）、`nmea.geoid_sep`、`nmea.alt_ellipsoidal`。跨地域（如东京 `N ≈ 36.8 m`）务必用该换算，否则 3D 门禁会虚增约 `N` 米。
- 门禁：`matched ≥ --min-matched`、`displacement_m ≥ --min-displacement-m`、`P95 h ≤ 15 m`（`--p95-tolerance-m`）、`P95 3D ≤ 30 m`（`--p95-3d-tolerance-m`）、`speed RMSE ≤ --truth-speed-tolerance-mps`。
- 速度比较使用 truth 在接收机当前 1 Hz 观测区间内的均值（`speed_window_mps`），避免 RMC 1 s 平滑在走停切换处产生虚假大误差。
- `dual_rx_report.py` 会优先读取 `ub482.truth` 的 P95/3D/位移/速度 RMSE 生成动态对比表。

### 3.4 隧道遮挡与热重捕（`--expect-outage`）

```powershell
python python\receiver_probe.py ub482 --replay out\ub482_dyn\tunnel.nmea `
  --truth out\ub482_dyn\tunnel_truth.csv --expect-outage 210:230 `
  --min-displacement-m 800 --min-matched 200 --json-out out\ub482_dyn\tunnel.json
```

- `outage_gap_epochs` 为跨遮挡窗的最大连续缺失 1 Hz 历元数；`reacq_s` 为窗口结束到首个有效定位的秒数（GPS / B1I / `Multi L1` 目标 `≤ 15 s`；**纯 `GAL E1` 受 I/NAV 30 s 单页周期下限约束，实测 `29–44 s`，建议阈值 `≤ 60 s`**）；`outage_fix_epochs` 统计窗内残留定位（应为 0 或窗口边界单历元）。
- 发射侧必须 `outage_windows: [{"start_s": 210, "end_s": 230}]` + `loop=true`；结束后检查 `tx.log underflows=0`。

### 3.5 增益链路门限（2026-11-30 实测）

- B210 经屏蔽箱/≥40 dB 衰减 + DC Block 接 UB482 `ANT1` 时：`gain=45/50/65/75/80 dB` **均 0 观测**；`85 dB` 才稳定跟踪，B1I 900 s 长跑用 `89.75 dB`。
- 每次换信号/重发前先 `reset`（非破坏性）+ 70 s 预热；若整轮 0 观测，先查 `gain` 与 `reset`，不要改协议。
- 动态验收统一 `loop=true` 并确认 `/quick/status` 的 `stream_storage == "shm"`、结束后 `tx.log underflows == 0`。
- 长时串口采集用 `--serial-chunk-s 240`（自动分段重开 Prolific 端口），避免 ~300 s 级阻塞。

### 3.6 Mi 10 轻量旁路与 `GNSScope 1.3.0`（`python/phone_sidecar.py`）

```powershell
# 不 reboot、不需要 truth.csv；手机离线时返回 connected=false 且退出 0
python python\phone_sidecar.py --seconds 15 --json-out out\sidecar.json
python python\phone_sidecar.py --tag m16_3_wb --clear-aiding --raw-meas --seconds 180 --full-fix-timeout 180
python python\phone_sidecar.py --watch --interval 30
python python\phone_sidecar.py --log out\phone_wave6\b1i_tunnel   # 离线汇总已拉取日志
```

- `GNSScope 1.3.0` 新增 `ACTION_CLEAR_AIDING`（调用 `delete_aiding_data` 实现免 `adb reboot` 清辅助）及受 `raw_meas` 开关门控的 `GnssMeasurementsEvent` + AGC NDJSON 采集；`phone_sidecar.py` 默认先枚举并仅按 `tag` 拉取目标单个 `.ndjson`（`<1 s`，失败时回落整目录 `adb pull`），`summarize_session()` 自动输出 `rf_effective`、各星座 used/visible、C/N0 中位/最大、已解星历星座以及 `measurement_epochs` / `agc_median_db` / `agc_min_db` / `agc_max_db` / `cycle_slip_count`。发射轮次中建议在 TX 开始 60 s 后启动 15 s 快照（或长时全程开启 `--full-fix-timeout 180`），给手机留出捕获与星历解码时间。

### 3.7 三维爬坡与宽带合播（Wave 6）

```powershell
# 200 m 平滑爬坡（smootherstep，零一/二阶导数连续）
python python\dynamic_trajectory.py --lat -1.2864 --lon 36.8172 --alt 1795 `
  --duration 420 --static-s 60 --speed 30 --climb-m 200 --out out\climb30.csv

# 单 B210 宽带：B1I + GPS L1 + Galileo E1（1568.259 MHz，已验证基线 20.46 Msps / MCR 40.92 MHz / gain 89.75 dB）
target/release/gnss-sim --rinex nav.rnx --start 2026-11-30T09:00:00Z --duration 120 `
  --fs 20460000 --freq 1568259000 --beidou --galileo --with-gps --wideband-b1i-l1 `
  --bds-max-sat 8 --gal-max-sat 6 --max-sat 8 --retime --out /tmp/wb
```

- 宽带离线与真机验收：`clipped=0`、复混频 `±7.161 MHz` 下变频过 GNSS-SDR `BDS_B1I` / `GPS_L1CA` / `GAL_E1` 三链 3/3 PVT 已通过（`M8-3c`）；**真机以 `20.46 Msps / MCR 40.92 MHz / gain=89.75 dB` 补偿 28 通道 ~4.5 dB 稀释，`M9-1b` 静态（`used=23 / uf=0`）与 `M12-2` 北京动态（`matched=571 / P95 4.00 m / 3D 11.35 m / uf=0`）已双双闭环**。
- **`Multi L1 (GPS+GAL+QZSS)` 地域与判读门禁**：验证 QZSS 合播必须使用亚太场景 **Tokyo (`35.6762, 139.6503, 40`)**（已在 `M9-2a` 静+动双 PASS）；UB482 上 QZSS 仅出现在 `#OBSVMA` / `#GPSEPHEMA` PRN 34–36，不出现在 `$GPGSV`。
- **三维高程基准与台架恢复（`M9-2` / Wave 9）**：`receiver_probe.py ub482` 已自动用 GGA `geoid_sep` 将正高转为 WGS84 椭球高（`h = H + N`，如东京 `36.83 m`）再对表 `truth.csv`。若 `COM5` 全面静默且 `reset` 无效，须**物理断电重插 UB482**（并检查是否被残留 `ub482_cli_win.py` 占用 TCP 5001），重插后先用 `uhd_find_devices` 确认 B210 `2548123` 在线再起播。
- 爬坡轮评分额外看 `truth.p95_up_m`；速度 RMSE 采用接收机 1 Hz 区间的 truth 均值，`truth.speed_lag_median_s` 用于诊断走停切换的 RMC 滞后。

### 3.8 UB482 原始观测与速度残差评定（`python/obs_quality.py` & `receiver_probe.py --bestvel`）

```powershell
# 离线回放已采 .nmea 日志（支持可选 --truth 与 --rinex 计算消钟差伪距/多普勒残差与 ENU 速度残差）
python python\obs_quality.py --replay out\omp\m14_3b_ub482.nmea --json-out out\obs_quality.json
python python\obs_quality.py --replay out\ub482.nmea --truth out\truth.csv --rinex nav.rnx --json-out out\obs_quality.json
```

- `obs_quality.py` 解析 Unicore `#OBSVMA`（按 ASCII 32-bit CRC 校验、`FINE` 周秒对齐合并、解调信号位/L2C 位/周跳、默认抑制配对衍生 `GPS L2P` 并输出码-载波一致性 RMS）与 `#BESTVELA`（ENU 三维速度并与 `truth.csv` 中心差分对比 `v_h_rms_mps`/`v_3d_rms_mps`），配合 `--truth` + `--rinex`（支持 RINEX 3.05 定列及 BDS BDT+1356 周转换）扣除星钟（含相对论与 TGD）、分星座接收机钟差/ISB 及 per-SV 常偏后评定伪距残差 RMS（目标 `< 1.0 m`）与多普勒/伪距率残差 RMS（目标 `< 0.1 m/s`）。
- `receiver_probe.py ub482` 新增 opt-in `--bestvel` 参数下发 `BESTVELA COM1 1` 并写入 `parse_unicore_diagnostics()` 的 `bestvel` 摘要字段（不传该参数时行为与历史版本完全兼容）。

---

## 4. 高级离线验证、双机对表与 B210 回环校准（`M7-1` / `M8-1` / `M4-2a`）

1. **`M7-1` 同频多星座合路双链离线验证**：
   - 使用 `gnss-sim --galileo --with-gps --fs 5000000 --retime ...` 合成同一份 1575.42 MHz 复合 IQ，随后分别跑 `scripts/validate_iq.sh <iq> --signal GPS_L1CA --fs 5000000` 与 `--signal GAL_E1 --fs 5000000`，要求双接收链均输出 PVT 且 3D 误差 ≤100 m（验证完删除 `/tmp` 下 IQ）。
2. **`M8-1` 隧道遮挡与重捕获离线验证**：
   - 使用 `gnss-sim --duration 180 --fs 5000000 --outage 90:105 ...` 合成含遮挡段 IQ，跑 `scripts/validate_iq.sh` 检查 `[0, 90) s` 首次定位、`[90, 105) s` 期间零 PVT、以及 `>105 s` 热重捕获恢复定位。
3. **`M8-1`/`M8-2` 双接收机横向对比报告（`python/dual_rx_report.py`）**：
   ```powershell
   python python/dual_rx_report.py --phone out\phone_dyn\glo.json --ub482 out\ub482_dyn\glo.json `
     --out-json out\dual_rx.json --out-md out\dual_rx.md
   ```
   UB482 报告含 `truth` 时自动输出动态表（matched / 位移 / P50 / P95 / P95 3D / 速度 RMSE / reacq）。
4. **`M4-2a` B210 TX→RX 回环校准（`python/loopback_cal.py`）**：
   - 默认运行仅输出 8 频段 `dry_run` 计划或用 `--input-iq <file.iq>` 离线测算单音功率 (`dBFS`)、SNR 与时钟频偏 (`ppm`)；
   - **硬件实操安全门禁**：仅当用户亲手确认 **`TX0 → ≥40 dB 固定衰减 + DC Block → RX0`** 物理链路且通过 FPGA MD5 (`f8a3511c7a2a5d13ed07a494b49c874e`) 校验时，才允许传 `--execute --confirm-attenuated-loopback`。

### 4.1 台架体检与箱内链路标定（`M11` / `M4-2c`，2026-12-02）

```powershell
# 零射频：doctor/FPGA/UHD/NO_TX//dev/shm/COM5/TCP:5001/ADB 一次判定 + 恢复建议
python python/bench_preflight.py --json-out out\preflight.json
python python/bench_preflight.py --quiet --require-phone   # 手机掉线即判失败

# 箱内零拆线多频链路标定（默认 dry-run；--execute 才真发）
python python/box_link_cal.py
python python/box_link_cal.py --execute --confirm-shielded-bench `
  --bands gps_l1,bds_b1i,gal_e1 --gains 80,85,89.75 --seconds 25 `
  --out-json cal\box_link_2548123.json --out-md cal\box_link_2548123.md
```

- `bench_preflight.py` 退出码 `0` 才允许开播；`FAIL` 项带恢复建议（FPGA 镜像、B210 USB、`quick/stop`、`/dev/shm`、UB482 物理断电、残留 `ub482_cli_win.py --client ...:5001`、Mi 10 ADB）。
- `box_link_cal.py` 在 `M4-2c` 初版采用每档重启 TX，受 90 s 重捕获方差限制；**`M12-1` 已升级为单会话在线免重启降增益扫频（详见 4.2）**。
- 产物 `cal/*.json` 按红线不入库，结论写入 `EVIDENCE_LOG.md` 与 `HARDWARE_AND_SAFETY.md`。

### 4.2 在线增益标定（`M12-1`，单会话 `85→50 dB`）

```powershell
# 默认 dry-run；--execute 才真发（需确认同箱拓扑）
python python\box_link_cal.py --bands gps_l1,bds_b1i,gal_e1,glo_g1 `
  --gains 85,80,75,70,65,60,55,50
python python\box_link_cal.py --execute --confirm-shielded-bench `
  --bands gps_l1,bds_b1i,gal_e1,glo_g1 --gains 85,80,75,70,65,60,55,50 `
  --seconds 15 --out-json cal\box_link_2548123.json --out-md cal\box_link_2548123.md
```

- 工具每频段只 `quick/start` 一次：首档 `reset + 70 s` 预热稳定，随后通过 `POST /api/v1/quick/gain` **不重启发射**逐级降增益（每档 15 s 稳态），因此 UB482 不需要从零重捕获。
- 采样期间从 `/quick/status` 读取 `underflows` / `source_stalls` / `gain_online`；`analysis` 输出 C/N0 斜率、起锁门限与逐档样本，`max_underflows` 必须为 0。
- 手工验证在线增益：

```bash
curl -s -X POST localhost:8080/api/v1/quick/gain \
  -H 'Content-Type: application/json' -d '{"gain":65,"session_id":"s_xxxxxx"}'
tail -3 /dev/shm/gnss_live_*/tx.log     # 应出现 [control] set_tx_gain=65.00 dB
```

### 4.3 台架体检 API、真值轨迹抽样与全栈门禁（`M12-3` / `M12-4`）

- `GET /api/v1/bench/preflight` 返回服务端检查项（FPGA/UHD/NO_TX/`/dev/shm`/会话），本地项（COM5/ADB）标 `local_only`；Web 顶栏「台架体检」胶囊即调用此端点。
- `GET /api/v1/bench/truth/{run|job}/{id}?points=120` 返回等间隔抽样轨迹（≤300 点）与 `sha256_16`，用于前端迷你地图；id 只接受 `[A-Za-z0-9_.-]` 且路径必须落在存储根内。
- `./scripts/check_all.sh`（可选 `--skip-web` / `--quick` / `--log <file>`）在修改代码后统一执行 Rust + CTest + Backend（自动探测 `fastapi`）+ Python（含 `python/tests/test_repo_consistency.py` 对 `status.json`/场景预设/宽带三方对齐与 `docs/INDEX.md` 链接的静态锁定）+ `render_progress.py --check` + Web 全栈门禁。

### 4.4 GAL-only 动态转正流程（`M9-3`）

1. 北京 `39.9042, 116.4074, 50`，信号 `Galileo E1`，`5.0 Msps / MCR 40 MHz`、`gal_max_sat=12`、`gain=85 dB`、`loop=true`、`stream_storage=shm`。
2. **`route_hold_s ≥ 120 s`**：起跑前留足 I/NAV（30 s 翻转）与 ≥6 星锁定时间，避免首 25 历元 5 星 `HDOP 7.8` 拉高全段 P95。
3. 门禁：`underflows=0`、`matched ≥ 200`、位移 ≥ 1000 m、`P95 h ≤ 15 m`、`P95 3D ≤ 30 m`、速度 RMSE ≤ 1.5 m/s；路线直距建议 ≥1.2 km，否则采集窗截断会让 `displacement` 假失败（实测 838/964 m 两轮即为此因）。

### 4.5 无人值守屏蔽箱回归套件（`M17-2`：`python/bench_suite.py`）

```powershell
# 默认严格 --dry-run（零 HTTP/串口/ADB/RF 调用），打印用例矩阵并生成报告模板
python python\bench_suite.py --dry-run --profile full --out-dir out\bench_suite_dry

# 仅在用户授权屏蔽箱内执行真发回归（缺 --confirm-shielded-bench 直接退出 2 拒发）
python python\bench_suite.py --execute --confirm-shielded-bench --profile standard `
  --out-dir out\bench_suite_run --dual-rx-json out\dual_rx_latest.json
```

- 支持 `--profile smoke|standard|impairments|full`（涵盖 `GPS L1`、`BDS B1I`、`GAL E1`、`GLO G1`、`Multi L1`、`Wideband 20.46M` 与大气开关/城市峡谷扇区/带限干扰）。
- 每用例执行前校验 `bench_preflight`（`fpga_md5`、`usb3_5000m`、`no_tx`）；用例内使用 `try/finally` 强制调用 `POST /api/v1/quick/stop` 并校验 `NO_TX`；默认 `--max-consecutive-failures 2` 连败即停损，并导出自包含 HTML 报告（`bench_suite_report.html`）、Markdown 摘要（`bench_suite_report.md`）与兼容 `GET /api/v1/bench/dual-rx` 的 `dual_rx_latest.json`。
