# 开发 / 适配 / 验证进度表

> 最后更新：2026-11-27
> 维护规则：每轮任务结束后更新本表；详细证据见 `docs/VALIDATION.md`，实现细节见 `docs/STATUS.md`。
>
> 图例：✅ 通过 · 🟡 部分通过/有限制 · ⛔ 未通过/不支持 · — 不适用

## 1. 信号矩阵

| # | 信号 | 代码 | 自检 | GNSS-SDR | UB482 | Mi 10 | 当前结论 |
|---|---|---|---|---|---|---|---|
| 1 | GPS L1 C/A | ✅ | ✅ | ✅ | ✅ 24 m | ✅ 3D Fix | 端到端可用 |
| 2 | GPS L1C | ✅ | ✅ | ⛔ 无链路 | ⛔ | ⛔ | 自检 only |
| 3 | GPS L2C | ✅ | ✅ | ✅ 26.9 m | ⛔ L1 only | ⛔ | 文件级 PASS |
| 4 | GPS L5 | ✅ | ✅ | ✅ 80.3 m | ⛔ 无 L5 | 🟡 L5-only 未捕获 | 文件级 PASS；手机需 L1 辅助 |
| 5 | Galileo E1 | ✅ | ✅ | ✅ | ⛔ | ✅ 3D Fix | 端到端可用 |
| 6 | Galileo E5a | ✅ | ✅ | ✅ 12.8 m | ⛔ | 🟡 单发未捕获 | 文件级 PASS；手机需 E1 辅助/L5 天线 |
| 7 | Galileo E5b | ✅ | ✅ | ✅ 36.5 m | 🟡 E5b only | ⛔ 无 E5b | 文件级 PASS |
| 8 | BeiDou B1I | ✅ | ✅ | ✅ | 🟡 8 星/PVT 不足 | ✅ 3D Fix | 端到端可用；UB482 待查 |
| 9 | BeiDou B1C | ✅ | ✅ | ⛔ 无链路 | ⛔ | ⛔ | 自检 only |
| 10 | BeiDou B2a | ✅ | ✅ | ⛔ 无链路 | ⛔ | 🟡 单发未捕获 | 自检 only；手机需 B1I 辅助 |
| 11 | BeiDou B2b | ✅ | ✅ | ⛔ 无链路 | ⛔ | ⛔ | 自检 only |
| 12 | BeiDou B3I | ✅ | ✅ | ✅ 11.4 m | ⛔ | ⛔ | 文件级 PASS |
| 13 | GLONASS G1 | ✅ | ✅ | ✅ 10.1 m | 🟡 | ✅ 7 used / 3D Fix | **2026-11-27 手机端到端 PASS** |
| 14 | QZSS L1 C/A | ✅ | ✅ | ⛔ 无链路 | ⛔ | ✅ GPS+QZSS：3 used / 3D Fix | **2026-11-27 QZSS used>0 PASS**；QZSS-only 不支持 |
| 15 | GLONASS G2 C/A | ✅ | ✅ | ✅ 25.9 m | 🟡 | — | **2026-11-27 文件级 PASS** |
| 16 | BeiDou B2I | ✅ | ✅ | ✅ 66.7 m* | 🟡 | ⛔ | **2026-11-27 基带等效 PASS**（B1I 链） |

统计：

- 代码实现：16/16
- 自研自检：16/16
- GNSS-SDR 文件级 PASS：11/16
- 手机端到端定位：4/16（GPS L1、GAL E1、BDS B1I、GLO G1）
- 手机组合 PVT：QZSS L1 + GPS L1（QZSS 3 used / 3D Fix）
- 手机可见性/星历：GPS L5、GAL E5a、BDS B2a、QZSS L1

> `*` B2I 使用 B1I 接收链做基带等效验证（同 2046 码 + D1/NH20）；1207.14 MHz 射频载波仍需 UB482/其他接收机验证。

## 2. 工具与适配

| 项目 | 状态 | 说明 |
|---|---|---|
| GNSScope 1.2.0 | ✅ | ADB Intent、tag、前台锁屏采集、系统时区、`eph` 状态 |
| `phone_validate.py` | ✅ | 安装/授权/采集/锁屏/停止/拉日志/判定 |
| `receiver_probe.py phone` | ✅ | `--tag`、`--truth`、`--band-only`、`--require-eph`、`--json-out` |
| Python 单测 | ✅ 13 | `python -m pytest python/tests -q` |
| 后端 pytest | ✅ 150 | 服务器 `.venv/bin/pytest -q` |
| Rust | ✅ 249 | `cargo test`（183 + 49 + 17） |
| B210 USB | ✅ USB 3.0 | `uhd_usrp_probe` → Operating over USB 3；20.46 Msps underflows=0 |
| SDR 抽象层 | ✅ | `gnss-tx --driver`（active: uhd；planned: hackrf/bladerf/pluto/limesdr/uhd_x310）；`/devices` 能力表；TX 审计 `tx_audit.ndjson` |
| Mi 10 ADB | ✅ | `e03e3272`，Android 13 / MIUI V140 |

## 3. 本轮关键结果（2026-11-27）

| 任务 | 结果 | 证据 |
|---|---|---|
| GPS L1 链路对照 | ✅ PASS | 60 s，7 used，3D Fix，C/N0 47.0 |
| QZSS 星历 | ✅ 手机 `eph=true` | 5 PRN，C/N0 49.4，150 s，`--require-eph QZS` PASS |
| QZSS `used>0` | ✅ GPS+QZSS 诊断 | QZS 3 used、3D Fix、`35.6762/139.6503` |
| GLONASS G1 手机 | ✅ PASS | 7 used，3D Fix，位置 -1.2864/36.8172，C/N0 50.6 |
| GLONASS G2 文件级 | ✅ PASS | 7 星，7275 PVT，2D 1.1 m / 3D 25.9 m |
| BeiDou B2I 基带 | ✅ PASS | 12 星，1929 PVT，2D 18.2 m / 3D 66.7 m（B1I 链） |
| GPS L5 单发手机 | ⛔ 未捕获 | 手机 L5 需要 L1 辅助/双频场景 |
| GAL E5a 单发手机 | ⛔ 未捕获 | 20.46 Msps underflows=0，但手机无 E5a |
| BDS B2a 单发手机 | ⛔ 未捕获 | 20.46 Msps underflows=0，但手机无 B2a |
| B210 20.46 Msps | ✅ underflows=0 | USB3 已恢复 |
| 手机锁屏采集 | ✅ | 150 s 连续 state，GNSScope 前台服务 |

## 4. 下一轮建议

| 优先级 | 任务 | 验收 |
|---|---|---|
| P1 | GPS L5 / GAL E5a / BDS B2a：主频+副频诊断组合（L1+L5、E1+E5a、B1I+B2a） | 副频可见且 C/N0 达标 |
| P2 | B2I 射频验收：UB482 B2I 跟踪/PVT（当前天线 OFF） | B2I 跟踪或 PVT |
| P2 | GLONASS G1 动态/长时 | 轨迹/速度误差达标 |
| P2 | GLONASS G2 手机/UB482 射频验收 | `eph=true` / `used>0` |
| P3 | SDR 抽象落地：HackRF / bladeRF / Pluto 实际驱动 | 至少一个非 UHD 驱动能发射 |
| P3 | L1C/B1C/B2b | PocketSDR/UM98x 接收链 |
