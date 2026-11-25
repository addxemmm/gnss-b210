# 技术路线（按能力阶段，不排工期）

## Stage A：骨架与设备可见

**目标**：Web 能打开，能看到设备/FPGA/UHD/磁盘状态。

- FastAPI + React 骨架；
- `/health`、`/devices`；
- `doctor` 脚本（FPGA MD5、serial、USB、UHD、磁盘、端口）；
- systemd/uvicorn 启动；
- 前端 Dashboard。

**退出条件**：浏览器打开 `http://<host>:8080`，健康页显示 FPGA OK、设备 `2548123`、无 GPSDO 警告。

## Stage B：场景/路线/运动

**目标**：地图选点、路径规划、运动剖面可编辑、可预览。

- Leaflet + OSM/Esri/Carto + 高德栅格；provider 抽象；
- OSRM/Valhalla 路径规划；
- 运动预设 + 自定义阶段；
- 速度曲线/轨迹预览；
- 场景 JSON 保存/加载。

**退出条件**：选两点 → 规划路线 → 选“汽车城市” → 看到速度曲线和 10 Hz 轨迹；校验通过。

## Stage C：任务流水线（先用 gps-sdr-sim 后端）

**目标**：场景 → 生成 IQ + truth → 任务进度/日志/产物。

- 任务状态机、队列、文件存储；
- 调用 `gps-sdr-sim`（L1 C/A）生成 IQ；
- truth 生成（Python 独立计算）；
- SigMF/manifest；
- WebSocket 进度/日志；
- `--dry-run` 发射（不接硬件）。

**退出条件**：一键生成 10 s L1 C/A，下载 IQ/truth；日志/进度正常；重复生成哈希一致。

## Stage D：Rust L1 C/A 核心

**目标**：替换 gps-sdr-sim，自研 L1 C/A。

- `gnss-core`（时间/轨道/Sagnac）；
- `gnss-nav`（LNAV + 奇偶）；
- `gnss-synth`（per-ms 插值/NCO/量化）；
- `gnss-truth`；
- 与 gps-sdr-sim 交叉验证（伪距/多普勒/码相位）。

**退出条件**：自研 IQ 被 GNSS-SDR 捕获；truth 与 gps-sdr-sim 差异可解释。

## Stage E：L1 多星座

**目标**：GPS L1CA/L1C + Galileo E1 + BDS B1C，20.48 Msps。

- 真 CBOC/TMBOC/QMBOC（或按 Fs 退化并标注）；L1C TMBOC(6,1,4/33) ✅（2026-11-25，≥12.3 Msps；仅自检）
- I/NAV、CNAV-2、B-CNAV1；CNAV-2 ✅（仅自检），B-CNAV1 待做
- 多系统功率/AGC；
- B210 20.48 Msps 发射。

**退出条件**：接收机同时锁 ≥3 系统；手机 GPS Test Plus 可见多系统。

## Stage F：L5/E5a/B2a

**目标**：25 Msps 单频 L5。

- I5/Q5 码、NH10/NH20；✅ 2026-11-25
- CNAV/F/NAV/B-CNAV2；CNAV MT10/11/30/33 ✅，F/NAV/B-CNAV2 待做
- 25 Msps 发射；当前验证用 20.46 Msps
- 手机/软件接收机验证；GNSS-SDR 90 s 静态 PASS（80.3 m 3D）

**退出条件**：L5 捕获/跟踪；如手机支持则看到 L5。软件接收机已满足；手机待测。

## Stage G：校准与真实发射

**目标**：功率/群时延/频偏/相位可追溯。

- 功率表、回环时延、IQ 不平衡；
- GPSDO/外部 10 MHz（可选）；
- 发射 watchdog/审计；
- 真实接收机 PVT 报告。

**退出条件**：`doctor` 全绿；30 min 无 underflow；静态 PVT 误差可量化。

## Stage H：L1 全带/双频/实时（后续）

- L1 全带 61.44 Msps（B1I/G1）；
- 第二台 B210 做 L5；
- 双设备 10 MHz/PPS/时延校准；
- GPU 实时合成；
- 多径/干扰/欺骗。

**退出条件**：按场景验收。
