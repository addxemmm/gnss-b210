# 硬件事实、设备连接与安全规范 (`HARDWARE_AND_SAFETY.md`)

> 更新：2026-11-29（纳入当前 4 台物理设备盘点：1× USRP B210 + Xiaomi Mi 10 + iPhone SE 2 + Unicore UB482、`45 dB` 默认增益链路复核要求、`SIGNALGROUP` 禁用与 30 min 发射上限）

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
5. **用完即停**：systemd 服务开启了 `GNSS_ALLOW_TX=1` 且任务台默认 `loop=true`（后端安全上限已缩紧为 `LIVE_TX_CAP_S=1800 s` 即 30 min），任何测试完成后必须确认 `POST /api/v1/quick/stop` 且服务器上 `pgrep gnss-tx` 无残留进程。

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
| **强制操作规程** | 1) 开启飞行模式 + 清 aiding；2) **切换星座前必须 `adb -s e03e3272 reboot`** 防止引擎卡在旧状态；3) 默认发射增益已由 85–89.75 dB 下调至 `gain=45 dB`，在屏蔽箱+≥40 dB 衰减链下首次运行需先抽检实收 C/N0 ≥ 42 dB-Hz |
| **长批 USB 稳定性** | 2026-11-29 自动 30 轮冷启动中，约 8 次 `adb reboot` 后 Windows 端 `adb devices`/PnP 会消失（手机仍运行）。需人工重插数据线/重启手机；`ttff_runner.py` 连续 3 次 infra error 会中止，不可误判为 TTFF 失败 |

### 3.2 测试手机 B：iPhone SE 2（2020 第 2 代 · iOS CoreLocation 独立对照栈）

| 项 | 规范与测试规约 |
|---|---|
| 设备定位 | 第 3 套独立商用 GNSS 协议栈（Apple iOS CoreLocation，与 Android 高通 HAL / Unicore UB482 完全独立） |
| 官方支持星座 | L1 单频 **5 星座**：**GPS L1**、**GLONASS G1**、**Galileo E1**、**QZSS L1**、**BeiDou B1I**（不支持 L5 / E5a / B2a / L2C / B2I / B3I） |
| 屏蔽箱前置 | 1) 手机开启 **飞行模式**，并在系统设置中彻底关闭 **Wi-Fi 与蓝牙**（防 WPS / A-GPS / 邻近辅助定位污染）；2) 开启「定位服务」；3) 切换星座或场景前开关一次飞行模式或重启清空星历缓存 |
| 采集与评分 | 手机端 App 导出标准 **GPX** 轨迹（推荐 1 Hz 记录），由仓库 `python/gpx_validate.py` 与服务器 `truth.csv` 自动做静态/动态水平误差、3D 误差与速度对比，零越狱、零额外硬件成本 |
| 核心验证价值 | 1) 绕过 Mi 10 高通 HAL 限制，独立验证 `GPS L1 C/A` 真实表现；2) 交叉比对 `QZSS L1` 单系统及 `GPS + GAL + QZSS` 1575.42 MHz 同频合播；3) 与 Mi 10 + UB482 组成“三机同箱”基准 |

---

## 4. 高精度板卡：Unicore UB482（串口 `COM5` & 以太网）

### 4.1 2026-11-28 串口实测档案
通过 Windows `COM5 @ 115200`（Prolific USB-to-Serial `VID:PID=067B:2303`，配套脚本位于 `../ub482/`）直连查询得到以下硬事实：

- **固件与授权 (`#VERSIONA`)**：`UB482` · `R3.00Build20655`（2019/Aug/27）· 授权码 `B123G12R12E15bS1Z12-HRBMDFS0011N1-S20-P20-A3L`
  - **支持的系统与频点**：BDS **B1I / B2I / B3I**、GPS **L1 / L2**、GLONASS **G1 / G2**、Galileo **E1 / E5b**、SBAS **S1**、QZSS **L1 / L2**。`CONFIG SIGNALGROUP` 属 Nebulas-IV 且自动保存/不可回滚，**严禁执行**；B3I/B2I 的副频问题按主副频交接实验处理。
  - **硬件不支持（不要浪费时间测）**：GPS L5/L1C、Galileo E5a、BDS B1C/B2a/B2b（**注意 `B2I ≠ B2b`**）。
- **屏蔽状态 (`$CONFIG,MASK`)**：实测返回 `MASK -0.000000` —— **未屏蔽任何星座或频点**（修正早期 `AGENTS.md` 中的误判）。
- **工作模式 (`#MODE`)**：`mode rover, HEADINGMODE FIXLENGTH`；板卡默认开机按双天线定向设计，**单天线定位/传导输入必须接主射频口 `ANT1`（勿接 `ANT2`）**。
- **网络与端口配置 (`LOGLIST`)**：`ETH1 = 192.168.100.237`，`ICOM1 = TCP 5001`，`ICOM2 = TCP 5002`；`COM1/ICOM1/ICOM2` 均已打开 `GNGGA/GPGGA/GNGSA/GNGSV/OBSVMA` (1 Hz)。
- **实测进展（2026-11-28 ~ 2026-11-29）**：
  - **独立 3D Fix PASS (3/16)**：GPS L1 C/A（`5.2 m` 3D，`8/8` 星）、BeiDou B1I（`4.2 m` 3D，`6/6` 星，`#BDSEPHEMA=6`）、**GLONASS G1（预热 55 s 后 `8/8 SOL_COMPUTED/SINGLE`，`GST RMS 3.54 m`）**。非 GPS 系统锁定需先预热约 55 s；锁定前的 `INSUFFICIENT_OBS` / 负伪距属于瞬态，不能直接判为失败。
  - **暂未形成观测（已按止损暂停调参）**：Galileo E1（`5/20.46 Msps` 可解 `#GALEPHEMA` 但 55–85 s 预热 `OBSVMA=0`）、QZSS L1（#GPSEPHEMA 中解码 PRN 34/35 即 QZSS 194/195，120 s 预热仍 `OBSVMA=0`）、BeiDou B3I（20.46 Msps 85 s 仍 `OBSVMA=0`）。
  - **副频单发边界 (`M3-6`)**：B2I / G2 / E5b / L1 热身→L2C 单发 120 s 均输出 `OBSVMA=0`；下一步仅允许用主→副频短间隙交接工具或跨接收机对比，不再对 UB482 盲调。
- **NVM 缓存与 `reset` 机制**：板卡断电重上电或执行 `reset` 时会重载保存在 NVM Flash 中的星历（实测 `GPS=17, QZS=2` 会随之恢复），`reset` 是**热/硬件重启而非彻底清零星历**。

### 4.2 安全串口操作注意
- **严禁执行 `CONFIG SIGNALGROUP`、`freset` 或随意 `saveconfig`**：桌面复核 Unicore 官方命令手册确认，`CONFIG SIGNALGROUP` 属于 **Nebulas-IV（UM980/UM982）** 频组指令（且全频组均包含 B3I），在 UB482（Nebulas-II R3.00）上无只读查询且修改会**自动保存并可能重启**，无法回滚，故已**永久禁用**；`freset` 亦会抹除网络/串口配置。全程仅使用 `versiona/config/mask/mode/loglist/antennaa/bestposa` 等只读指令。
- `#ANTENNAA` 返回 `OFF,OFF,OFF,0`：无天线或接入无 DC 偏置的传导衰减链时显示 `OFF` 属常态，排查物理通路时请配合发送 GPS L1 C/A 基线观察 `OBSVMA` / `$GPGSV` 载噪比。
- **QZSS 映射与流式运行注意**：实测确认 UB482 将解码的 QZSS 194/195 星历写入 `#GPSEPHEMA` 的 PRN `34`/`35` 号段（`receiver_probe.py` 已自动归类为 `QZS`）；高采样率验证前请先确认服务器 `/dev/shm` 空闲 `≥12.5 GB` 再用 `loop=true`。
