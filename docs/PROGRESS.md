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
| 14 | QZSS L1 C/A | ✅ | ✅ | ⛔ 无链路 | ⛔ | 🟡 5 星 / eph=true / used=0 | **2026-11-27 手机解星历 PASS** |

统计：

- 代码实现：14/14
- 自研自检：14/14
- GNSS-SDR 文件级 PASS：9/14
- 手机端到端定位：4/14（GPS L1、GAL E1、BDS B1I、**GLO G1**）
- 手机可见性/星历：GPS L5、GAL E5a、BDS B2a、**QZSS L1（eph=true）**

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
| Mi 10 ADB | ✅ | `e03e3272`，Android 13 / MIUI V140 |

## 3. 本轮关键结果（2026-11-27）

| 任务 | 结果 | 证据 |
|---|---|---|
| GPS L1 链路对照 | ✅ PASS | 60 s，7 used，3D Fix，C/N0 47.0 |
| QZSS 星历 | ✅ 手机 `eph=true` | 5 PRN，C/N0 49.4，150 s，`--require-eph QZS` PASS |
| QZSS PVT | 🟡 `used=0` | 手机 PVT 不单独使用 QZSS |
| GLONASS G1 手机 | ✅ PASS | 7 used，3D Fix，位置 -1.2864/36.8172，C/N0 50.6 |
| GPS L5 单发手机 | ⛔ 未捕获 | 手机 L5 需要 L1 辅助/双频场景 |
| GAL E5a 单发手机 | ⛔ 未捕获 | 20.46 Msps underflows=0，但手机无 E5a |
| BDS B2a 单发手机 | ⛔ 未捕获 | 20.46 Msps underflows=0，但手机无 B2a |
| B210 20.46 Msps | ✅ underflows=0 | USB3 已恢复 |
| 手机锁屏采集 | ✅ | 150 s 连续 state，GNSScope 前台服务 |

## 4. 下一轮建议

| 优先级 | 任务 | 验收 |
|---|---|---|
| P1 | QZSS `used>0`：UB482 QZSS signal group，或 GPS+QZSS 诊断组合 | 至少 1 颗 QZS `used>0` |
| P1 | GPS L5 / GAL E5a / BDS B2a：主频+副频诊断场景 | 副频可见且 C/N0 达标 |
| P2 | GLONASS G1 动态/长时 | 轨迹/速度误差达标 |
| P2 | GLONASS G2 | 生成 + GNSS-SDR/接收机 |
| P3 | L1C/B1C/B2b | PocketSDR/UM98x 接收链 |
