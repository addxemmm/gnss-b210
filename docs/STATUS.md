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
- systemd：`gnss-web.service`（enabled + active，127.0.0.1:8080）
- sudoers：`/etc/sudoers.d/gnssctl`，允许 `emba` 免密 `systemctl`/`journalctl gnss-web`
- 前端：React + Vite + Ant Design，已构建并由后端托管
- 后端：FastAPI `/api/v1/version`、`/api/v1/health`、`/api/v1/devices`、`/api/v1/settings`
- 脚本：`doctor.sh`、`build.sh`、`gnssctl.sh`、`start.sh`、`stop.sh`、`connect.ps1`、`disconnect.ps1`
- 文档：ARCHITECTURE / API / DEPLOY / SAFETY / DEVICE_B210 / ROADMAP / BUILD

### 已实测

- `doctor.sh` 全绿（FPGA/device/UHD/USB/disk/port/toolchain）。
- `/api/v1/health` 返回 `ok=true`，FPGA/设备/USB/磁盘全通过。
- 页面 `http://127.0.0.1:8080`（SSH 隧道）可打开 Dashboard。
- `gnssctl status/restart` 免密可用。
- **未发射任何 RF**；`uhd_usrp_probe` 只加载 FPGA 并读取传感器。

## 当前界面

- Dashboard：设备/FPGA/UHD/USB/磁盘/GPSDO/安全状态。
- 其他菜单（场景、运动、GNSS、星历、任务、设置）为占位，Stage B/C 实现。

## 下一步

1. Stage B：地图选点 + 路径规划 + 运动剖面 + 轨迹预览。
2. Stage C：任务流水线（scene → IQ + truth → 日志/进度），先用 gps-sdr-sim 后端。
3. Stage D：Rust L1 C/A 核心，替换 gps-sdr-sim。
4. Stage G：C++/UHD 发射 + 校准 + 真实接收机。

## 需要确认

- 地图 provider：高德（境内）/ MapLibre + OSM/MapTiler；是否有 key。
- 路径规划：OSRM 公共/自托管 / Valhalla / 高德。
- 是否现在安装 Rust toolchain（服务器暂无 cargo）并构建 `gnss-tx`。
