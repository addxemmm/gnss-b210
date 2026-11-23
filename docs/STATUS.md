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
- **未发射任何 RF**；`uhd_usrp_probe` 只加载 FPGA 并读取传感器。

## 当前界面

- Dashboard：设备/FPGA/UHD/USB/磁盘/GPSDO/安全状态。
- 场景/地图：Leaflet、国内/国外免 key 底图切换、航点、OSRM 路线、保存路线。
- 运动剖面：步行/骑行/摩托车/城市/高速预设、目标速度/加减速/终点停止、10 Hz 轨迹预览、速度曲线、保存轨迹 CSV。
- GNSS 配置：星历/时间/采样率/频点/CN0/仰角/静态点/轨迹选择，创建生成任务。
- 星历：上传/列表/删除 RINEX。
- 任务/发射：生成任务列表、启动/停止、日志、产物下载。
- 设置：运行配置/设备/安全状态。

## 已完成的模块

- 运动引擎（Python）：WGS84/ECEF/ENU、折线弧长、梯形/三角形速度、显式阶段、10 Hz 采样、校验、7 个测试通过。
- C++/UHD 发射器：IQ16 流式、定时首包、underrun 统计、dry-run、serial/`GNSS_ALLOW_TX` 门禁；编译通过，dry-run 实测不打开设备。
- 星历/任务/轨迹 API：上传、列表、任务状态机、轨迹 CSV。
- 自研 L1 验证器 `python/verify_l1.py`：已在参考 IQ 上验证（z≈29）。

## 下一步

1. 接入自研 Rust `gnss-sim`（子 agent 进行中），跑 `scripts/demo_l1.sh`。
2. 运动轨迹 CSV → 任务 → IQ/truth → `gnss-tx` dry-run。
3. 真实 B210 发射（需确认衰减/屏蔽）。
4. 多星座/L5（后续）。

## 需要确认

- 地图 provider：高德栅格（境内，GCJ-02）/ OSM/Esri/Carto（境外，WGS84）；当前免 key，后续可加高德/百度/Google key。
- 路径规划：OSRM 公共已接入；后续可自托管 OSRM/Valhalla 或接高德 key。
- 下一步优先：运动剖面（Stage B）还是任务流水线（Stage C）。
