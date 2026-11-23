# 第一个有效 Demo（GPS L1 C/A，全自研）

目标：从 Web 界面完成"星历 → 场景/运动 → 自研 Rust 生成 IQ/truth → 自研 C++/UHD 发射 dry-run → 自研验证器检查"。

> 不使用 gps-sdr-sim / SignalSim 作为后端；它们只作为数值对照。

## 1. 前置

- 服务器：`/home/emba/workspace/gnss`，`gnss-web` 已运行。
- B210：serial `2548123`，FPGA MD5 `f8a3511c7a2a5d13ed07a494b49c874e`。
- 浏览器：直接打开 `http://192.168.100.247:8080`（Windows 可运行 `scripts/connect.ps1`）。

## 2. 上传星历

1. 打开「星历」页。
2. 拖入 `brdc0010.22n`（或任意 RINEX 2/3 GPS 导航文件）。
3. 确认列表出现文件，记录 `path`（任务使用）。

## 3. 场景 / 路线（可选）

1. 打开「场景 / 地图」。
2. 选底图（国外 OSM/Esri；国内高德 GCJ-02）。
3. 点选至少两个航点。
4. 「规划路线」→ 检查距离/时长/转向。
5. 「保存」路线。

## 4. 运动剖面（可选）

1. 打开「运动剖面」。
2. 选择路线与预设（步行/骑行/摩托车/城市/高速）。
3. 调整目标速度/加减速/终点停止。
4. 「预览轨迹」→ 速度曲线/距离/时长。
5. 「保存轨迹 CSV」→ 记录路径。

## 5. 生成 IQ

1. 打开「GNSS 配置」。
2. 选择星历、开始时间（默认 `2022-01-01T00:00:00Z`）、时长 30 s、Fs 5 Msps、频点 1575.42 MHz、CN0 45、仰角 5°。
3. 静态点填 lat/lon/alt；或选择上一步保存的轨迹。
4. 「生成 IQ 任务」。
5. 打开「任务 / 发射」，查看状态/日志/产物：`rf.iq`、`truth.csv`、`rf.sigmf-meta`、`manifest.json`。

## 6. 发射 dry-run

1. 任务行点「发射 dry-run」。
2. 查看 `gnss-tx` 输出：应显示 `mode: dry-run (device will NOT be opened)`、参数、serial 白名单、无 RF。
3. 真实发射需要：
   - TX 接 ≥40 dB 衰减/假负载/屏蔽箱；
   - 环境变量 `GNSS_ALLOW_TX=1`；
   - 页面/接口 `mode=tx, confirm=true`；
   - 从低增益（0–10 dB）、短时长（≤10 s）开始。

## 7. 自研验证

```bash
cd /home/emba/workspace/gnss/app
python3 python/verify_l1.py <job>/out/rf.iq --fs 5000000 --prn 15 --blocks 20
```

判据：

- z-score > 20：有相关峰；
- z-score > 30：捕获可靠；
- 记录 Doppler 与码相位；与 truth 对比。

## 8. 验收

- [ ] 星历上传成功。
- [ ] 地图/路线/运动预览可用。
- [ ] 任务生成 `rf.iq`/`truth.csv`/SigMF/manifest。
- [ ] `verify_l1.py` 对至少 1 颗 PRN 得到 z > 20。
- [ ] `gnss-tx` dry-run 输出正确，未打开设备。
- [ ] 未发射 RF（真实发射另行确认）。

## 9. 已知限制（Demo 阶段）

- 仅 GPS L1 C/A；单频；5 Msps。
- 暂不做电离层/对流层精细模型（truth 标注 0）。
- 运动只跑一圈；无掉头/坡度。
- 载波相位初值/RTK 不在 Demo 范围。
- 真实发射未验证；需要衰减/屏蔽与人工确认。
