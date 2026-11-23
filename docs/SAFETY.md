# 安全规范（必读）

## 1. FPGA：最高优先级

当前设备是 **B210 mini 克隆（BlackSDR）**，必须使用厂商提供的 FPGA 镜像，否则可能损坏设备。

- 宿主机路径：`/usr/share/uhd/images/usrp_b210_fpga.bin`
- 正确 MD5：`f8a3511c7a2a5d13ed07a494b49c874e`
- 已备份：`/home/emba/workspace/gnss/fpga/usrp_b210_fpga.blackSDR.bin`
- 本地源：`C:\Onedrive\StudyTool\SDR\usrp_b210\blacksdr_b210_mini\B210mini\FPGA配置文件\usrp_b210_fpga.bin`

### 禁止

- `uhd_images_downloader`
- `apt upgrade uhd-host` / `apt install --reinstall uhd-host`
- 用官方 UHD 安装包覆盖 `/usr/share/uhd/images/usrp_b210_fpga.bin`
- 在 Docker 里以读写方式挂载 `/usr/share/uhd/images`

### 必须

- 每次启动发射前校验 MD5；
- 不匹配时**拒绝发射**，只允许 `--dry-run`；
- 升级 UHD 前先备份 FPGA 并记录版本；
- 建议 `apt-mark hold uhd-host libuhd4.6.0`。

## 2. 设备

- 序列号白名单：`2548123`；
- UHD 参数：`type=b200`（不是 `b210`）或 `serial=2548123`；
- 当前无 GPSDO：`clock_source=internal`、`time_source=internal`、`ref_locked=false`；
- 外部 10 MHz/PPS 与 GPSDO 互斥（若以后装 GPSDO，需先拆掉才能用外部 10 MHz）。

## 3. 发射

### 默认策略

- **只允许传导/屏蔽**：TX → 衰减器（≥40 dB）→ 被测设备/屏蔽箱；
- 默认 `tx_mode=conducted`；
- `tx_mode=antenna` 在 v1 **直接拒绝**；
- 默认 `--dry-run`；页面默认「发射 dry-run」；真实发射需二次确认（Popconfirm），后端要求 `GNSS_ALLOW_TX=1`；
- 当前 systemd 已设置 `GNSS_ALLOW_TX=1`，但 Web 仍默认 dry-run，只有点「真实发射」并确认才会发；

### 功率

- B210 TX 最大 +20 dBm，**不要**直接接天线/接收机；
- 建议初始 TX gain 低（0–10 dB），外接 40–60 dB 衰减；
- 接收机输入不要超过其最大电平；先用最大衰减，再逐级降低；
- 没有功率计时，用 B210 RX 回环做相对功率表。

### 物理

- 发射前确认已接衰减器/假负载/屏蔽箱；
- 手机/接收机不要贴在 TX 口；
- 使用 DC Block 保护接收机；
- 不要空口辐射 GNSS 频段（违法且可能干扰航空/授时）。

## 4. 软件门禁

`services/safety.py` 必须实现：

1. FPGA MD5 校验；
2. 设备序列号校验；
3. `tx_mode` 校验（只允许 `dry_run`/`conducted`）；
4. `safety_ack` 必须为 true；
5. 增益/时长上限（如 gain ≤ 10 dB、duration ≤ 30 s，可配置）；
6. 发射进程 watchdog：后端心跳丢失 15 s → 停止；
7. 审计日志：时间、用户、场景、设备、增益、衰减、时长、结果。

## 5. 误操作恢复

- `gnssctl stop` 先停 TX，再停 Web；
- TX 收到 SIGINT 后发送空包 + `end_of_burst`；
- 若进程无响应：SIGTERM → 5 s → SIGKILL；
- 物理上先断开 TX 或加最大衰减，再排查；
- 设备异常（温度/LO 未锁/underflow）时，UI 红条告警并禁止再次发射。

## 6. 合规

- 仅用于自有设备/实验室测试；
- 不对外发射；
- 不干扰公共 GNSS 服务；
- 遵守当地无线电管理规定。
