# 项目状态（2026-11-27）

> 最新交接以 `AGENTS.md` 和 `docs/VALIDATION.md` 为准；本文件保留历史实现细节。
>
> **2026-11-27 摘要**
>
> - 单信号 16 个：GPS L1 C/A/L1C/L2C/L5；Galileo E1/E5a/E5b；BeiDou B1I/B1C/B2I/B2a/B2b/B3I；GLONASS G1/G2；QZSS L1 C/A。
> - GNSS-SDR PASS 11 个；手机端到端 4 个（GPS L1、Galileo E1、B1I、GLONASS G1）；QZSS 已通过 GPS+QZSS 诊断组合达到 `used=3 / 3D Fix`；QZSS-only/GLONASS G2 手机待测。
> - 存储 v2：`config/inputs/library/runs/tmp/archive`；星历 `library/ephemeris/`；任务 `runs/`。
> - B210 USB3 5000M；`gnss-tx --channel 0|1`；QZSS 电文（专用码/历书/epoch-health/IODC/AODO）已实现。
> - **手机验证链**：GNSScope 1.2.0（ADB Intent + tag + 前台锁屏采集），`phone_validate.py` 一键安装/采集/拉日志/判定，`receiver_probe.py phone --truth` 对 truth.csv 做时间匹配与水平/速度误差。
> - 详细矩阵、阻塞和计划表见 `docs/VALIDATION.md` 第 3、8、9 节。


## 已完成

### 服务器与设备

- 服务器：Ubuntu 24.04.4，i7-13700F/24 线程，31 GB RAM，137 GB 空闲；Docker 28.4、Node 22、Python 3.12、Git 2.43。
- B210：`b210mini` 克隆，序列号 `2548123`，UHD 4.6.0，USB3 5000M，`type=b200`。
- FPGA：自定义 blackSDR，MD5 `f8a3511c7a2a5d13ed07a494b49c874e`，与本地一致；已备份到 `/home/emba/workspace/gnss/fpga/`。
- 无 GPSDO：内部时钟，功能验证可用；定量时间/速度测试需外部 10 MHz + PPS。

### 代码与部署

- 本地仓库：`C:\Onedrive\Workspace\addx\GNSS\gnss-b210`
- 远程 bare 仓库：`/home/emba/workspace/gnss/repo/app.git`
- 部署目录：`/home/emba/workspace/gnss/app`（post-receive 自动 checkout）
- SSH：`~/.ssh/id_ed25519_gnss_b210` + `~/.ssh/config` 的 `gnss-b210` 别名
- systemd：`gnss-web.service`（enabled + active，0.0.0.0:8080）
- sudoers：`/etc/sudoers.d/gnssctl`，允许 `emba` 免密 `systemctl`/`journalctl gnss-web`
- 前端：React + Vite + Ant Design，已构建并由后端托管
- 后端：FastAPI `/api/v1/version`、`/api/v1/health`、`/api/v1/devices`、`/api/v1/settings`
- 脚本：`doctor.sh`、`build.sh`、`gnssctl.sh`、`start.sh`、`stop.sh`、`connect.ps1`、`disconnect.ps1`
- 文档：ARCHITECTURE / API / DEPLOY / SAFETY / DEVICE_B210 / ROADMAP / BUILD

### 已实测

- `doctor.sh` 全绿（FPGA/device/UHD/USB/disk/port/toolchain）。
- `/api/v1/health` 返回 `ok=true`，FPGA/设备/USB/磁盘全通过。
- 页面 `http://192.168.100.247:8080`（局域网直连）可打开 Dashboard。
- `gnssctl status/restart` 免密可用。
- 地图页可用：Leaflet + OSM/Esri/Carto/高德栅格（GCJ-02）切换；点击加点；OSRM 路线规划（实测 1.99 km / 206 s / 7 步）。
- 一键任务台：设备/信号状态条 + 全屏地图 + 运动类型 + 一键生成并发射；地图右键可直接启动静态模拟。
- 快速 API：`POST /api/v1/quick/start` 后台完成“轨迹 → IQ → 发射”，`GET /api/v1/quick/status` 返回进度/发射状态；默认参数落盘复用。
- **持续发射（流式）**：默认开启；每 60 s 生成一段写入 `/dev/shm`，`gnss-tx --follow-dir` 连续读取并删除已播段，GPS 时间连续，直到点「停止」；磁盘占用稳定（约 3 段），60 s 边界约 1 次 underflow。
- 生成加速：Rust 合成按 100 ms 分块多线程；180 s IQ 从约 2 min 降到 29 s，30 s 降到 4.5 s。
- 真实 B210 发射已完成多次：5 s / 30 s / 60 s / 90 s，underflows=0；30 s 全链路经任务台发射；持续模式实测 80 s（Nairobi）underflows=1。
- 测试点默认改为 **Nairobi (-1.2864, 36.8172, 1795 m)**；国外默认 OSM（Esri 在当前网络不可达）。

## 当前界面

- **任务台（默认首页）**：顶部设备/FPGA/USB/TX/GPSDO/磁盘状态与任务状态；左侧全屏地图（静态点/路径切换、底图切换、右键菜单、自动 fit）；右侧 GNSS 方式选择（已实现/规划中）、信号摘要、默认参数、运动类型 10 选 1、持续发射开关、一键「开始持续模拟」、流式生成/发射进度、停止按钮。
- 默认参数只需配置一次（星历、时长、C/N0、增益、星数、仰角、起始时间、持续发射、生成后发射）。默认发射增益 **20 dB**，数字衰减 **0 dB**（手机贴近测试时再按需增加）。
- Dashboard：设备/FPGA/UHD/USB/磁盘/GPSDO/安全状态。
- 场景/地图（高级）：Leaflet、国内/国外免 key 底图切换、航点、OSRM 路线、保存路线。
- 运动剖面：10 个预设（步行/骑行/电助力/摩托/城市/高速/卡车公交/火车/无人机/船）、阶段模板（城市走走停停/高速/步行/骑行/摩托/停车转弯）、分阶段参数表、10 Hz 轨迹预览、速度曲线、保存轨迹 CSV。
- GNSS 配置：支持矩阵（GPS/Galileo/BeiDou/GLONASS/SBAS/QZSS/NavIC），按单系统选择；已实现 GPS L1 C/A/L1C/L2C/L5、Galileo E1/E5a/E5b、BeiDou B1I/B1C/B2a/B2b/B3I、GLONASS G1 C/A；星历/时间/采样率/频点/CN0/仰角/静态点/轨迹选择，创建任务。
- 地图：默认高德（GCJ-02），国外可切 OSM/Esri/Carto；Leaflet subdomains 白屏已修复。
- 星历：上传/列表/删除 RINEX。
- 任务/发射：生成任务列表、启动/停止、日志、产物下载。
- 设置：运行配置/设备/安全状态。

## 已完成的模块

- 自研 Rust GPS L1 C/A 核心：RINEX 2、广播星历、Sagnac、C/A、LNAV 子帧 1/2/3/4-18、每毫秒相位插值、IQ16、truth、SigMF、manifest；GPS 42 项测试 + Galileo 新增测试通过。
- 自研 Galileo E1 核心：RINEX 3 Galileo 解析、Kepler 广播轨道/钟差、E1-B/E1-C 主码、CS251 二级码、BOC(1,1)/CBOC、I/NAV 字 1-6、CRC-24Q、卷积编码与 30×8 交织。
- 自研 BeiDou B1I 核心：RINEX 3 C 记录解析、BDT 时间（GPS−14 s，周 +1356）、B1I 主码（2046 码片）、D1 电文（MEO/IGSO，50 bps、20 ms/bit、300 bit 子帧、5 子帧/30 s）、NH20 二级码、BCH(15,11)+BCH(30,15) 校验与交织；GEO/D2 暂不生成。最小采样率 4.092 Msps，载波 1561.098 MHz。
- 自研 GPS L5 核心：I5/Q5 10230 码（10.23 Mchip/s、1 ms、XA/XB 13 级 Gold）、NH10/NH20（1 kchip/s）、CNAV 300 bit/6 s（前导 0x8B、PRN、type、TOW、CRC-24Q、连续卷积 1/2、100 sps）、MT10/11 星历 + MT30 钟差/群时延/电离层 + MT33 UTC；1176.45 MHz、20.46 Msps、BPSK(10)，数据 I5 + 导频 Q5 正交。
- 自研 GPS L2C 核心：27 级 LFSR（poly `0o445112474`）CM 10230 码/20 ms + CL 767250 码/1.5 s，按码片时分复用为 1,534,500 时隙（1.5 s、1.023 Mchip/s，偶数时隙 CM、奇数 CL），导航符号只加在 CM 时隙；复用同一 CNAV 300 bit，L2C 为 12 s/50 sps（TOW 计数仍为 6 s LSB，每条电文 +2）；1227.60 MHz、最小 2.046 Msps、BPSK(1)。
- 自研 GPS L1C 核心（2026-11-25，**信号链完成，仅自检**）：Weil 码（10223 Legendre + 7 chip 插入，63 PRN，数据/导频各 10230 chip/10 ms/1.023 Mchip/s）、1800 chip 导频二级码（100 sps、18 s）、CNAV-2 1800 symbol/18 s（TOI+BCH(51,8)、SF2 600 bit、SF3 274 bit、CRC-24Q、LDPC(1200,600)/(548,274)、46×38 交织）、L1C-D（BOC(1,1)）+ L1C-P（TMBOC(6,1,4/33)，fs<12.3 Msps 退化为 BOC(1,1)）正交、1:3 功率；1575.42 MHz、最小 2.046 Msps。自带解码自检（BCH/LDPC/CRC/星历/UTC 回环）。GNSS-SDR 0.0.19/0.0.22 无 L1C 接收链，`validate_iq.sh GPS_L1C` 明确返回 SELF-CHECK ONLY，不伪造 PASS。
- 自研 Galileo E5a 核心：E5a-I/E5a-Q 10230 码（14 级 Gold，G1 poly 0x28d8 / G2 poly 0x20a1）、E5a-I CS20 数据二级码、E5a-Q CS100 导频二级码、F/NAV 500 bit/10 s（12 bit 同步、214 bit 数据、CRC-24Q、6 bit 尾、卷积 1/2、8×61 交织、50 sps）、页 1-4 星历/钟差/电离层/GST-UTC、页 5/6 历书；1176.45 MHz、20.46 Msps、BPSK(10)，数据 E5a-I + 导频 E5a-Q 正交。
- 自研 BeiDou B1C 核心（2026-11-25，**信号链完成，仅自检**）：B1C-D/B1C-P 10230 码（10243 Legendre 截断 Weil，63 PRN，数据/导频独立 w/p 表）、1800 chip 导频二级码（3607 Legendre 截断，100 sps、18 s）、B-CNAV1 1800 symbol/18 s（100 sps、BCH(21,6)+BCH(51,8)、SF2 LDPC(200,100)、SF3 LDPC(88,44)、CRC-24Q、36×48 交织）、B1C-D BOC(1,1) + B1C-P QMBOC(6,1,4/33)（复子载波，BOC(6,1) 相位正交）、1:3 功率；1575.42 MHz、最小 2.046 Msps。自带 B-CNAV1 解码自检（BCH/LDPC/CRC/星历/UTC 回环）。GNSS-SDR 无 B1C 接收链，`validate_iq.sh BDS_B1C` 明确返回 SELF-CHECK ONLY，不伪造 PASS。
- 自研 BeiDou B2a 核心（2026-11-25，**信号链完成，仅自检**）：B2a-D/B2a-P 10230 码（13 级 Gold、G2 在 8190 复位，63 PRN）、数据 5 chip `00010` 二级码、导频 100 chip Weil 二级码、B-CNAV2 600 symbol/3 s（200 sps、24 bit 前导 0xE24DE8、288 bit 信息 + CRC-24Q + GF(64) LDPC(96,48)）、MT10/11/30-34/40；1176.45 MHz、20.46 Msps、BPSK(10)，数据/导频正交。自带解码自检（LDPC 奇偶 + CRC + 前导/PRN/SOW）。GNSS-SDR 无 B2a 接收链，`validate_iq.sh BDS_B2A` 明确返回 SELF-CHECK ONLY，不伪造 PASS。
- 自研 BeiDou B2b 核心（2026-11-25，**信号链完成，仅自检**）：B2b_I 单数据支路（ICD 未定义导频；无二级码）、10230 码（13 级 Gold，G1 poly 0x192c / G2 poly 0x1301，G2 在 8190 复位，PRN 6–58 共 53 个码，逐项匹配 ICD 表 5-1 首/末 24 码片）、B-CNAV3 1000 symbol/1 s（1000 sps、16 bit 前导 0xEB90、PRN 6 bit、保留 6 bit、486 bit 信息 + CRC-24Q + GF(64) LDPC(162,81)、972 bit 编码）、MT10 星历 / MT30 钟差+UTC / MT40 BGTO+历书；1207.14 MHz、20.46 Msps、BPSK(10)。GF(64) 生成矩阵与 ICD 附录编码示例逐符号一致；IQ→解调→LDPC→CRC 端到端自检 7/7 帧通过。GNSS-SDR 无 B2b 接收链，`validate_iq.sh BDS_B2B` 返回 SELF-CHECK ONLY。
- 自研 GLONASS G1 核心：RINEX 3 `R` 记录解析（PZ-90 位置/速度/加速度、时钟、γ、健康、频点）；511 chip 共用 m 序列（511 kchip/s、1 ms）；PZ-90 状态矢量 RK4 积分（J2 + 旋转坐标系，与 RTKLIB `geph2pos` 一致）；GLONASS 时间 = UTC+3 h；GNAV 字 1–5（85 bit、8 bit Hamming、差分 + meander、100 sym/s、30 bit 时间标记）；每星独立 FDMA 载波 `1602 MHz + k*562.5 kHz`；10 Msps、中心 1602 MHz。历书字 6–15 目前为零填充合法占位。
- 自研 C++/UHD 发射器：IQ16 流式、定时首包、underrun 统计、dry-run、serial/`GNSS_ALLOW_TX` 门禁。
- 运动引擎（Python）：WGS84/ECEF/ENU、折线弧长、梯形/三角形速度、显式阶段、10 Hz 采样、校验、7 个测试通过。
- 星历/任务/轨迹 API：上传、列表、任务状态机、轨迹 CSV、TX dry-run。
- 一键编排（`services/quick.py`）：路径模式自动生成轨迹并落盘，任务完成后自动启动 `gnss-tx`，状态/进度/日志/停止全部有接口；持久化默认参数（`data/config/defaults.json`）。
- 持续流式发射：`/dev/shm` 环形分块 + C++ `--follow-dir`（播完即删）+ 轨迹时间切片；静态时 GPS 时间连续推进，路径到终点后原地保持；停止/失败自动清理。
- 多线程合成（`crates/gnss-synth/src/synth.rs`）：100 ms 分块、最多 12 worker、每毫秒独立噪声种子；结果可复现。
- 自研 L1 验证器 `python/verify_l1.py`。

## 实测结果

- 10 s / 5 Msps：`rf.iq` 200 MB；truth 808 行；8 颗星；AGC 2926.9；clipping 0。
- 自研 verifier：PRN 24 z=27.5 @750 Hz；PRN 15 z=28.5 @-1750 Hz；PRN 5 z=29.0 @-2500 Hz；与 truth Doppler 一致。
- LNAV：子帧 1 解出 TOW/WN/health/af0，10 个 word 奇偶通过。
- Web 任务：静态 5 s、路线 5 s 均 finished；产物 `rf.iq`/`truth.csv`/SigMF/manifest。
- 路线任务 truth：ECEF/经度/速度随时间变化（0→6 m/s）。
- TX dry-run：真实 IQ 5 s/5 Msps/MCR 40 MHz，未打开设备、未发射。
- 真实 TX：5 s / 30 s / 60 s / 90 s / 1575.42 MHz / gain 0，underflows=0，已实际发射。
- **2026-11-23 手机 3D Fix 成功**：In Use 9，模拟位置 Nairobi；参数 2.5 Msps / MCR 40 MHz / gain 20 / 数字衰减 0 / CN0 45 / 最新星历。GNSS-SDR 独立验证位置 -1.2864, 36.8172, 1794 m。
- 定位关键修复：伪距钟差符号 `range/c - clock_bias`、GPS 奇偶链跨子帧（word10）、Cuc/Cus 16 位、TGD 高字节、page18/25 每帧、MCR 40、最新星历。
- **2026-11-23 双系统手机实测（仅诊断）**：可见 12 颗 GPS + 4 颗 Galileo，In Use 12，但 3D Fix 在成功/无定位间跳动；因此按需求改为**单系统**，当前默认发射 GPS-only，手机恢复稳定。组合模式仅保留在底层，不在 UI 提供。
- **2026-11-25 BeiDou B1C（信号链 + 自检）**：新增 B1C-D/B1C-P（10230 截断 Weil 码、1800 chip 导频二级码、B-CNAV1 BCH/LDPC/CRC/交织）、BOC(1,1)/QMBOC(6,1,4/33)、1575.42 MHz、最小 2.046 Msps；`cargo test` 覆盖码表（对 ICD 首/末 24 chip）、B-CNAV1 星历/UTC 回环、LDPC/CRC/BCH 错误检测、2×N 通道、QMBOC 子载波相位。生成 8 s / 20.46 Msps IQ（654 MB，clipped 0），truth 仅 B1C-D，SigMF `signal=B1C`；独立 FFT 相关在 truth 多普勒处 B1C-D 峰值/中值 17（20 samples/chip）。无 GNSS-SDR B1C 接收链，`validate_iq.sh BDS_B1C` 为 SELF-CHECK ONLY，接收机验收待后续。
- **2026-11-25 GLONASS G1 自研链路验证**：`--glonass`、10 Msps、中心 1602 MHz、120 s 文件；GNSS-SDR 0.0.19 `1G` 链捕获/跟踪 6 颗（R22/R07/R06/R21/R23/R13），C/N0 42–52.5 dB-Hz，GNAV CRC 正确并解出星历/UTC，4155 个 PVT；最后历元 2D 2.0 m、3D 10.1 m（垂直约 −10 m，主要来自 PZ-90 坐标按 WGS84 解释 + 未建模电离层/对流层）。`validate_iq.sh GLONASS_L1` PASS。
- **2026-11-23/24 Galileo E1 自研链路（已修复并验证）**：E1-B/E1-C 4092 碼、CBOC(6,1,1/11)（窄带退化为 BOC(1,1)）、I/NAV 字 1-6、CRC-24Q、卷积码/交织均按 OS SIS ICD 实现并通过 ICD FEC 向量测试。GNSS-SDR 可捕获/跟踪并解码 Galileo 星历、IONO/UTC，CRC 正确。**2026-11-24 修复 Galileo-only 定位问题**：根因是 E1 码周期为 4 ms，`plan_channel` 每 1 ms 步进时丢掉了 elapsed 项，码相位每毫秒跳 1023 chips（1/4 周期），接收机无法相关；同时修正 I/NAV 奇数秒页起始、15 页/30 s 字分配、SSP 0x04/0x2B/0x2F、word 0 的 WN/TOW、E1-B 数据极性，以及 I/NAV/CS25 的采样点。GNSS-SDR 静态与运动均定位正确，手机 Mi 10 Galileo-only **6–7 可见 / 5–7 参与 / 3D Fix / hAcc 3.8–9.9 m**。
- **2026-11-24 Galileo 手机与运动实测（静态 + 连续运动）**：直播 IQ 由 GNSS-SDR 锁定 E05/E08/E13/E15/E34 并定位；手机重启/清 aiding 后 Galileo-only 静态 **7 可见 / 7 参与 / 3D Fix / hAcc 9.9 m**（39.335697, -98.900767）；持续 route + **240 s hold** 后手机保持 **7/7**，速度 **9.97–10.01 m/s**，位置从 39.33570 连续移动到 **39.34111**（终点误差约 1 m），按 1 m/s² 减速到 0；GNSS-SDR 同样跟踪整段轨迹。关键操作：切换信号/星座后需重启手机或清 aiding 做全空搜索，Galileo 首次锁定/星历约 30–90 s；运动测试要在 hold 内先锁定，避免运动开始后才重捕。
- **2026-11-25 用户确认**：GPS L1 C/A、Galileo E1、BeiDou B1I 的静态与动态（路线运动）均已实测可行。
- **2026-11-25 Galileo I/NAV 历书**：已按参考 `ComposeAlmWords` 从 36 颗 SV 的健康星历生成 I/NAV 字 7–10 历书块；GNSS-SDR 收到 `New Galileo Almanac data` 并 `Saved Galileo almanac data`，当前时间 retime 的 120 s 文件仍正常 PVT。手机 `alm=true` 需要完整 12 分钟历书周期，留待长时测试。
- **2026-11-24 BeiDou B1I 自研链路（GNSS-SDR 验证通过）**：RINEX 3 C 记录、BDT 时间、B1I 主码、D1 子帧 1/2/3 电文（BCH 校验 + 交织，逐位对照 ICD 与参考实现验证）、NH20 二级码、4.092 Msps 最小采样率、1561.098 MHz 载波；CLI/后端/Web 已接入单系统 B1I 选项。GNSS-SDR 0.0.19 可捕获/跟踪、解码 DNAV 星历/历书并完成 B1I-only PVT：静态 Nairobi 平均误差约北向 -6 m / 东向 +16 m，末次 fix -1.28649, 36.81737, 1810 m（7 颗）；150 s 运动轨迹也能跟随到终点。**关键修复**：D1 `toe` 是 17 位、8 s LSB、跨子帧 2/3 拆分（此前误写成 20 位拆分，接收机解出的 toe 小 8 倍，导致 PVT 完全失败）；BDS 轨道 Ω 节点必须使用 BDT toe 而不是 GPS 时间 toe（否则固定东向约 6.5 km 偏差）；D1 子帧 4/5 已实现 72 页（36 分钟）历书周期：子帧 4 的 1–24 页为 SV 1–24，子帧 5 的 1–6 页为 SV 25–30、8 页为 WNa、11–23 页按 AmID 1/2/3 承载 SV 31–43/44–56/57–63、24 页为扩展健康页；基础页 AmEpID 改为 ICD 值 `11b`（GNSS-SDR 只在 `AmEpID==3` 时解析扩展页）；同时修正子帧 4/5 的 BCH 拆分（旧代码按奇/偶位拆 A/B，接收机解交织后历书字段会错位，因 0.0.19 从不发布历书而一直未暴露）。验证：70 s B1I 文件（4.092 Msps）GNSS-SDR 0.0.19 捕获/跟踪 12 颗、606 个 PVT 解、3D 误差 39 m（PASS）；遥测 dump 解出 subframe 5 第 11 页 AmID=1 → SV 31，sqrtA 与 RINEX C31 一致。B210 发射 B1I 必须用 **40.92 MHz MCR**（40 MHz 只能得到 4.0 Msps，`gnss-tx` 会拒绝）。GEO（D2）、子帧 5 第 7/8 页的 1–30 健康字、UTC/系统时差与 B1C 仍为规划中；B2a/B2b 已实现（仅自检）。
- **2026-11-25 BeiDou B3I（已验证）**：新增 B3I 10230 码、1268.52 MHz、20.46 Msps 通道，复用 D1 子帧与 NH20；GNSS-SDR 可捕获 7 颗并解出 almanac/iono/ephemeris。此前约 11% PVT 坏解的根因是 **GNSS-SDR B3I 跟踪块默认 `extend_correlation_symbols=1`（1 ms）**，而 D1 为 50 bps/20 ms；设为 **20** 并开启 PVT 平均后 **0/6956 坏解**，`validate_iq.sh` 240 s 文件 **PASS**：末次 39.3357/-98.9008/1784 m（2D 2.0 m，3D 11.4 m）。
- **2026-11-25 Galileo E5b**：新增 E5b-I/E5b-Q（10230 码、CS100 二级码、1207.14 MHz、20.46 Msps、BPSK(10)），复用 I/NAV/CRC/交织/历书；`validate_iq.sh GAL_E5B` **PASS**：6 颗捕获/跟踪、586 个 PVT 解、末次 39.3357/-98.9006/1763 m，3D 误差 **36.5 m**。手机不支持 E5b，验证使用 GNSS-SDR/专业接收机。
- **2026-11-25 GPS L5**：新增 I5/Q5 10230 码（13 级 XA/XB Gold，XA 在 8190 码片短周期复位）、NH10/NH20、CNAV MT10/11/30/33（300 bit、CRC-24Q、连续卷积 1/2、100 sps）、1176.45 MHz、20.46 Msps；数据 I5 + 导频 Q5 正交，truth 只写 L5I。CLI `--gps-l5`、后端/Web 已接入单系统 L5。`validate_iq.sh GPS_L5` **PASS**：5 颗捕获/跟踪、解码 CNAV 星历/UTC/iono、1495 个 PVT 解，末次 39.3360/-98.9011/1725.6 m，3D 误差 **80.3 m**（90 s 静态，Nairobi）。GNSS-SDR 需 `Tracking_L5.extend_correlation_symbols=10`（整 10 ms 符号相关），否则 L5 的 TOW/伪距插值会出现约 60 ms 偏差、PVT 无法收敛。
- **2026-11-25 GPS L2C**：新增 CM/CL 27 级码（CM 10230/20 ms、CL 767250/1.5 s、偶奇时隙复用为 1,534,500 时隙/1.5 s）、CNAV 12 s/50 sps（与 L5 同一 300 bit 电文，TOW 6 s LSB 每条 +2）、1227.60 MHz、2.046 Msps、BPSK(1)；导航符号仅加在 CM 时隙（`data_chip_parity=Some(0)`）。码表用 IS-GPS-200M 表 3-IIa/3-IIb 与 GNSS-SDR 0.0.22 `GPS_L2C.h`、GNSS-matlab/Gleason 三方交叉核对，CM 前 24 chip 与 GNSS-SDR 独立生成器逐位一致。`validate_iq.sh GPS_L2C` **PASS**：6 颗捕获/跟踪、C/N0 中位数 42.6 dB-Hz、解出 CNAV 星历、3904 个 PVT 解，末次 -1.28643/36.81720/1768.3 m，3D 误差 **26.9 m**（120 s 静态，Nairobi）。GNSS-SDR 的 L2C 跟踪只相关 CM（CL 时隙按零处理，约 3 dB 损失），且采集多普勒步长需从 100 Hz 改为 **10 Hz**，否则 1.5 Hz PLL 拉不进约 40 Hz 的残余频差、CNAV 无法解码。
- **2026-11-25 Galileo E5a**：新增 E5a-I/E5a-Q 10230 码（14 级 Gold，G1 poly 0x28d8 / G2 poly 0x20a1）、E5a-I CS20 数据二级码、E5a-Q CS100 导频二级码、F/NAV 500 bit/10 s（214 bit 数据 + CRC-24Q + 6 bit 尾、卷积 1/2、8×61 交织、50 sps，页 1-4 星历/钟差/iono/GST-UTC，页 5/6 历书）、1176.45 MHz、20.46 Msps、BPSK(10)；数据 E5a-I + 导频 E5a-Q 正交，truth 只写 E5a-I。CLI `--galileo-e5a`、后端/Web 已接入单系统 E5a。`validate_iq.sh GAL_E5A` **PASS**：8 颗捕获/跟踪、CS100 锁定、30 个 F/NAV 页 CRC 正确（0 错）、900 个 PVT 解，末次 39.3358/-98.9007/1796.0 m，3D 误差 **12.8 m**（90 s 静态，Nairobi；E5a 跟踪 C/N0 约 33 dB-Hz）。
- **2026-11-25 BeiDou B2b（信号链完成，仅自检）**：B2b_I 单数据支路、1207.14 MHz、20.46 Msps、BPSK(10)，53 个码（PRN 6–58）逐项匹配 ICD 表 5-1，B-CNAV3 1000 sps/1 s + GF(64) LDPC(162,81) + CRC-24Q，MT10/30/40；CLI `--beidou-b2b`、后端/Web 已接入单系统 B2b。验证：ICD 附录编码示例（81→162 符号）逐符号一致；8 s / 20.46 Msps IQ（6 颗，654.7 MB）`clipped=0`、`max|sample|=16460`；对 PRN 29 的解调端到端解出 7/7 帧（前导/PRN/MesType/SOW/LDPC/CRC 全部通过，SOW 345934–345940）。GNSS-SDR 无 B2b 接收链，`validate_iq.sh BDS_B2B` 返回 SELF-CHECK ONLY（退出码 3）。
- **关键修复**：BOC/CBOC 子载波必须锁定到码片网格（用连续码相位计算），不能按 ms 边界重置，否则跟踪立即失锁。
- **2026-11-24 远端 Nairobi 手机 3D Fix 成功**：新增 GPS **almanac 子帧 4/5**（按 PRN 偏移页序列，1–3 帧收齐）；手机飞行模式 + 清 aiding data 后全空搜索，配合 gain 85/衰减 0/最新星历，Nairobi 静态 **10–11 颗、3D Fix、3–4 m**，位置 -1.2864, 36.8172。手机物理位置在中国，已证明远端欺骗可行。
- **2026-11-24 B1I 手机 3D Fix 成功**：4.092 Msps + MCR **40.92 MHz** + gain **89.75** + CN0 **50** + `bds_max_sat=10`，飞行模式、清 aiding 后重启手机，GPSTest 可见 **10 颗 BDS**，可用 10 颗，C/N0 约 45–50，3D Fix 稳定 3 分钟以上，位置 **-1.286392, 36.817244**，高度 1760 m，hAcc **9.9 m**。关键操作：清 aiding 后 GNSS 引擎可能停止扫描，**重启手机**才恢复；CN0 55 会造成前端饱和，反而 0 颗可见。
- **2026-11-24 任意仿真时间与显示时区**：超出上传星历的时间不再直接失败；后端自动把广播星历参考时刻移动到目标时刻（`--retime`），并按各系统 toe LSB 对齐（GPS 16 s、BDS 8 s、Galileo 60 s）。GPS 任意未来时间实测可 3D Fix（2026-11-29 16:15 UTC，-1.2864/36.8172，hAcc 约 3 m）。新增 UI 显示时区设置，默认 **UTC+8 北京时间**，可配置；自定义时间按该时区输入，导航电文仍写 UTC 对应的 GPS/Galileo/BDT 时间。
- **2026-11-24 任务台系统联动与设置页**：`signal_profiles` 自动匹配采样率/增益/C-N0/卫星数/路线保持；新增完整「设置」页：显示时区、自推开关、默认 RF/运动参数、星历获取、设备信息。
- **2026-11-24 Android GNSS 调试 App**：已拆分为独立工程，移出本仓库（本地路径 `../android-gnss-probe/`）；本仓库只保留 GNSS 模拟平台代码。
- **2026-11-24 任务台系统联动与仿真时间**：`GET /quick/defaults` 增加 `signal_profiles`，选择 GPS/Galileo/BeiDou 时自动套用采样率、C/N0、增益、卫星数上限、路线起始保持时间（B1I 180 s）；任务台新增系统卡片、推荐参数恢复、仿真时间卡片（当前/星历中点/自定义），显示 UTC、GPS、Galileo GST、BDT 周/秒，并把 `start` 写入导航电文；`GET /time/scales` 提供换算。B1I 样例已验证 `start=2026-11-24T05:30:00Z`、`fs=4.092 Msps`、`bds_max_sat=10`、`route_hold_s=180` 全部进入任务参数。
- 手机网络辅助开启时只搜索本地可见 PRN，Nairobi 会 In View=0；关闭网络/飞行模式并清 aiding 后才会全空搜索。实时发射改为 **300 s 分块**，每块开头用前一帧预热 LNAV 奇偶链，跨块保持 fix。
- **分块边界根因修复**：`gnss-tx` 原来在 EOF 时同步删除 2.8 GB 分块，阻塞 USRP 导致 underflow，手机 10/12 颗 CN0 突降并失去 3D；改为后台线程异步回收后，实测连续 **752 s / 5 块 underflows=0**，Nairobi 3D Fix 保持（8–9 颗，hAcc 3.8 m）。
- 一键任务台实测：静态 10 s、路径 20 s（0.95 km，car_city）均生成成功；30 s 静态任务经任务台完成生成 + 真实发射，退出码 0。
- 生成性能：30 s/5 Msps 4.48 s（543% CPU）；180 s 29.0 s（500% CPU），输出 3.6 GB，clipping 0。
- 持续模式：Nairobi 静态实测，300 s 分块、后台异步回收旧块，跨 5 块 underflows=0，3D Fix 保持；tmpfs 自动清理。
- 路径持续：Nairobi 两点路线 7.77 km，预计运动 656 s；分块轨迹切片正确（第 2 段起点纬度已插值到 36.8231）。
- **2026-11-24 路线运动手机实测成功**：Nairobi 2.2 km 路线（先东后北，car_city 12 m/s），前 60 s 原地保持，之后手机 3D Fix 持续，速度 43 km/h，终点 -1.2764,36.8272，hAcc 3.8 m；跨 300 s 分块边界 underflows=0。冷启动建议 120 s hold（已设为默认）。
- **2026-11-24 高级运动参数实测**：120 s 原地保持 → 1 m/s² 加速到 5 m/s → 匀速 → 1 m/s² 减速 → 终点停留 10 s；手机速度 0→4.99 m/s→0，7 颗参与，hAcc 3.8 m，300 s 分块 underflows=0。任务台新增目标速度/加减速/终点停留覆盖，保留 10 个运动预设。
- **2026-11-24 逐段运动**：路径队列每段可单独设置速度与停留秒数；后端按段限制速度、在停留点减速停车再起步，非停留段连续通过；保存/加载路线会保留逐段参数。非持续任务自动把 duration 延长到覆盖整条路线，避免路线被截断。已用两段路线（10 m/s + 停 20 s + 3 m/s）验证 truth 速度/位置与时间戳严格递增。
- 默认参数：自动使用最新星历（当前 `eph_3a7775a968`），起始时间选“当前时间”；2.5 Msps、gain 85、数字衰减 0、MCR 40；右键菜单可一键启动静态持续模拟。
- **2026-11-27 手机验证链实测（Mi 10 / Android 13 / adb `e03e3272`）**：GNSScope 1.2.0 通过显式 Intent 启停；`tag` 写入 session_start 和每条 state；锁屏 15 s 期间仍每秒写 state（`bg_smoke` 24 条）；`phone_validate.py` 全流程（安装→授权→采集 35 s→锁屏→停止→拉日志→判定）PASS，`--band-only --require GPS:1575.42` 在室内真实天空看到 1 颗 GPS、C/N0 26.8；`python -m pytest python/tests -q` 13 项通过。
- **2026-11-27 QZSS 手机验证突破**：修复 RINEX QZO 偏心率上限（0.05→0.10）、retime 保留全部 QZSS、AODO 改为 ICD 的 `11111`（31）、补 SV56/61 UTC/电离层页，并新增 `--qzss-ignore-health` 台架选项。B210 以东京 35.6762/139.6503、6 颗 QZSS、gain 85、C/N0 50 发射 150 s；Mi 10 看到 **5 颗 QZS、C/N0 最高 49.4、`eph=true`（2010 条、5 PRN）、`alm=true`**，`phone_validate --require-eph QZS` PASS；但 `used=0`、无 fix，手机 PVT 不单独使用 QZSS。
- **2026-11-27 GLONASS G1 手机端到端 PASS**：B210 10 Msps / 1602 MHz / gain 85 / C/N0 50，Nairobi；Mi 10 在 150 s 内 **GLO 7 used、3D Fix、C/N0 50.6**，位置 -1.2864/36.8172；USB3 下 10 Msps underflows=0。`phone_validate --band-only --require GLO:1602 --require-eph GLO` PASS。
- **2026-11-27 GPS L5 / GAL E5a / BDS B2a 单发手机负结果**：B210 20.46 Msps，USB3 underflows=0，但 Mi 10 均未出现 1176.45 MHz 对应信号，只见 L1/B1I 泄漏。判断手机副频搜索需要 L1/E1/B1I 辅助，或当前天线/滤波器不覆盖 L5；信号本身 GNSS-SDR PASS。
- **2026-11-27 QZSS `used>0` 达成**：新增 `--with-gps` 同频诊断组合（默认仍单系统），B210 同时发 12 GPS + 5 QZSS，Mi 10 **QZS 3 used、GPS 7 used、3D Fix @ 35.676205/139.650325**，QZS C/N0 47.4、`eph=351`。QZSS-only 仍不出 fix（手机 PVT 不单用 QZSS）。
- **2026-11-27 GLONASS G2 文件级 PASS**：1246 MHz / 10 Msps / 7 星；GNSS-SDR `2G` 链 7275 PVT，末次 2D 1.1 m / 3D 25.9 m。
- **2026-11-27 BeiDou B2I 基带等效 PASS**：1207.14 MHz / 4.092 Msps / 12 星；复用 B1I 2046 码 + D1/NH20，GNSS-SDR B1I 链 1929 PVT，2D 18.2 m / 3D 66.7 m；RF 载波待 UB482。
- **2026-11-27 SDR 抽象层**：新增 `gnss-tx --driver`（active: uhd；planned: hackrf/bladerf/pluto/limesdr/uhd_x310）、后端驱动注册表 `/devices`、TX 安全审计 `tx_audit.ndjson`、FPGA 预检、shutdown 清理；C++/后端/前端测试通过。

## 下一步

1. QZSS：手机已能解星历（`eph=true`，5 PRN），下一步做 `used>0`：恢复 UB482 QZSS signal group，或在允许时做 GPS+QZSS 组合场景。
2. 继续多星座：BeiDou D1 UTC/系统时差、子帧 5 第 7/8 页的 1–30 健康字、GEO D2；B1C/B2a/B2b 接收机验收（PocketSDR / 商用终端）；GPS L1C、Galileo E5a 已完成。
3. GPS L5 已通过 GNSS-SDR 静态 90 s（80.3 m 3D）；下一步做 150 s 运动轨迹、长时/多星和手机 L5 验收（需支持 L1+L5 的机型）。
4. BeiDou B1I 静态/动态已确认；下一步固化 89.75 dB / `bds_max_sat=10` 推荐参数，并做长时间稳定性。
5. 电离层/对流层、多径、动态选星、校准。
6. 任务台继续打磨：路线循环、发射历史回放、常用位置收藏。

## 需要确认

- 地图 provider：境内默认高德（GCJ-02）；境外默认 OSM（Esri 当前网络不可达，Carto 可切）；当前免 key，后续可加高德/百度/Google key。
- 路径规划：OSRM 公共已接入；后续可自托管 OSRM/Valhalla 或接高德 key。
- 下一步优先：多星座扩展（GPS L1C / Galileo E1 / BDS B1C）；GPS L5 已完成初版验证。
