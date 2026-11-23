# 项目状态（2026-11-23）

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
- GNSS 配置：支持矩阵（GPS/Galileo/BeiDou/GLONASS/SBAS/QZSS/NavIC，已实现 GPS L1 C/A、Galileo E1、GPS+Galileo 同频叠加）、星历/时间/采样率/频点/CN0/仰角/静态点/轨迹选择，创建任务。
- 地图：默认高德（GCJ-02），国外可切 OSM/Esri/Carto；Leaflet subdomains 白屏已修复。
- 星历：上传/列表/删除 RINEX。
- 任务/发射：生成任务列表、启动/停止、日志、产物下载。
- 设置：运行配置/设备/安全状态。

## 已完成的模块

- 自研 Rust GPS L1 C/A 核心：RINEX 2、广播星历、Sagnac、C/A、LNAV 子帧 1/2/3/4-18、每毫秒相位插值、IQ16、truth、SigMF、manifest；GPS 42 项测试 + Galileo 新增测试通过。
- 自研 Galileo E1 核心：RINEX 3 Galileo 解析、Kepler 广播轨道/钟差、E1-B/E1-C 主码、CS251 二级码、BOC(1,1)/CBOC、I/NAV 字 1-6、CRC-24Q、卷积编码与 30×8 交织。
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
- **2026-11-23 手机双系统实测**：可见 12 颗 GPS + 4 颗 Galileo，**In Use = 12**（GPS 与 Galileo 同时参与），3D Fix 保持；当前发射 2.5 Msps / gain 20 / 衰减 0 / CN0 45。
- **2026-11-23 Galileo E1 自研链路打通**：E1-B/E1-C 4092 碼、CBOC(6,1,1/11)（窄带退化为 BOC(1,1)）、I/NAV 字 1-6、CRC-24Q、卷积码/交织均按 OS SIS ICD 实现并通过 ICD FEC 向量测试。GNSS-SDR 解码出 Galileo E1 星历、IONO/UTC，CRC 正确；GPS+Galileo 双系统在 2.5/5 Msps 均定位成功（Lat -1.2864, Lon 36.8172，高度约 1805 m）。
- **关键修复**：BOC/CBOC 子载波必须锁定到码片网格（用连续码相位计算），不能按 ms 边界重置，否则跟踪立即失锁。
- 一键任务台实测：静态 10 s、路径 20 s（0.95 km，car_city）均生成成功；30 s 静态任务经任务台完成生成 + 真实发射，退出码 0。
- 生成性能：30 s/5 Msps 4.48 s（543% CPU）；180 s 29.0 s（500% CPU），输出 3.6 GB，clipping 0。
- 持续模式：Nairobi 静态 80 s 实测，60 s 分块，underflows=1（分块边界），tmpfs 占用 ≤3.6 GB，停止后无残留进程、/dev/shm 清空。
- 路径持续：Nairobi 两点路线 7.77 km，预计运动 656 s；分块轨迹切片正确（第 2 段起点纬度已插值到 36.8231）。
- 默认参数：自动使用最新星历（当前 `BRDC00WRD_S_20263270000`），起始时间选“当前时间”；2.5 Msps、gain 20、数字衰减 0、MCR 40；右键菜单可一键启动静态持续模拟。

## 下一步

1. 手机侧验证 GPS+Galileo 双系统：观察 In Use 是否增多、是否保持 3D Fix；记录持续模式 TTFF/CN0/位置漂移。
2. 继续多星座：BeiDou B1I/B1C、GPS L1C/L5、Galileo E5a/E5b；先做 RINEX 解析/轨道/导航电文，再接调制。
3. 电离层/对流层、多径、动态选星、校准。
4. 任务台继续打磨：路线循环、发射历史回放、常用位置收藏。

## 需要确认

- 地图 provider：境内默认高德（GCJ-02）；境外默认 OSM（Esri 当前网络不可达，Carto 可切）；当前免 key，后续可加高德/百度/Google key。
- 路径规划：OSRM 公共已接入；后续可自托管 OSRM/Valhalla 或接高德 key。
- 下一步优先：多星座扩展（GPS L1C / Galileo E1 / BDS B1C / L5）。
