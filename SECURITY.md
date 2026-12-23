# 安全与合规政策

**简体中文** · [English](SECURITY.en.md)

## 1. 无线电法规与射频安全合规

GNSS 导航频段属于受各国无线电法规严格保护的航空与授时安全频段。使用 **GNSS-B210** 时必须遵守以下强制要求：

1. **禁止空口辐射**：严禁在未经无线电管理机构书面许可的情况下，连接发射天线向公共空域辐射任何模拟 GNSS 信号。
2. **仅限屏蔽/传导环境**：真实发射必须在**射频屏蔽箱 / 电波暗室**内进行，或经 **≥40 dB 固定衰减器 + DC Block** 传导连接至接收机或 50 Ω 假负载。
3. **默认安全状态**：
   - `gnss-tx`、`box_link_cal.py`、`loopback_cal.py` 与 `bench_suite.py` 均默认 `--dry-run`（零射频发射）。
   - 真实发射需同时显式提供 `--tx`（或 `--execute --confirm-shielded-bench`）以及环境变量 `GNSS_ALLOW_TX=1` 与设备序列号白名单。
   - 后端控制面显式拒绝 `tx_mode=antenna`。
4. **物理防烧毁**：SDR 发射口最大输出约 +20 dBm；进行 TX→RX 环回测试时严禁无衰减直连 RX 口。
5. **用完即停**：测试结束后必须调用 `POST /api/v1/quick/stop` 并确认 `pgrep -a gnss-tx` 为空（`NO_TX`）。

## 2. 硬件与接收机保护提示

- **BlackSDR B210 mini 克隆版 FPGA**：若使用定制 FPGA 镜像的克隆板，请勿运行 `uhd_images_downloader` 或直接 `apt upgrade uhd-host`，并在发射前核对镜像 MD5（见 [`docs/handbook/HARDWARE_AND_SAFETY.md`](docs/handbook/HARDWARE_AND_SAFETY.md)）。
- **Unicore UB482 配置保护**：严禁发送 `freset`、随意执行 `saveconfig` 或发送不属于 Nebulas-II 的 `CONFIG SIGNALGROUP` 指令。

## 3. 安全漏洞报告

若发现影响控制面安全性（如命令注入、路径穿越、绕过 `GNSS_ALLOW_TX=1` 安全门禁或 `session_id` 锁）的漏洞，请勿直接发布公开 exploit：

1. 优先通过 GitHub **Security Advisories**（仓库页面 *Security → Report a vulnerability*）私密报告；
2. 报告请包含受影响的文件/端点、复现步骤、潜在影响与建议修复方案；
3. 维护者将在收到报告后尽快确认并协调修复与发布。
