# 安装、命令行与控制台使用指南

**简体中文** · [English](USAGE.en.md)

本指南覆盖 **GNSS-B210** 的完整安装构建、离线 IQ 合成、轨迹与剧本编写、物理损伤注入、安全 SDR 发射、Web 控制台操作及接收机验证流程。

> [!WARNING]
> 若要连接真实 SDR 发射射频，请先阅读 [`../SECURITY.md`](../SECURITY.md) 与 [`handbook/HARDWARE_AND_SAFETY.md`](handbook/HARDWARE_AND_SAFETY.md)。所有发射工具默认 `--dry-run`，仅允许屏蔽箱或 ≥40 dB 传导衰减 + DC Block 环境。

---

## 1. 环境要求与构建

### 1.1 系统依赖

- **Rust**：stable toolchain（2021 edition），包含 `rustfmt` / `clippy`
- **C++17 & SDR**：`g++` / `clang++`、`cmake >= 3.20`、`libuhd-dev`（可选 `libhackrf-dev`）
- **Python**：`>= 3.12`（控制面使用 `backend/.venv`）
- **Node.js**：`>= 20` 与 `npm`
- **可选验证工具**：`gnss-sdr`（Linux 文件级验证）、`adb`（Android GNSScope 探针）、`pyserial`（UB482 串口）

### 1.2 分模块构建

```bash
# 1. Rust 信号合成引擎
cargo build --release

# 2. C++17 SDR 发射器（仅 UHD；如需可选 HackRF 驱动加 -DGNSS_TX_ENABLE_HACKRF=ON）
cmake -S cpp/gnss-tx -B cpp/build
cmake --build cpp/build -j$(nproc)
ctest --test-dir cpp/build --output-on-failure

# 3. Python 后端控制面
python3 -m venv backend/.venv
backend/.venv/bin/pip install -e "backend[dev]"

# 4. React 前端控制台
npm --prefix web ci
npm --prefix web run build
```

---

## 2. 使用 `gnss-sim` 离线合成 IQ（零射频）

`gnss-sim` 读取标准 RINEX 2/3 广播星历，生成小端交织 `sc16` IQ 文件（`rf.iq`）、真值轨迹（`truth.csv`）、SigMF 元数据（`rf.sigmf-meta`）和仿真摘要（`manifest.json`）。

### 2.1 常用单星座与多星座合播

```bash
# GPS L1 C/A 静态（1575.42 MHz, 2.5 Msps）
./target/release/gnss-sim \
  --rinex /path/to/brdc.rnx \
  --start 2026-12-01T09:00:00Z --duration 120 \
  --fs 2500000 --freq 1575420000 \
  --lat 39.9042 --lon 116.4074 --alt 50 \
  --retime --out /tmp/out_gps

# Galileo E1（推荐 5.0 Msps 完整保留 BOC(1,1) ±2.046 MHz 主瓣）
./target/release/gnss-sim \
  --rinex /path/to/brdc.rnx \
  --start 2026-12-01T09:00:00Z --duration 120 \
  --fs 5000000 --freq 1575420000 \
  --galileo --gal-max-sat 12 \
  --lat 39.9042 --lon 116.4074 --alt 50 \
  --retime --out /tmp/out_gal

# 同频合路 Multi L1（GPS L1 + Galileo E1 + QZSS L1，东京亚太场景）
./target/release/gnss-sim \
  --rinex /path/to/brdc.rnx \
  --start 2026-12-01T09:00:00Z --duration 120 \
  --fs 5000000 --freq 1575420000 \
  --galileo --qzss --with-gps \
  --lat 35.6762 --lon 139.6503 --alt 40 \
  --retime --out /tmp/out_multi_l1

# 单台 B210 宽带三星座（BeiDou B1I + GPS L1 + Galileo E1 @ 1568.259 MHz）
./target/release/gnss-sim \
  --rinex /path/to/brdc.rnx \
  --start 2026-12-01T09:00:00Z --duration 60 \
  --fs 20460000 --freq 1568259000 \
  --beidou --galileo --with-gps --wideband-b1i-l1 \
  --bds-max-sat 8 --gal-max-sat 6 --max-sat 8 \
  --retime --out /tmp/out_wb
```

> 关键说明：`--retime` 会按各星座广播 LSB 独立重对齐（GPS/QZSS 16 s、Galileo 60 s、BeiDou D1 8 s @ BDT、GLONASS 900 s）。

### 2.2 大气传播、物理损伤与 C² 平滑牵引

所有大气与损伤开关默认全关（`off`），保持与基线 `rf.iq` SHA-256 逐位一致：

```bash
./target/release/gnss-sim \
  --rinex /path/to/brdc.rnx \
  --start 2026-12-01T09:00:00Z --duration 180 \
  --fs 5000000 --freq 1575420000 \
  --galileo --with-gps \
  --lat 39.9042 --lon 116.4074 --alt 50 \
  --iono klobuchar --tropo saastamoinen \
  --elev-cn0-model hemisphere \
  --mask-sector 330:30:40 \
  --horizon-profile 0:30,90:15,180:40,270:20 \
  --multipath 0.35:6:0.2 --multipath-sv elev<35 \
  --jammer band:0:18:60:85 \
  --outage 110:125 \
  --spoof-ramp 130:30:100:0:0 \
  --retime --out /tmp/out_impair
```

常用参数一览：

| 参数 | 格式 / 示例 | 作用 |
|---|---|---|
| `--iono` / `--tropo` | `off\|klobuchar` / `off\|saastamoinen` | 启用电离层码延/载波超前与对流层折射延迟 |
| `--elev-cn0-model` | `off\|hemisphere` | 随仰角平滑衰减（天顶 0 dB，5° 约 -8 dB） |
| `--mask-sector` | `AZ1:AZ2:MIN_ELEV`（可重复） | 方位扇区遮蔽（支持 `330:30:40` 跨北回绕） |
| `--horizon-profile` | `AZ:EL,...` 或 `@file` | 360° 分段线性天际线仰角遮蔽 |
| `--multipath` | `DELAY_CHIPS:ATTEN_DB:DOPP_HZ` | 2-Ray 镜面多径回波 |
| `--multipath-sv` | `G02,G07` 或 `elev<35` | 仅对指定卫星或低仰角星启用多径 |
| `--jammer` | `cw\|band:OFFSET_HZ:JSR_DB:START_S:END_S` | 定时单音 CW 或带限高斯干扰（可重复） |
| `--outage` | `START_S:END_S`（可重复） | 隧道/遮挡静默窗（保持噪声底连续以测热重捕） |
| `--spoof-ramp` | `HOLD_S:RAMP_S:DE_M:DN_M:DU_M` | 五次多项式 `C²` 平滑 ENU 位置牵引 |

---

## 3. 动态轨迹与剧本 DSL

### 3.1 生成内置平滑动态轨迹

```bash
python3 python/dynamic_trajectory.py \
  --lat 39.9042 --lon 116.4074 --alt 50 \
  --duration 420 --static-s 60 --speed 25 --climb-m 200 \
  --out /tmp/climb.csv
```

将其通过 `--traj /tmp/climb.csv` 传给 `gnss-sim` 即可合成 10 Hz 三维动态场景。

### 3.2 导入外部 GPX / KML / NMEA 轨迹与 Dual-RX KML 导出

`python/track_io.py` 无第三方依赖，支持自动识别 GPX 1.1、KML 2.2 与 NMEA（`$G*GGA`/`$G*RMC`）：

- 也可直接在 Web 控制台或调用 `POST /api/v1/tracks/import`（≤2 MB）上传轨迹并在地图预览；
- 调用 `GET /api/v1/tracks/dual-rx.kml` 可导出包含 Truth（绿）、UB482（蓝）、Mi 10（琥珀）三轨对比样式的 Google Earth `.kml` 文件。

### 3.3 剧本 DSL (`python/scenario_dsl.py`)

`scenario_dsl.py` 支持使用结构化 JSON/YAML 时间线验证并编译多阶段复合场景，避免手工拼接长串 CLI 参数。

---

## 4. 使用 `gnss-tx` 安全发射（仅限授权屏蔽环境）

### 4.1 默认 `--dry-run` 预演

```bash
./cpp/build/gnss-tx \
  --file /tmp/out_gps/rf.iq \
  --driver uhd \
  --args "type=b200,serial=<your-serial>" \
  --rate 2500000 --freq 1575420000 --gain 45 --mcr 40000000
```

### 4.2 授权屏蔽箱真发与持续流

> 确保：**B210 FPGA 校验通过** + **屏蔽箱或 ≥40 dB 衰减器 + DC Block** + **`GNSS_ALLOW_TX=1`**。

```bash
# 单文件定时发射（带在线控制文件）
GNSS_ALLOW_TX=1 ./cpp/build/gnss-tx \
  --file /tmp/out_gal/rf.iq \
  --driver uhd \
  --args "type=b200,serial=<your-serial>" \
  --rate 5000000 --freq 1575420000 --gain 85 \
  --bandwidth 5000000 --mcr 40000000 \
  --start-delay 2 --control-file /tmp/control.txt --tx

# 目录持续流（配合 backend 预分配 /dev/shm 分块与 CPU 核隔离）
GNSS_ALLOW_TX=1 taskset -c 0-3 ./cpp/build/gnss-tx \
  --follow-dir /dev/shm/gnss_live_demo \
  --send-frame-size 8192 --num-send-frames 4096 \
  --rate 20460000 --freq 1568259000 --gain 89.75 --mcr 40920000 --tx
```

- 在线调增益：向 `--control-file` 原子写入 `gain=70.0`（或调用 `POST /api/v1/quick/gain`），`GainControl` 线程会每 100 ms 读取并在发送批次间无缝应用。
- 实时线程优先级：`gnss-tx` 默认普通优先级（避免单线程 `SCHED_FIFO(99)` 抢占 USB 异步线程）；仅在完成内核 `isolcpus` 隔离后按需传 `--realtime`。

---

## 5. Web 控制台使用说明

启动控制面：

```bash
cd backend
GNSS_ROOT=/path/to/gnss_storage .venv/bin/uvicorn app.main:app --host 0.0.0.0 --port 8080
```

打开 `http://<host>:8080` 后可直接使用：

1. **顶部硬件安全光带**：实时展示 FPGA 状态、USB 3.0 `5000M`、`/dev/shm` 余量、**「台架体检」弹窗**与急停快捷键 **`Ctrl+Shift+X`**。
2. **一键任务台（Console）**：
   - 10 个内置实验场景模板（内罗毕/北京/东京/莫斯科、900 s 高速、隧道遮挡、200 m 爬坡、宽带三星座等）；
   - 星座瓦片与严格联动的信号下拉、链路模式持久化（近场 `45 dB` ↔ 屏蔽箱 `85 / 89.75 dB`）；
   - **Skyplot 星空图与 RF 频段条**、折叠式物理损伤面板（含城市峡谷/双阶干扰/2-Ray 多径一键预设）；
   - GPX/KML/NMEA 轨迹导入按钮；
   - 发射中实时在线调增益滑条、1.5 s 轮询日志抽屉与地图运动光标。
3. **运行与复盘（Jobs / Storage）**：查看普通任务与 `runs/live_*` 持续流真值曲线，使用 **Dual-RX 对比卡片**叠绘 Truth / UB482 / Mi 10 三曲线并一键导出 KML。

---

## 6. 接收机验证、残差评定与自动回归

```bash
# 1. 台架开播前一键体检（零射频）
python3 python/bench_preflight.py

# 2. GNSS-SDR 离线文件验证与动态批跑
./scripts/validate_iq.sh /tmp/out_gps/rf.iq GPS_L1CA 2500000 --lat 39.9042 --lon 116.4074 --alt 50
./scripts/validate_dynamic_batch.sh --signals BDS_B1I,GPS_L5,GAL_E5A,BDS_B3I,GPS_L2C

# 3. UB482 串口/TCP 静态与动态真值评分（含 #BESTVELA）
python3 python/receiver_probe.py ub482 --serial COM5 --baud 115200 --seconds 120 \
  --bestvel --truth /path/to/truth.csv --json-out out/ub482.json

# 4. UB482 #OBSVMA / #BESTVELA 残差分析
python3 python/obs_quality.py --replay out/ub482.nmea --truth /path/to/truth.csv --json-out out/obs.json

# 5. 小米 Mi 10 轻量旁路 RF 探针（GNSScope 1.3.x 单文件 <1 s 拉取）
python3 python/phone_sidecar.py --tag demo_run --clear-aiding --raw-meas --seconds 180

# 6. 单会话在线增益线性标定（默认 dry-run）
python3 python/box_link_cal.py --bands gps_l1,bds_b1i,gal_e1,glo_g1

# 7. 无人值守屏蔽箱回归套件（默认 dry-run）
python3 python/bench_suite.py --dry-run --profile full --out-dir out/bench_suite_dry
```

更多细节、门禁阈值与排障流程见 [`testing/VALIDATION_SOP.md`](testing/VALIDATION_SOP.md)。

---

## 7. 常见问题排查

- **B210 报 `LookupError: No devices found`**：请使用 `type=b200,serial=<your-serial>`（不要写 `type=b210`），并确认 USB 3.0 直连主板 xHCI 枚举为 `5000M`。
- **高采样率持续流出现 `underflows`**：检查 `/dev/shm` 空闲空间是否 `≥13 GB`（否则会回落磁盘 `tmp/`），并确保 `send_frame_size=8192` 字节、CPU 核隔离（`taskset`）与默认普通优先级（未误开单核 `RTPRIO=99`）。
- **换星座后 UB482 整轮 0 观测**：先发送非破坏性 `reset` 并预热 `55–70 s`；若 `COM5` 完全静默则需物理断电重插（并排查是否被残留客户端占用 TCP `5001`）。
- **跨地域 3D 误差虚增几十米**：UB482 `$G*GGA` 报的是 MSL 正高，而 `truth.csv` 使用 WGS84 椭球高；请使用最新版 `receiver_probe.py`（自动按 `h = H + N` 读取 `geoid_sep` 换算）。
