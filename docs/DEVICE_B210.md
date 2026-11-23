# B210 设备事实与注意事项

## 1. 实测信息（2026-11-23）

| 项 | 值 |
|---|---|
| 型号 | B210 mini（BlackSDR 克隆） |
| UHD 枚举 | `name: b210mini`，`product: B210`，`type: b200` |
| 序列号 | `2548123` |
| 硬件版本 | revision 4 |
| 固件 | FW 8.0 |
| FPGA | 16.0（自定义 blackSDR） |
| FPGA MD5 | `f8a3511c7a2a5d13ed07a494b49c874e` |
| UHD 版本 | 4.6.0（Ubuntu 24.04 包） |
| USB | USB 3.0，5000M |
| GPSDO | **无**（`No GPSDO found`） |
| 时钟源 | `internal`（可选 `external`、`gpsdo`） |
| 时间源 | `internal`（可选 `none`、`external`、`gpsdo`） |
| `ref_locked` | `false`（无外部参考） |
| TX 增益 | 0–89.75 dB，步进 0.25 dB |
| RX 增益 | 0–76 dB，步进 1 dB |
| 频率范围 | 50 MHz–6 GHz |
| 带宽 | 200 kHz–56 MHz |
| TX 通道 | 2（共享 TX LO） |
| RX 通道 | 2（共享 RX LO） |
| 默认 MCR | 16 MHz（自动） |

## 2. 关键坑

### 2.1 设备类型是 `type=b200`，不是 `b210`

```bash
# 错误
uhd_usrp_probe --args 'type=b210'   # No devices found

# 正确
uhd_usrp_probe --args 'type=b200'
uhd_usrp_probe --args 'serial=2548123'
uhd_find_devices
```

代码里用 `serial=2548123` 最稳。

### 2.2 必须使用自定义 FPGA

- 路径：`/usr/share/uhd/images/usrp_b210_fpga.bin`
- MD5：`f8a3511c7a2a5d13ed07a494b49c874e`
- 备份：`/home/emba/workspace/gnss/fpga/usrp_b210_fpga.blackSDR.bin`
- **禁止** `uhd_images_downloader`、`apt upgrade uhd-host`、官方安装包覆盖。

### 2.3 无 GPSDO

- 当前 `clock_source=internal`，TCXO 精度有限；
- 功能验证可以，定量时间/速度测试需要外部 10 MHz + PPS 或 GPSDO；
- 若以后装 GPSDO，**不能同时用外部 10 MHz**（硬件互斥，需拆 GPSDO）。

### 2.4 双通道共享 LO

- 2 TX 共享 TX LO，2 RX 共享 RX LO；
- 一台 B210 不能同时 L1+L5；
- 双通道只能在同一 56 MHz 窗口内工作。

### 2.5 USB3 与 underflow

- 61.44 Msps × sc16 ≈ 245 MB/s；
- 出现 `U`/`UUUU` 表示 underflow，接收机会失锁；
- 使用 USB3 直连、xHCI、不要 Hub；调 `send_frame_size`；
- 先 5/20/25 Msps，再挑战 61.44。

## 3. 常用命令

```bash
uhd_find_devices
uhd_usrp_probe --args 'type=b200' | head -200
uhd_usrp_probe --args 'serial=2548123' | head -200
md5sum /usr/share/uhd/images/usrp_b210_fpga.bin
lsusb -t | head -30
```

## 4. 安全测试顺序

1. 不接天线，TX 接 50Ω 假负载或 ≥40 dB 衰减器；
2. 先用 `--dry-run` 验证文件/参数；
3. 低增益（0–10 dB）、短时长（≤10 s）发 CW；
4. 用 B210 RX 或功率计确认电平；
5. 再接入屏蔽箱/接收机；
6. 全程监控温度、LO 锁定、underflow。
