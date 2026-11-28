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

- 推荐使用参数：`GPS L1` (2.5 Msps / MCR 40 / gain 85)、`GAL E1` (5.0 Msps / MCR 40 / gain 85 / cn0 48)、`BDS B1I` (**4.092 Msps / MCR 40.92 / gain 89.75 / C/N0 50 / bds_max_sat 10**)、`GLO G1` (10 Msps / MCR 40 / gain 85 / C/N0 50)。
- **多段路线时长对齐注意**（在 `BACKLOG.md P0-0` 落地前）：`mode=route` 若三段累计耗时落在非 0.1 s 整数格点（如 `365.096 s`），`gnss-sim` 会报 `trajectory ends at 365.096 s but --duration is 365.1 s`；调用 `/api/v1/quick/start` 时请显式传入齐整 `"duration_s": 400` 触发 `extend_hold()` 对齐。
- **拉取手机最新会话对表真值命令**：
  ```powershell
  python python/receiver_probe.py phone --log path\to\pulled\logs --latest 2 --since "2026-11-28 06:00:00" `
    --truth path\to\truth.csv --truth-tolerance-m 30 --truth-speed-tolerance-mps 2.5 --json-out out\report.json
  ```

---

## 3. Unicore UB482 硬件验证（本地串口 `COM5` / TCP `5001`）

### 3.1 物理与模式检查
- **端口**：USB 转串口连接 Windows 本机 **`COM5 @ 115200`**（或直连网口 `192.168.100.237:5001` NMEA / `5002` 命令）。
- **射频口**：传导衰减输出通过 DC Block 接入 UB482 **主天线口 `ANT1`**（勿插从口 `ANT2`）。
- **配置保护规范**：**禁止发 `freset` 或 `saveconfig`**。`reset` 为硬件重启并重载 NVM Flash 星历；若切 `CONFIG SIGNALGROUP`，测完立即恢复原值。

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
