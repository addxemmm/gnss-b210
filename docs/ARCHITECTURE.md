# 总体架构

## 1. 目标与边界

### 1.1 目标

一个**本地/局域网**使用的 GNSS 场景模拟平台：

```
地图选点/路径规划 → 运动剖面 → 场景编译 → 信号生成 → B210 发射 → 接收机验证
```

核心能力：

- 地图选点、路线规划、轨迹编辑；
- 步行/自行车/摩托车/汽车等预设 + 自定义分阶段速度（起步、加速、巡航、减速、刹车、停止、转弯）；
- 多星座/多频点 GNSS 配置；
- 星历下载/上传/校验/有效期管理；
- 任务生成、发射、停止、日志、进度、报告；
- 设备/校准/安全门禁；
- Linux 优先，Windows 后续。

### 1.2 非目标（v1）

- 多租户/公网 SaaS；
- 传统数据库（用文件系统 + JSON/NDJSON）；
- 多设备并行发射（B210 单台，任务串行；后续扩展）；
- 空口辐射（默认只允许传导/屏蔽）；
- 载波相位 RTK（后续，需要共本振/双设备校准）。

---

## 2. 技术栈

| 层 | 选型 | 理由 |
|---|---|---|
| 前端 | React 18 + TypeScript + Vite + Ant Design 5 | 生态成熟、表单/表格/地图组件齐全 |
| 地图 | Leaflet + 瓦片 provider 抽象 | 不绑定厂商；可换 OSM/Esri/Carto/高德/百度 |
| 图表 | ECharts | 速度曲线、卫星天空图、任务统计 |
| 状态 | Zustand + TanStack Query | 本地编辑状态 vs 服务端状态分离 |
| 控制面后端 | Python 3.12 + FastAPI + uvicorn + Pydantic | 快速迭代、异步子进程、WebSocket、文件操作方便 |
| 信号核心 | Rust（workspace） | 性能/安全/测试；与 C++/UHD 解耦 |
| SDR 发射 | C++17 + UHD | timed/PPS/多设备支持最好 |
| 验证 | Python + GNSS-SDR/RTKLIB/u-blox | 相关/PSD/PVT/时间 |
| 存储 | 文件系统（JSON/NDJSON/CSV/SigMF） | 无数据库；原子写 + 队列文件 |
| 部署 | systemd（默认）+ Docker（可选） | USB/实时性优先原生；Web/Worker 可容器化 |
| 同步 | Git bare repo + SSH key + post-receive | 单跳、可回滚、无需第三方 |

> 为什么控制面用 Python 而不是 Rust：Web 层是 I/O/表单/任务编排，不是性能瓶颈；FastAPI 的开发速度、Pydantic 校验、WebSocket、子进程管理更适合快速迭代。性能关键路径仍在 Rust/C++。

---

## 3. 分层架构

```
┌──────────────────────────────────────────────────────────────┐
│ L5 前端（React SPA）                                          │
│  地图选点 / 路径编辑 / 运动配置 / GNSS 配置 / 任务/日志/设置    │
└───────────────────────┬──────────────────────────────────────┘
                        │ REST + WebSocket
┌───────────────────────▼──────────────────────────────────────┐
│ L4 控制面（FastAPI）                                          │
│  场景/路线/剖面 CRUD、星历管理、任务队列、设备锁、进程管理      │
│  文件存储、事件流、健康检查、安全门禁                          │
└───────────────────────┬──────────────────────────────────────┘
                        │ 子进程 / 文件
┌───────────────────────▼──────────────────────────────────────┐
│ L3 场景编译器（Rust gnss-sim）                                │
│  轨迹 → 卫星参数 → 电文 → SignalPlan → IQ16 + truth.csv       │
└───────────────────────┬──────────────────────────────────────┘
                        │ IQ16 / SigMF
┌───────────────────────▼──────────────────────────────────────┐
│ L2 发射器（C++ gnss-tx + UHD）                                │
│  定时起流、PPS、underrun 监控、功率/校准、watchdog             │
└───────────────────────┬──────────────────────────────────────┘
                        │ RF（传导/屏蔽）
┌───────────────────────▼──────────────────────────────────────┐
│ L1 验证（Python + GNSS-SDR/RTKLIB/手机）                      │
│  相关峰/PSD/CN0/PVT/时间/轨迹误差                             │
└──────────────────────────────────────────────────────────────┘
```

---

## 4. 模块划分

### 4.1 控制面（backend/app）

| 模块 | 职责 |
|---|---|
| `main.py` | FastAPI 应用、静态文件、生命周期 |
| `config.py` | 路径/端口/token/设备白名单 |
| `models/` | Pydantic：Scene/Route/MotionProfile/Job/Device/Ephemeris/Settings |
| `api/` | REST 路由：scenes/routes/motion/ephemeris/jobs/devices/health/settings |
| `services/scene.py` | 场景校验、编译调用 |
| `services/route.py` | 路径 provider 调用、坐标转换 |
| `services/motion.py` | 运动剖面生成/校验 |
| `services/ephemeris.py` | 下载/上传/校验/有效期 |
| `services/jobs.py` | 任务状态机、队列、子进程、日志、事件 |
| `services/device.py` | 设备探测、锁、FPGA 校验、校准 |
| `services/safety.py` | 发射门禁、watchdog、审计 |
| `storage.py` | 原子写、JSON/NDJSON、目录布局 |
| `ws.py` | WebSocket 广播/断线续传 |

### 4.2 前端（web/src）

| 模块 | 职责 |
|---|---|
| `pages/Dashboard` | 设备/任务/磁盘/快速启动 |
| `pages/Scene` | 地图选点、路线、坐标面板 |
| `pages/Motion` | 预设/自定义阶段、速度曲线、校验 |
| `pages/Gnss` | 星座/频点/功率/采样率/时长 |
| `pages/Ephemeris` | 星历列表/上传/下载/有效期 |
| `pages/Jobs` | 队列/进度/日志/产物 |
| `pages/Launch` | 发射/停止/安全确认 |
| `pages/Settings` | 地图 key、设备、token、校准 |
| `pages/Scene` | Leaflet 地图、路线/轨迹图层、航点 |
| `components/PhaseEditor` | 阶段表/曲线 |
| `lib/api.ts` | REST/WS 客户端 |
| `lib/coords.ts` | WGS84/GCJ-02/BD-09 转换 |

### 4.3 信号核心（crates）

| crate | 职责 |
|---|---|
| `gnss-core` | 时间、坐标、轨道、Sagnac、电离层/对流层 |
| `gnss-nav` | LNAV/CNAV/CNAV2/INAV/FNAV/BCNAV/GNAV + FEC |
| `gnss-synth` | per-ms 插值、NCO、BOC、噪声、AGC、量化 |
| `gnss-truth` | truth.csv / obs.rnx |
| `gnss-cli` | `gnss-sim` 入口 |

### 4.4 发射器（cpp/gnss-tx）

- 读取 IQ16 + SigMF；
- UHD `MultiUSRP`，`type=b200` / `serial=2548123`；
- 设置 MCR/采样率/频点/增益/带宽；
- `tx_metadata_t.time_spec` 定时起流；
- 可选外部 10 MHz/PPS；
- underrun/overflow 统计；
- `--dry-run`、`--duration`、`--gain`、`--watchdog`；
- 退出时 `tx->send` 空包 + `end_of_burst`。

---

## 5. 数据流与任务状态机

### 5.1 数据流

```
Scene (route + motion + gnss + time)
  │ 校验
  ▼
scene.json ──► gnss-sim ──► rf.iq (IQ16)
                    │        rf.sigmf-meta
                    │        truth.csv
                    │        manifest.json
                    ▼
               gnss-tx ──► B210 ──► 接收机
                    │
                    ▼
               events.ndjson / run.log
```

### 5.2 任务状态机

```
queued ──► starting ──► generating ──► ready ──► transmitting ──► finished
   │           │            │            │            │
   └───────────┴────────────┴────────────┴────────────┴──► failed / cancelled / stopped
```

- 单设备互斥：`devices/{id}.lock`；
- 任务串行：`jobs/_queue.json` FIFO；
- `stop`：SIGINT → 5 s → SIGTERM → 5 s → SIGKILL；
- 事件：`events.ndjson` + WebSocket；支持 `since=seq` 回放；
- 后端心跳丢失 15 s → `gnss-tx` watchdog 自动停止。

---

## 6. 文件存储布局

```
data/
  scenes/{sceneId}/scene.json
  routes/{routeId}.json
  motion/{profileId}.json
  ephemeris/{ephId}/{meta.json,*.rnx}
  devices/{deviceId}.json
  calibration/{deviceId}.json
  jobs/{jobId}/
    job.json
    events.ndjson
    run.log
    artifacts/
      rf.iq
      rf.sigmf-meta
      truth.csv
      manifest.json
  jobs/_queue.json
  tmp/{uuid}
```

- 原子写：`tmp/{uuid}` → `fsync` → `rename`；
- 任务日志按 8 MB 轮转，保留 5 份；
- 大文件不進 Git（`.gitignore`）。

---

## 7. 地图与坐标

- **内部/存储永远 WGS84**；只在显示/输入边界转换 GCJ-02/BD-09；
- `MapProvider` 声明 `crs`、`styleSpec`/`tileUrl`、`attribution`、`supportsOffline`；
- 默认：Leaflet + OSM/Esri/Carto；中国境内可选高德栅格（GCJ-02）；Google 官方需要 key，v1 不启用；
- 逆变换迭代 3 次，误差 <1 m；
- 生成器/UHD 只接受 WGS84/ECEF，禁止偏移坐标外流。

### 7.1 路径 provider

| provider | 模式 | 说明 |
|---|---|---|
| OSRM | driving/walking/cycling | 可自托管，默认 |
| Valhalla | 多模式 + 中文指令 | 可自托管 |
| 高德 | driving/walking/cycling | 需要 key，境内好用 |
| 手动折线 | — | 地图点选/GPX 导入 |

### 7.2 运动剖面

- 阶段：`IDLE/STOP`、`LAUNCH`、`ACCEL`、`CRUISE`、`DECEL`、`BRAKE`、`TURN`、`UTURN`、`SLOPE`；
- 预设：步行/自行车/电动自行车/摩托车/城市汽车/高速汽车/卡车/公交/火车/船/无人机；
- 速度规划：梯形/三角形 + 双扫描限速 + 路口停车；
- 输出：10 Hz（可配）轨迹，下游 1 ms 插值；
- 校验：加速度/减速度/jerk/横向加速度/航向角速度/位置连续性。

---

## 8. 设备与安全

### 8.1 设备事实（当前）

- B210 mini 克隆，序列号 `2548123`，UHD `type=b200`；
- FW 8.0，FPGA 16.0；
- 无 GPSDO，内部时钟，`ref_locked=false`；
- TX 0–89.75 dB，RX 0–76 dB；50 MHz–6 GHz；带宽 200 kHz–56 MHz；
- 自定义 FPGA：`/usr/share/uhd/images/usrp_b210_fpga.bin`，MD5 `f8a3511c7a2a5d13ed07a494b49c874e`。

### 8.2 门禁

- 启动前校验 FPGA MD5；不匹配拒绝发射；
- 设备序列号白名单；
- `tx_mode=conducted` 默认；必须确认衰减器/屏蔽箱；
- 禁止页面一键切换 `antenna`；
- `--dry-run` 默认；真发需 `GNSS_ALLOW_TX=1` + 确认；
- 发射进程 watchdog；后端心跳丢失自动停；
- 审计日志：谁、何时、什么场景、功率/衰减、设备序列号。

---

## 9. 部署拓扑

```
Windows 开发机（OneDrive 工作区）
   │ git push deploy main
   ▼
Linux 服务器 192.168.100.247
   ├─ bare repo: ~/workspace/gnss/repo/app.git
   ├─ release:   ~/workspace/gnss/app（post-receive checkout）
   ├─ data/jobs/logs/cal/fpga
   ├─ systemd: gnss-web.service（uvicorn 127.0.0.1:8080）
   ├─ Caddy/Nginx: 80/443 → 8080（可选）
   └─ B210 USB3
```

- 默认原生 systemd；Docker 仅用于 Web/Worker 或无硬件 CI；
- 反向代理可选；本地/局域网直接访问 8080 也可以，但需 token/防火墙；
- 快速启停：`gnssctl start|stop|restart|status|logs|doctor`。

---

## 10. 关键设计决策（ADR）

| 编号 | 决策 | 理由 |
|---|---|---|
| ADR-01 | 控制面 Python/FastAPI | 快速迭代；性能关键在 Rust/C++ |
| ADR-02 | 信号核心 Rust | 安全/测试/性能；与 UHD 解耦 |
| ADR-03 | 发射 C++/UHD 独立进程 | 避开 FFI/ABI；UHD 原生 timed/PPS |
| ADR-04 | 文件存储，无数据库 | 单用户、可读、易备份 |
| ADR-05 | 单设备串行任务 | B210 单台；避免并发争用 |
| ADR-06 | 内部 WGS84，显示转换 | 避免坐标污染 |
| ADR-07 | 默认传导/屏蔽 | 合规与安全 |
| ADR-08 | 原生 systemd 优先 | USB/实时性；容器只做 Web/Worker |
| ADR-09 | Git bare + hook 部署 | 单跳、可回滚 |
| ADR-10 | FPGA MD5 门禁 | 防止克隆设备被官方镜像损坏 |
