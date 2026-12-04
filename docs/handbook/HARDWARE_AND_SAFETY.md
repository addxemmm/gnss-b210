# 硬件事实、设备连接与安全规范 (`HARDWARE_AND_SAFETY.md`)

> 更新：2026-12-03（纳入 Wave 12 收口成果：`M12-1` 在线调增益与 `85→50 dB` 线性标定、`M12-2` 20.46 Msps 宽带动态与 GAL 900 s / 遮挡满贯、`M12-3` 台架体检 API 与 `M12-4` 全栈门禁）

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
| MCR 选择规则 | `2.5 / 5 / 10 Msps → 40 MHz`；`2.046 / 4.092 / 20.46 Msps → 40.92 MHz`；`25 Msps → 50 MHz`（`M9-1b` 后 5 / 10 / 20.46 Msps 持续流均已达 `uf=0`） |

---

## 3. 测试手机：Xiaomi Mi 10 (`e03e3272`)

| 项 | 实测配置与规则 |
|---|---|
| 连接方式 | USB ADB（序列号 `e03e3272`，`umi` / Android 13 / MIUI V140） |
| 测试 App | **GNSScope 1.2.0**（源码位于 `../gnsscope/`），支持 ADB Intent + `tag` + 前台锁屏采集 |
| 一键工具与当前角色 | `python/phone_validate.py` + `python/receiver_probe.py phone`（历史全量验收）；**`python/phone_sidecar.py`（Wave 6 起转为免 reboot 轻量旁路 RF 探针，用于判定信号是否真发射生效及 `dual_rx_report.py` 对比）** |
| 支持的独立信号 (4/16) | **GPS L1 C/A**、**Galileo E1**、**BeiDou B1I**、**GLONASS G1**（静/动全部 PASS） |
| 不支持 / 受限 | G2 (1246)、B2I (1207)、L2C、E5b、B3I、L1C、B1C、B2b 手机无接收能力；QZSS 单系统 `eph=0`（GPS+QZSS 诊断出 3 used 不计入）；L5/E5a/B2a 单发未捕获（需双 SDR 主频辅助） |
| **强制操作规程** | 1) 开启飞行模式 + 清 aiding；2) **切换星座前必须 `adb -s e03e3272 reboot`** 防止引擎卡在旧状态；3) ⚠️ 2026-11-30 实测 `gain=45 dB` 在现屏蔽箱/≥40 dB 链路下 UB482 与 Mi 10 均无可用信号，**实际稳定增益为 85 dB（B1I 长跑 89.75 dB）**，`45 dB` 默认值待回退或重新标定 |
| **长批 USB 稳定性** | 2026-11-29 自动 30 轮冷启动中，约 8 次 `adb reboot` 后 Windows 端 `adb devices`/PnP 会消失（手机仍运行）。需人工重插数据线/重启手机；`ttff_runner.py` 连续 3 次 infra error 会中止，不可误判为 TTFF 失败 |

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
- **Wave 1–9 静态、合播与副频边界总结（2026-11-28 ~ 2026-12-02）**：
  - **独立 3D Fix 静态 PASS（4/4 主星座全通）**：GPS L1 C/A（`5.2 m`, `8/8`）、BeiDou B1I（`4.2 m`, `6/6`）、GLONASS G1（`3.54 m`, `8/8`）、**Galileo E1（2026-12-02 北京 6 星 `3.3 m`, `183/183`, `5.0 Msps / gal_max_sat=12`, `uf=0`）**。非 GPS 系统锁定前必须 `reset` + `55–70 s` 预热。
  - **单发与副频交接边界（Wave 6 最终收口）**：`G1→G2` 13.7 s gap 可带起 7 颗 G2（16 历元）；但 **`gain=85 dB` 主频稳定后实测 `B1I→B3I`、`B1I→B2I`、`L1→L2C` 副频仍全部 `0 观测`**（`E5b` 单发亦 0 观测），**单台 B210（单 TX LO）+ UB482（Nebulas-II）的副频跟踪能力正式判定为不可用**，留待 `M6` 双 SDR 同频/双频同发。
  - **Multi L1 QZSS 地域与东京闭环（Wave 8 `M9-2a`）**：Nairobi 下无健康可见 QZSS；改用东京 (`35.6762, 139.6503, 40`) 后，`Multi L1 (GPS+GAL+QZSS)` 静态 (`P95 7.00 / 3D 14.01 m`) 与动态 (`used=13`, `ephem GPS8+GAL3+QZS3`, `P95 1.85 / 3D 19.22 m`) 均 PASS。
- **NVM 缓存与 `reset` 机制**：板卡断电重上电或执行 `reset` 时会重载保存在 NVM Flash 中的星历（实测 `GPS=17, QZS=2` 会随之恢复），`reset` 是**热/硬件重启而非彻底清零星历**。

### 4.1b 2026-11-30 动态实测新增规律（增益 / reset / 合播）

- **`gain=45 dB` 新默认在现链路不可用**：B210 经屏蔽箱/≥40 dB 衰减 + DC Block 接 `ANT1` 时，`gain=45/50/65/75/80 dB` 的 B1I 静态 80–150 s 均 **0 观测**（`OBSVMA=0`、GSV 0 星）；`gain=85 dB` 才出现 6–7 星跟踪（C/N0 34–37），`reset` + 70 s 预热后稳定 `SOL_COMPUTED`（C/N0 max 42.0 / avg 38.4）。**结论：本链路 UB482 动态至少 85 dB，B1I 900 s 长跑用 89.75 dB；45 dB 默认需重新标定链路或回退**。
- **连续两轮之间必须 `reset`**：不做 `reset` 直接换信号重发时，UB482 可能整轮 0 观测（GPS 900 s、B1I 静态均复现）。`reset` 为非破坏性热重启，**仍严禁 `freset`/`saveconfig`/`CONFIG SIGNALGROUP`**。
- **链路模式策略（2026-12-01 M9-1）**：`backend defaults.LINK_MODES` 明确两档——`near_field`（`gain 45 dB`、`atten 45 dB`，无衰减近场防饱和基线）与 `shield_box`（`gain 85 dB`、B1I 900 s `89.75 dB`、`atten 0 dB`，屏蔽箱 + ≥40 dB 传导链）；`/api/v1/quick/status` 的 `defaults.link_modes` 可直接读取。
- **GPS 带起 GAL E1**：`Multi L1 (GPS+GAL)` 合播下，UB482 GGA `used=15`（GPS 12 + GAL 3）、`HDOP 0.6`，`$GAGSV` 出现 PRN 3/5/36，停发后 `#GALEPHEMA` 缓存 4 条；对比纯 GPS L1 的 `used=11 / HDOP 0.8 / P95 3.40 m`，合播提升到 `P95 2.27 m / 3D 4.97 m`。
- **动态精度基线（4/4 主星座全档案闭环）**：城市走停 450 s，GPS/B1I/GLO 的 P95 分别为 3.40 / 6.31 / 6.16 m，3D P95 14.98 / 7.44 / 7.21 m；900 s 25 m/s 高速 **GPS / B1I / GLO / GAL 四大主星座全部已达 `uf=0` PASS**（GPS `1.53 m` / B1I `2.86 m @ gain 89.75` / GLO `P95 6.67 m, 3D 10.31 m` / **GAL `22.2 km, matched 1025, P95 1.95 m, 3D 12.13 m, 0.32 m/s`**）；`M9-3` 北京 GAL E1 动态亦已 PASS（`P95 2.44 m / 3D 21.92 m`）。
- **隧道遮挡热重捕**：GPS / B1I / `Multi L1` `outage 210–230 s` 均丢锁 ~21 历元、出窗 **`reacq_s=2.0 s`**（P95 2.20 / 7.05 / 1.78 m）；**纯 `GAL E1` 遮挡**（`210–230 s`）两轮位置门禁全过（`P95 1.91/2.97 m`、`uf=0`），受 I/NAV 30 s 单页固有周期下限约束，实测 `reacq_s = 29.0–44.0 s`，故纯 GAL 遮挡重捕建议阈值 **`≤ 60 s`**（15 s 仅适用于 LNAV/D1/合播）。200 m 平滑爬坡 30/50 m/s 的 Up P95 9.38/8.20 m（`uf=0`）。
- **宽带三星座（`M8-3` / `M8-3c` / `M9-1b` / `M12-2`）**：`--wideband-b1i-l1` 中心 1568.259 MHz，已修复偏移重规划、`metadata_labels()` 与每系统 `retimed_per_system()`，离线 GNSS-SDR 三链 `3/3 PASS`（12.6 / 9.4 / 11.2 m）。**20.46 Msps (`gain=89.75 dB`) 真机静态（`used=23 / HDOP 0.7 / ephem GPS12+BDS11+GAL6`）与北京动态（`uf=0 / matched 571 / 位移 1337.6 m / P95 4.00 m / 3D 11.35 m / ephem GPS16+BDS10+GAL5`，Mi 10 旁路 C/N0 max 46.6）均已闭环 PASS**。

### 4.1c 2026-12-02 东京 QZSS 合播 / GAL-only / 高程基准新增规律（Wave 8）

- **QZSS 在 UB482 上只能从 `#OBSVMA` / `#GPSEPHEMA` 判读**：东京 `Multi L1 (GPS+GAL+QZSS)` 实测 `#OBSVMA` 出现 PRN **34/35/36**（对应 J01/J02/J03，静态 170/174/128 历元，动态 333/325/41），`#GPSEPHEMA` 同步解出 34/35/36；`$GPGSV` **不列** QZSS（`visible` 仅计 GPS），**不要用 GSV 星数判定 QZSS 失败**。
- **`--qzss-ignore-health` 在东京常为「无差异」**：RINEX 广播常把 6 颗中的 5 颗标为 L1 C/A 不健康；`build_qzss_channels` 在健康记录 <4 时自动兜底到全部记录并强制 health=0（日志 `only 1 healthy QZSS L1 C/A record(s); using 6 for bench simulation`），因此 strict 与 ignore 的最终通道集相同。真正判据是 `#OBSVMA`/`#GPSEPHEMA` 与 PVT，而不是 RINEX health 位。
- **`GAL E1` 独立定位根因与收敛规律（2026-12-02 更新，`M9-3` 已转正 PASS）**：此前东京 GAL-only 无法定位并非信号或星历错误（`m9_2b_gal_5m` 4 星伪距残差离散度仅 `0.317 m`），而是三因素叠加——**(a)** UB482 最小 PVT 门槛为 **≥ 5 颗有效星**（4 星恒定 `INSUFFICIENT_OBS`）；**(b)** UB482 2019 固件 `R3.00Build20655` 忽略 2019 年后入轨的 Galileo PRN（如 `E16`、`E32`），`gal_max_sat=6/8` 时有效星易跌破 5 颗；**(c)** 默认 `2.5 Msps` 截断 `BOC(1,1)` ±2.046 MHz 主瓣。将 `SIGNAL_PROFILES["Galileo E1"]` 默认提升至 **`5.0 Msps` / `gal_max_sat=12`** 并配置 **`route_hold_s=120 s`** 后，北京静态 6 星（3D **`3.3 m`**、183/183 历元、`uf=0`）与北京动态 8 星（`uf=0`、matched 507、位移 1282.7 m、`P95 2.44 m / 3D 21.92 m`、速度 RMSE `0.78 m/s`）双双 PASS。
- **高程基准差异会污染 3D 门禁**：UB482 `GGA` 高度是 **MSL（正高）**，`truth.csv` 是 **WGS84 椭球高**；东京 geoid separation 实测 **`36.83 m`**，直接相减会把 3D 误差虚增约 37 m（曾出现 P95 3D 50.70 m 的假失败，实际 14.01 m）。`receiver_probe.py` 已改为 `h = H + N`（读取 GGA 第 12 字段）后再评分，跨地域（内罗毕/北京/东京）3D 门禁才可比。
- **`COM5` 假死只能断电恢复**：UB482 长时间/多轮使用后可能整体静默（0 字节、`VERSIONA` 无回显）或从 Windows PnP 掉线，此时 `reset` 无效，**必须物理断电重插**；临时可改用以太网 TCP `192.168.100.237:5001`（`receiver_probe.py --host ... --port 5001 --no-antenna`，网口可能偶发丢包且仅输出 NMEA/OBS）。恢复后 `#VERSIONA,9` 与 1 Hz NMEA 立即正常。另需注意 `ub482_cli_win.py --client <ip>:5001` 这类残留客户端会独占 TCP 5001/5002（单客户端），导致备用通道同时不可用。
- **台架断电重插后先验 B210**：B210 可能短暂掉 USB（`gnss-tx` 报 `LookupError: No devices found`）；开播前先 `uhd_find_devices` 确认 `serial 2548123`，再发 `quick/start`。
- **并发会话互斥与箱内校准规则（2026-12-02 `M11` 已落地）**：①多 Agent 共用同一台 B210 时，`/quick/start` 默认对活跃会话返回 `409 Conflict`（仅 `force=true` 可接管），`/quick/stop` 支持 `?session_id=` 校验归属，开播前先跑 `python python/bench_preflight.py`；②当前台架为 USRP 与接收机共处屏蔽箱，**不做 `TX0→RX0` 物理拆线回环（`M4-2b` 暂停）**，改走 `M4-2c` 箱内零拆线链路标定（`box_link_cal.py`）。

### 4.1d 2026-12-02 Wave 10–11 新增：USB3 帧长 / CPU 隔离 / tmpfs 页复用 / 箱内饱和特征

- **`send_frame_size` 的单位是字节**：UHD `stream_args.args["send_frame_size"]` 以 **Bytes** 计。B210 单次最多 2040 个 sc16 样本（`2040×4 + 16 B CHDR = 8176 B`），旧值 `"2040"` 等于每帧仅 ~506 样本，包频 ×4、内核缓冲 ÷4，是 5/20.46 Msps 欠载的直接原因。默认已改 **`8192`**，可 CLI `--send-frame-size <bytes>` / `--num-send-frames <n>` 覆盖；live 20.46 Msps 建议 `num_send_frames=4096`（≈409 ms 硬件缓冲）。
- **`gnss-tx --follow-dir` 现在是「预读线程 + 3 s 环形缓冲 + 预打开下一块 + 单一回收线程」**：`read()` 只做内存拷贝，绝不在实时线程里 `stat()/open()/建线程`；chunk 消费完不删除，而是移到 `free/` 供后端复用。诊断字段 `source_stalls`（>10 ms 的取数等待计数）若与 `underflows` 同时出现，才是真正的数据饥饿。
- **tmpfs 新建大文件会打断 USB3 发射**：每 30 s 新建 2.4 GB 的 `/dev/shm` chunk 会触发页分配停顿，实测 20.46 Msps `uf=1–2/95 s`；改为**预分配 + 原地重写**（`posix_fallocate` 预热池、`gnss-sim --reuse-out`）后消失。注意 **tmpfs 上 `ftruncate()` 是稀疏的、不分配页**，必须用 `fallocate` 才真正落页。
- **CPU 隔离是必需的**：生成器 18 线程时 20.46 Msps `uf=21–26`，12 线程 `uf=12`，**TX/UHD 独占 0–3 核 + 生成器 4–23 核 → `uf=0`**（后端已用 `taskset` 固化，`GNSS_TX_CPUS/GNSS_SYNTH_CPUS` 可覆盖）。
- **5 Msps 与 20.46 Msps 最终门限**：5 Msps 动态 `uf=0`（495 s）；20.46 Msps 宽带 `uf=0`（377 s，`gain=89.75 dB`，UB482 `used=23/HDOP 0.7`）。这是当前台架（无 GPSDO、USB3 直连）的稳定上限基线。
- **`25 Msps / MCR 50 MHz` 宽带持续流转正突破（`M13-2` → `M14-3`）**：`M13-2` 时期受 `gnss-sim` `30.936 s/30 s` 阻塞只能撑到 `204 s uf=0`（`282 s` `uf=6 / stalls=5`）；**`M14-1` 提速至 `11.23–11.62 s/30 s`（`2.6×` 实时）后，`M14-3C`（`2026-12-04`）实测 `333.63 s / 13 chunks` 全程 `underflows=0 / source_stalls=0 / send_timeouts=0 / rate=25.000 Msps / MCR=50.000 MHz / shm`**，UB482 `used=13 / 3D 1.5 m / truth P95 1.86 m`（`OBSVMA_max=14`）、Mi 10 `rf_effective=true / used_max=6`，稳定性与速率正式达标。
- **`20.46 Msps` 宽带长跑 USB3/CPU/RT 边界（`M13-3` → `M14-3`）**：`M14-1` 已将 `20.46M` 块生成缩至 `9.62–9.82 s/30 s`（`3.1×` 实时），`14-3B` 1005.97 s / 36 块跑出全段无中断定位（`matched=785 / 20189.5 m / P95 3.23 m / 3D 13.89 m / RMSE 0.102 m/s`）；但实测暴露服务器 `gnss-web.service` 以 `LimitRTPRIO=0` / `AmbientCapabilities=` 空运行，导致 `tx.log` 仍打印 `thread: realtime priority unavailable (normal priority)`（`14-3A uf=19`、`14-3B uf=2`）。已于 `deploy/systemd/gnss-web.service` 补齐 `LimitRTPRIO=99` + `AmbientCapabilities=CAP_SYS_NICE`，需 `sudo bash deploy/install.sh` 生效后重跑 `14-3A/3B` 完成 `uf=0` 收口。
- **定时起播的 `send_timeouts=2` 与 RT 服务权限前提（`M14-2` → `M14-3`）**：`--start-delay 2` 时 UHD 约 50 ms 即填满 `num_send_frames`，随后 `send()` 需等待硬件时间到达 `now + 2 s`，按 `0.5 s` 超时返回 2 次 0 字节进度；`gnss-tx` 现已将启动窗（`elapsed < start_delay + send_timeout` 且 `start_delay > 0`）单独计入 `startup_timeouts`（`14-3A/B/C` 实测稳态 `send_timeouts` 均已清零，仅 `startup_timeouts=2`）。同时，`uhd::set_thread_priority_safe(1.0F, true)` 生效依赖 `deploy/systemd/gnss-web.service` 中的 `LimitRTPRIO=99` 与 `AmbientCapabilities=CAP_SYS_NICE`（`sudo bash deploy/install.sh` 部署）。
- **屏蔽箱 C/N0 饱和与线性门限（`M4-2c` → `M12-1` 已完成）**：2026-12-02 重启扫频揭示 `80 dB` 以上 UB482 C/N0 已饱和；2026-12-03 `M12-1` 改用单会话免重启 `POST /quick/gain`（`85→50 dB`）完成 GPS/B1I/GAL/GLO 4 频段实测：**全程 `uf=0 / stalls=0`**，真实起锁门限为 **60 dB**（55 dB 失锁），`60→85 dB` 线性斜率 **0.55–1.00 dB/dB**。

### 4.1e 2026-12-03 Wave 12 新增：在线调增益与台架体检

- **在线调增益（`M12-1`）**：`gnss-tx --control-file` 由独立线程每 100 ms 读一次 `gain=<dB>`（原子量 + 代际计数），UHD 送样循环只在 `send()` 批次间应用，**热路径无文件系统调用**；`POST /api/v1/quick/gain` 原子写控制文件并审计，停发即删。验收要求单会话 85→50 dB 逐级降档全程 `underflows=0`（实测数据见 `EVIDENCE_LOG.md`）。
- **降增益的真实语义**：B210 `set_tx_gain` 只改变 TX 链增益；在屏蔽箱 + 固定衰减下，`80 dB` 以上 UB482 C/N0 已饱和（斜率≈0 dB/dB），真正失锁通常出现在 `≤60 dB`，所以标定必须一次会话从高到低扫，不要重启流。
- **台架体检**：开播前跑 `python/bench_preflight.py`（或点 Web「台架体检」）；它聚合 FPGA MD5、UHD、NO_TX、`/dev/shm`、COM5、残留 `:5001` 与 ADB，任何 FAIL 都带恢复建议（断电重插 / quick/stop / 清理 /dev/shm / 关掉残留客户端）。
- **全栈门禁**：`scripts/check_all.sh`（`--skip-web` / `--quick`）串行跑 Rust fmt/clippy/test、CTest、Backend pytest、Python pytest、`render_progress --check`、Web vitest + build。

### 4.2 安全串口操作注意
- **严禁执行 `CONFIG SIGNALGROUP`、`freset` 或随意 `saveconfig`**：桌面复核 Unicore 官方命令手册确认，`CONFIG SIGNALGROUP` 属于 **Nebulas-IV（UM980/UM982）** 频组指令（且全频组均包含 B3I），在 UB482（Nebulas-II R3.00）上无只读查询且修改会**自动保存并可能重启**，无法回滚，故已**永久禁用**；`freset` 亦会抹除网络/串口配置。全程仅使用 `versiona/config/mask/mode/loglist/antennaa/bestposa` 等只读指令。
- `#ANTENNAA` 返回 `OFF,OFF,OFF,0`：无天线或接入无 DC 偏置的传导衰减链时显示 `OFF` 属常态，排查物理通路时请配合发送 GPS L1 C/A 基线观察 `OBSVMA` / `$GPGSV` 载噪比。
- **QZSS 映射与流式运行注意**：实测确认 UB482 将解码的 QZSS 194/195 星历写入 `#GPSEPHEMA` 的 PRN `34`/`35` 号段（`receiver_probe.py` 已自动归类为 `QZS`）；高采样率验证前请先确认服务器 `/dev/shm` 空闲 `≥12.5 GB` 再用 `loop=true`。
