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
- 默认 `--dry-run`；任务台的「生成后立即发射」开关默认开启，可随时关闭；高级任务页默认「发射 dry-run」，真实发射需 Popconfirm 二次确认；
- 后端要求 `GNSS_ALLOW_TX=1` 且 `confirm=true`（`/quick/start` 的 `tx=true` 同样受门禁）；
- 当前 systemd 已设置 `GNSS_ALLOW_TX=1`，因此任务台点「开始持续模拟」会真实发射；不需要发射时关闭右侧「持续发射 / 生成后立即发射」或停服务；
- **持续模式默认开启**：发射器会一直运行到点「停止」或达到 8 小时上限；离开前务必确认已停止（页面状态为“已停止/已完成”，`pgrep gnss-tx` 无进程）。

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

## 4. 软件门禁（当前实现）

- `services/health.py`：FPGA MD5 校验、serial `2548123`、USB3、磁盘；
- `api/quick.py` + `services/quick.py`：`GNSS_ALLOW_TX=0` 时 `tx=true` 直接 403；同一时间只允许一个任务；停止按钮 terminate 发射进程；
- `api/jobs.py`：`mode=tx` 需 `confirm=true`；
- `cpp/gnss-tx`：`--tx` 需 `GNSS_ALLOW_TX=1`，校验 serial，默认 dry-run；
- 发射状态（underflow/async_errors/退出码）写入 `jobs/<id>/tx.log`。
- 待补：独立 `services/safety.py` 审计日志、增益/时长硬上限、后端心跳 watchdog。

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
