# 硬件事实、设备连接与安全规范 (`HARDWARE_AND_SAFETY.md`)

> 更新：2026-11-28（纳入 UB482 `COM5` 与 Mi 10 `e03e3272` 现场实测记录）

---

## 1. 安全红线（绝对禁止违反）

### 1.1 BlackSDR USRP B210 mini 克隆版 FPGA 保护（最高优先级）
本设备为 **BlackSDR B210 mini 克隆**，必须使用定制 FPGA 镜像，刷入官方镜像会导致设备工作异常甚至损坏：

- 服务器 FPGA 路径：`/usr/share/uhd/images/usrp_b210_fpga.bin`
- **唯一合法 MD5**：`f8a3511c7a2a5d13ed07a494b49c874e`
- 服务器备份：`/home/emba/workspace/gnss/fpga/usrp_b210_fpga.blackSDR.bin`
- **绝对禁止**：`uhd_images_downloader`、`apt upgrade uhd-host`、`apt install --reinstall uhd-host`、在 Docker 中读写挂载 `/usr/share/uhd/images`。
- 建议长期锁定软件包：`sudo apt-mark hold uhd-host libuhd4.6.0`。

### 1.2 射频发射与合规红线
1. **默认 `--dry-run`**：真实发射必须显式传入 `--tx`（CLI）或 `confirm=true`/`tx=true`（API），且服务环境存在 `GNSS_ALLOW_TX=1`。
2. **禁止空口辐射（严禁接无屏蔽全向发射天线对公共空域发射）**：必须走 **B210 TX → ≥40 dB 衰减器 → 屏蔽箱 / 传导接收机（加 DC Block）/ 50 Ω 假负载**；`tx_mode=antenna` 被控制面拒绝。
3. **序列号白名单**：仅允许操作 `serial=2548123`；**必须使用 `type=b200` 或 `serial=2548123`**（`type=b210` 会报找不到设备）。
4. **物理防烧毁**：B210 TX 最大输出约 `+20 dBm`，若做 TX→RX 回环校准，**严禁不加 ≥30–40 dB 衰减直连 RX 口**！
5. **用完即停**：systemd 服务开启了 `GNSS_ALLOW_TX=1` 且任务台默认 `loop=true`，任何测试完成后必须确认 `POST /api/v1/quick/stop` 且服务器上 `pgrep gnss-tx` 无残留进程。

---

## 2. 现役 SDR 平台：USRP B210 mini

| 参数 | 实测值 / 约定 |
|---|---|
| 序列号 / 设备名 | `2548123` · `b210mini` · `type=b200`（rev 4, FW 8.0, FPGA 16.0） |
| 主机连接 | `ssh gnss-b210` (`emba@192.168.100.247`, Ubuntu 24.04.4, UHD 4.6.0) |
| USB 链路 | **USB 3.0 `5000M`**（需直连主板 xHCI；20.46 Msps 实测 `underflows=0`） |
| 时钟 / GPSDO | **无 GPSDO**（`internal` TCXO，`ref_locked=false`）；定量测试需外接 10 MHz + 1 PPS |
| 增益 / 带宽 | TX 0–89.75 dB (步进 0.25)；瞬时带宽上限 56 MHz；双 TX **共享 TX LO** |
| MCR 选择规则 | `2.5 / 5 / 10 Msps → 40 MHz`；`2.046 / 4.092 / 20.46 Msps → 40.92 MHz` |

---

## 3. 测试手机：Xiaomi Mi 10 (`e03e3272`)

| 项 | 实测配置与规则 |
|---|---|
| 连接方式 | USB ADB（序列号 `e03e3272`，`umi` / Android 13 / MIUI V140） |
| 测试 App | **GNSScope 1.2.0**（源码位于 `../gnsscope/`），支持 ADB Intent + `tag` + 前台锁屏采集 |
| 一键工具 | `python/phone_validate.py` + `python/receiver_probe.py phone` |
| 支持的独立信号 (4/16) | **GPS L1 C/A**、**Galileo E1**、**BeiDou B1I**、**GLONASS G1**（静/动全部 PASS） |
| 不支持 / 受限 | G2 (1246)、B2I (1207)、L2C、E5b、B3I、L1C、B1C、B2b 手机无接收能力；QZSS 单系统 `eph=0`（GPS+QZSS 诊断出 3 used 不计入）；L5/E5a/B2a 单发未捕获（需双 SDR 主频辅助） |
| **强制操作规程** | 1) 开启飞行模式 + 清 aiding；2) **切换星座前必须 `adb -s e03e3272 reboot`** 防止引擎卡在旧状态；3) B1I 使用 `gain=89.75, cn0=50, bds_max_sat=10`（过高会饱和） |

---

## 4. 高精度板卡：Unicore UB482（串口 `COM5` & 以太网）

### 4.1 2026-11-28 串口实测档案
通过 Windows `COM5 @ 115200`（Prolific USB-to-Serial `VID:PID=067B:2303`，配套脚本位于 `../ub482/`）直连查询得到以下硬事实：

- **固件与授权 (`#VERSIONA`)**：`UB482` · `R3.00Build20655`（2019/Aug/27）· 授权码 `B123G12R12E15bS1Z12-HRBMDFS0011N1-S20-P20-A3L`
  - **支持的系统与频点**：BDS **B1I / B2I / B3I**（注：手册注明 B1/B2 与 B1/B3 需切换 SignalGroup）、GPS **L1 / L2**、GLONASS **G1 / G2**、Galileo **E1 / E5b**、SBAS **S1**、QZSS **L1 / L2**。
  - **硬件不支持（不要浪费时间测）**：GPS L5/L1C、Galileo E5a、BDS B1C/B2a/B2b（**注意 `B2I ≠ B2b`**）。
- **屏蔽状态 (`$CONFIG,MASK`)**：实测返回 `MASK -0.000000` —— **未屏蔽任何星座或频点**（修正早期 `AGENTS.md` 中的误判）。
- **工作模式 (`#MODE`)**：`mode rover, HEADINGMODE FIXLENGTH`；板卡默认开机按双天线定向设计，**单天线定位/传导输入必须接主射频口 `ANT1`（勿接 `ANT2`）**。
- **网络与端口配置 (`LOGLIST`)**：`ETH1 = 192.168.100.237`，`ICOM1 = TCP 5001`，`ICOM2 = TCP 5002`；`COM1/ICOM1/ICOM2` 均已打开 `GNGGA/GPGGA/GNGSA/GNGSV/OBSVMA` (1 Hz)。
- **NVM 缓存风险 (`#GPSEPHEMA`)**：即使无射频输入，板卡仍保留 **17 颗旧 GPS 星历**，`#BDSEPHEMA`/`#GALEPHEMA`/`#GLOEPHEMA` 为空。

### 4.2 安全串口操作注意
- **不要运行 `ub482_serial_setup.py` 中的 `freset` 或随意 `saveconfig`**：`freset` 会清空配置；如果只需要清除旧星历/时间记忆用于换星座测试，只发一次性 **`reset`**（热/冷重启清缓存，保留已保存的网络/串口配置）。
- `#ANTENNAA` 返回 `OFF,OFF,OFF,0`：无天线或接入无 DC 偏置的传导衰减链时显示 `OFF` 属常态，排查物理通路时请配合发送 GPS L1 C/A 基线观察 `OBSVMA` / `$GPGSV` 载噪比。
- **QZSS 映射与 NVM 注意**：实测确认 UB482 将解码的 QZSS 194/195 星历写入 `#GPSEPHEMA` 的 PRN `34`/`35` 号段；此外 `loop=false` 从磁盘直接发射高采样率 IQ（如 10 Msps）易触发发送 underflow，高精度测试优先用 `/dev/shm`（`loop=true`）零 underflow 流。
