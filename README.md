# GNSS-B210 Simulator

本地/局域网使用的 GNSS 场景模拟平台：地图选点与路径规划 → 运动剖面 → 场景编译 → GNSS 信号生成 → USRP B210 发射 → 接收机验证。

> 安全第一：本项目默认只允许**传导/屏蔽**发射。发射前必须确认已连接衰减器/屏蔽箱，禁止直接接天线空口辐射。

## 技术栈（v1）

| 层 | 选型 | 说明 |
|---|---|---|
| Web 控制台 | React 18 + TypeScript + Vite + Ant Design 5 | 地图/表单/任务/日志 |
| 地图 | Leaflet + OSM/Esri/Carto + 高德栅格，预留百度/Google key | 内部统一 WGS84，显示层转换 GCJ-02/BD-09 |
| 路径规划 | OSRM / Valhalla，预留高德 | provider 抽象 |
| 控制面后端 | Python 3.12 + FastAPI + uvicorn + Pydantic | 任务/进程/文件/WebSocket |
| 信号核心 | Rust（workspace） | 场景编译、轨道、电文、合成 |
| SDR 发射 | C++17 + UHD | B210，定时/PPS，独立进程 |
| 验证 | Python + GNSS-SDR/RTKLIB/u-blox | 相关/PSD/PVT/时间 |
| 存储 | 文件系统（JSON/NDJSON/CSV/SigMF） | 不使用重型数据库 |
| 部署 | 原生 systemd（默认）+ Docker（可选） | Linux 优先，Windows 后续 |
| 同步 | GitHub 私有库（`origin`）+ 服务器 bare repo（`deploy`） | Windows ↔ Linux |

## 目录

```
gnss-b210/
├── backend/          FastAPI 控制面
├── web/              React 前端
├── crates/           Rust 信号核心（workspace）
├── cpp/gnss-tx/      C++/UHD 发射器
├── python/           验证/校准/工具
├── presets/          场景模板
├── cal/              校准结果
├── deploy/           systemd/docker/脚本
├── scripts/          开发/运维脚本
├── tests/            集成/黄金向量
├── data/             运行数据（gitignore）
└── docs/             架构/API/部署/安全/路线
```

## 快速开始（服务器已部署）

```powershell
# Windows：直接打开局域网 Web 控制台
.\scripts\connect.ps1

# 远程启动/停止 Web 服务
.\scripts\remote-start.ps1
.\scripts\remote-stop.ps1
```

局域网地址：`http://192.168.100.247:8080`（服务器监听 `0.0.0.0:8080`，无反向代理）。

> Web 控制台当前无登录认证，仅用于可信局域网；不要暴露到公网。能访问 8080 的人等同能操作发射。

服务器上：

```bash
cd ~/workspace/gnss/app
./scripts/doctor.sh          # FPGA/设备/磁盘/端口
./scripts/gnssctl.sh status
./scripts/gnssctl.sh logs
```

## 快速开始（本地开发）

```bash
# 后端
cd backend
python3 -m venv .venv && . .venv/bin/activate
pip install -e .[dev]
uvicorn app.main:app --host 0.0.0.0 --port 8080

# 前端
cd web
npm install
npm run dev

# 生产：前端 build 后由后端静态托管
```

## 安全门禁

- 启动发射前检查 `/usr/share/uhd/images/usrp_b210_fpga.bin` 的 MD5 必须等于 `f8a3511c7a2a5d13ed07a494b49c874e`；
- 设备序列号必须匹配允许列表（当前 `2548123`）；
- 默认 `tx_mode=conducted`，必须显式确认衰减器/屏蔽箱；
- 禁止在页面上一键切到 `antenna` 模式；
- 后端心跳丢失时，发射进程自动停止。

## 文档

- `docs/ARCHITECTURE.md`：总体架构、模块、数据流、状态机
- `docs/API.md`：REST/WebSocket 契约
- `docs/DEPLOY.md`：服务器、systemd/Docker、Git 同步
- `docs/SAFETY.md`：FPGA/设备/发射安全
- `docs/ROADMAP.md`：能力阶段（不排工期）
- `docs/DEVICE_B210.md`：本机设备事实与 UHD 注意事项
- `docs/STATUS.md`：实现细节与历史状态
- `docs/VALIDATION.md`：**信号验证矩阵、接收机结果、下一步计划表（先看这个）**
- `docs/TESTING.md`：GNSS-SDR 文件验证流程
- `docs/STORAGE.md`：存储 v2 布局与清理策略
- `AGENTS.md`：交接摘要、阻塞项、下一会话执行顺序
