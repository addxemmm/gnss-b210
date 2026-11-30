# 测试与验证标准操作规程 (`VALIDATION_SOP.md`)

> 更新：2026-11-28。本 SOP 覆盖三条接收验证链：**GNSS-SDR（文件级）**、**Xiaomi Mi 10（真机优先）**、**Unicore UB482（串口/TCP 硬件）**。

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

- 推荐使用参数（2026-11-29 起默认 gain=45）：`GPS L1` (2.5 Msps / MCR 40 / gain 45)、`GAL E1` (5.0 Msps / MCR 40 / gain 45 / cn0 48)、`BDS B1I` (**4.092 Msps / MCR 40.92 / gain 45 / C/N0 50 / bds_max_sat 10**)、`GLO G1` (10 Msps / MCR 40 / gain 45 / C/N0 50)。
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

---

## 4. 高级离线验证、双机对表与 B210 回环校准（`M7-1` / `M8-1` / `M4-2a`）

1. **`M7-1` 同频多星座合路双链离线验证**：
   - 使用 `gnss-sim --galileo --with-gps --fs 5000000 --retime ...` 合成同一份 1575.42 MHz 复合 IQ，随后分别跑 `scripts/validate_iq.sh <iq> --signal GPS_L1CA --fs 5000000` 与 `--signal GAL_E1 --fs 5000000`，要求双接收链均输出 PVT 且 3D 误差 ≤100 m（验证完删除 `/tmp` 下 IQ）。
2. **`M8-1` 隧道遮挡与重捕获离线验证**：
   - 使用 `gnss-sim --duration 180 --fs 5000000 --outage 90:105 ...` 合成含遮挡段 IQ，跑 `scripts/validate_iq.sh` 检查 `[0, 90) s` 首次定位、`[90, 105) s` 期间零 PVT、以及 `>105 s` 热重捕获恢复定位。
3. **`M8-1` 双接收机横向对比报告（`python/dual_rx_report.py`）**：
   ```powershell
   python python/dual_rx_report.py --phone out\phone.json --ub482 out\ub482.json `
     --truth-lat 31.2304 --truth-lon 121.4737 --truth-alt 10 `
     --out-json out\dual_rx.json --out-md out\dual_rx.md
   ```
4. **`M4-2a` B210 TX→RX 回环校准（`python/loopback_cal.py`）**：
   - 默认运行仅输出 8 频段 `dry_run` 计划或用 `--input-iq <file.iq>` 离线测算单音功率 (`dBFS`)、SNR 与时钟频偏 (`ppm`)；
   - **硬件实操安全门禁**：仅当用户亲手确认 **`TX0 → ≥40 dB 固定衰减 + DC Block → RX0`** 物理链路且通过 FPGA MD5 (`f8a3511c7a2a5d13ed07a494b49c874e`) 校验时，才允许传 `--execute --confirm-attenuated-loopback`。
