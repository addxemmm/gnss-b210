# 开发 / 适配 / 验证进度表

> 最后更新：2026-11-27
> 维护规则：每轮任务结束后更新本表；详细证据见 `docs/VALIDATION.md`，实现细节见 `docs/STATUS.md`。
>
> 可视化大表：`docs/PROGRESS_TABLE.html` · Markdown 大表：`docs/PROGRESS_TABLE.md`
>
> 图例：✅ 通过 · 🟡 部分通过/待补测 · ⛔ 未通过/不支持 · — 硬件不适用

## 1. 信号总览

| # | 信号 | 代码 | 自检 | GNSS-SDR | UB482 | Mi 10 | 当前结论 |
|---|---|---|---|---|---|---|---|
| 1 | GPS L1 C/A | ✅ | ✅ | ✅ | ✅ 24 m | ✅ 3D Fix | 端到端可用 |
| 2 | GPS L1C | ✅ | ✅ | ⛔ 无链路 | ⛔ | ⛔ | 自检 only |
| 3 | GPS L2C | ✅ | ✅ | ✅ 26.9 m | ⛔ L1 only | ⛔ | 文件级 PASS |
| 4 | GPS L5 | ✅ | ✅ | ✅ 80.3 m | ⛔ 无 L5 | 🟡 单发未捕获 | 文件级 PASS；手机需 L1 辅助 |
| 5 | Galileo E1 | ✅ | ✅ | ✅ | ⛔ | ✅ 3D Fix | 端到端可用 |
| 6 | Galileo E5a | ✅ | ✅ | ✅ 12.8 m | ⛔ | 🟡 单发未捕获 | 文件级 PASS；手机需 E1 辅助 |
| 7 | Galileo E5b | ✅ | ✅ | ✅ 36.5 m | 🟡 E5b only | ⛔ 无 E5b | 文件级 PASS |
| 8 | BeiDou B1I | ✅ | ✅ | ✅ | 🟡 8 星/PVT 不足 | ✅ 3D Fix | 端到端可用；UB482 待查 |
| 9 | BeiDou B1C | ✅ | ✅ | ⛔ 无链路 | ⛔ | ⛔ | 自检 only |
| 10 | BeiDou B2a | ✅ | ✅ | ⛔ 无链路 | ⛔ | 🟡 单发未捕获 | 自检 only；手机需 B1I 辅助 |
| 11 | BeiDou B2b | ✅ | ✅ | ⛔ 无链路 | ⛔ | ⛔ | 自检 only |
| 12 | BeiDou B3I | ✅ | ✅ | ✅ 11.4 m | ⛔ | ⛔ | 文件级 PASS |
| 13 | GLONASS G1 | ✅ | ✅ | ✅ 10.1 m | 🟡 | ✅ 7 used / 3D Fix | **2026-11-27 手机静态 + 动态 PASS** |
| 14 | QZSS L1 C/A | ✅ | ✅ | ⛔ 无链路 | ⛔ | ⛔ `eph=0` / 无 fix | **单系统未适配**；GPS+QZSS 仅诊断参考 |
| 15 | GLONASS G2 C/A | ✅ | ✅ | ✅ 25.9 m | 🟡 | ⛔ 1246 未见 | **文件级 PASS**；Mi 10 不支持 L2 |
| 16 | BeiDou B2I | ✅ | ✅ | ✅ 66.7 m* | 🟡 | ⛔ 1207 未见 | **基带等效 PASS**；Mi 10 不支持 B2I |

`*` B2I 使用 B1I 接收链做基带等效验证（同 2046 码 + D1/NH20）；1207.14 MHz 射频载波仍需 UB482/其他接收机。

## 2. 手机侧：静态定位 vs 动态运动

> 静态 = 固定点冷/温启动后 3D Fix；动态 = 路线运动（速度/航向/终点/跨分块）。
> Mi 10 实测，GNSScope 1.2.0 + `phone_validate.py`。

| # | 信号 | 静态定位 | 动态运动 | 证据 / 限制 |
|---|---|---|---|---|
| 1 | GPS L1 C/A | ✅ | ✅ | 静态 Nairobi 3D Fix hAcc 3.8 m；2.2 km 路线 43 km/h，终点误差约 1 m |
| 5 | Galileo E1 | ✅ | ✅ | 静态 7/7 3D Fix hAcc 9.9 m；240 s hold、10 m/s，终点 39.34111 |
| 8 | BeiDou B1I | ✅ | ✅ | 静态 10/10 3D Fix hAcc 9.9 m；150 s 路线跟随到终点 |
| 13 | GLONASS G1 | ✅ | ✅ | 静态 7 used / 3D Fix；路线运动已在 Mi 10 实测可用 |
| 14 | QZSS L1 C/A | ⛔ 单系统 `eph=0` | ⛔ | 仅 GPS+QZSS 诊断组合可出 PVT（不计入） |
| 4 | GPS L5 | ⛔ 单发未捕获 | ⛔ | 需 L1+L5 诊断组合 |
| 6 | Galileo E5a | ⛔ 单发未捕获 | ⛔ | 需 E1+E5a 诊断组合 |
| 10 | BeiDou B2a | ⛔ 单发未捕获 | ⛔ | 需 B1I+B2a 诊断组合 |
| 3 | GPS L2C | — 手机无 L2C | — | 手机侧不适用 |
| 7 | Galileo E5b | — 手机无 E5b | — | 手机侧不适用 |
| 9 | BeiDou B1C | — | — | 手机无可用接收链 |
| 11 | BeiDou B2b | — | — | 手机无可用接收链 |
| 12 | BeiDou B3I | — | — | 手机无可用接收链 |
| 15 | GLONASS G2 | ⛔ 1246 未见 | — | Mi 10 不支持 GLONASS L2 |
| 16 | BeiDou B2I | ⛔ 1207 未见 | — | Mi 10 不支持 B2I |

手机统计：

- 静态独立端到端：**4/16**（GPS L1、GAL E1、BDS B1I、GLO G1）
- 静态组合 PVT（诊断，不计入）：**QZSS L1 + GPS L1：QZS 3 used / 3D Fix**；QZSS 单系统仍 `eph=0`
- 动态端到端：**4/16**（GPS L1、GAL E1、BDS B1I、GLO G1）
- 动态待补：**QZSS（单系统未适配）、L5/E5a/B2a（需第二台 SDR）**

## 3. 接收机 / 文件级：静态 vs 动态

| # | 信号 | 接收机静态 | 接收机动态 | 说明 |
|---|---|---|---|---|
| 1 | GPS L1 C/A | ✅ | 🟡 待系统测试 | GNSS-SDR/UB482 静态已过；动态未单独成表 |
| 2 | GPS L1C | ⛔ | ⛔ | 无接收链 |
| 3 | GPS L2C | ✅ 26.9 m | 🟡 待测 | GNSS-SDR 120 s 静态；动态未跑 |
| 4 | GPS L5 | ✅ 80.3 m | 🟡 待测 | 90 s 静态；动态未跑 |
| 5 | Galileo E1 | ✅ | ✅ | GNSS-SDR 静态与运动均定位正确 |
| 6 | Galileo E5a | ✅ 12.8 m | 🟡 待测 | 90 s 静态；动态未跑 |
| 7 | Galileo E5b | ✅ 36.5 m | 🟡 待测 | 60 s 静态；动态未跑 |
| 8 | BeiDou B1I | ✅ | 🟡 待测 | GNSS-SDR 静态；150 s 动态主要在手机侧 |
| 9 | BeiDou B1C | ⛔ | ⛔ | 无接收链 |
| 10 | BeiDou B2a | ⛔ | ⛔ | 无接收链 |
| 11 | BeiDou B2b | ⛔ | ⛔ | 无接收链 |
| 12 | BeiDou B3I | ✅ 11.4 m | 🟡 待测 | 240 s 静态；动态未跑 |
| 13 | GLONASS G1 | ✅ 10.1 m | 🟡 待测 | 120 s 静态；动态未跑 |
| 14 | QZSS L1 C/A | ⛔ | ⛔ | GNSS-SDR 无 QZSS 链；UB482 当前 0 星 |
| 15 | GLONASS G2 | ✅ 25.9 m | 🟡 待测 | 180 s 静态、7275 PVT；动态未跑 |
| 16 | BeiDou B2I | ✅ 66.7 m* | 🟡 待测 | 120 s 静态、1929 PVT；动态未跑 |

接收机统计：

- 静态 PASS：**11/16**
- 动态已明确 PASS：**1/16**（Galileo E1）
- 动态待补：其余 10 个静态 PASS 信号
- 无接收链/仅自检：L1C、B1C、B2a、B2b、QZSS

## 4. 工具与适配

| 项目 | 状态 | 说明 |
|---|---|---|
| GNSScope 1.2.0 | ✅ | ADB Intent、tag、前台锁屏采集、系统时区、`eph` 状态 |
| `phone_validate.py` | ✅ | 安装/授权/采集/锁屏/停止/拉日志/判定 |
| `receiver_probe.py phone` | ✅ | `--tag`、`--truth`、`--band-only`、`--require-eph`、`--json-out` |
| Python 单测 | ✅ 13 | `python -m pytest python/tests -q` |
| 后端 pytest | ✅ 184 | 服务器 `.venv/bin/pytest -q` |
| Rust | ✅ 268 | `cargo test`（23 + 189 + 56） |
| Web | ✅ 8 | `npm test` / `npm run build` |
| C++ | ✅ | `gnss-tx` 构建通过（SDR 抽象层） |
| B210 USB | ✅ USB 3.0 | `uhd_usrp_probe` → Operating over USB 3；20.46 Msps underflows=0 |
| SDR 抽象层 | ✅ | `--driver`（active: uhd；planned: hackrf/bladerf/pluto/limesdr/uhd_x310）；`/devices` 能力表；TX 审计 |
| Mi 10 ADB | ✅ | `e03e3272`，Android 13 / MIUI V140 |

## 5. 本轮关键结果（2026-11-27）

| 任务 | 静态/动态 | 结果 | 证据 |
|---|---|---|---|
| GPS L1 链路对照 | 静态 | ✅ PASS | 60 s，7 used，3D Fix，C/N0 47.0 |
| QZSS 星历（早期构建） | 静态 | 历史记录 | 旧构建曾 `eph=true`（5 PRN），当前构建不可复现 |
| QZSS 星历（当前构建） | 静态 | ⛔ QZSS-only `eph=0` | 手机引擎限制；组合诊断仅供参考 |
| QZSS 选星 | 静态 | ✅ 修复 | RINEX 仅 1 颗 L1 C/A 健康记录导致单星计划；自动回退后东京 6 星（mask 5°） |
| QZSS + GPS 诊断组合（东京） | 静态 | 参考 | QZS 3/3 used、eph=259、GPS 7 used；**不计入单系统，暂缓** |
| QZSS + GPS 诊断组合（东京） | 动态 | 参考 | 300 s 路线 QZS 3/3 used、eph=346；**不计入单系统，暂缓** |
| GLONASS G2（莫斯科） | 静态 | ⛔ 手机未见 | 1246 MHz 无信号；Mi 10 不支持 GLONASS L2 |
| BeiDou B2I（北京） | 静态 | ⛔ 手机未见 | 1207.14 MHz 无信号；Mi 10 不支持 B2I |
| QZSS `used>0` | 静态 | ✅ GPS+QZSS 诊断 | QZS 3 used、3D Fix、`35.6762/139.6503` |
| GLONASS G1 手机 | 静态 | ✅ PASS | 7 used，3D Fix，位置 `-1.2864/36.8172`，C/N0 50.6 |
| GLONASS G1 手机 | 动态 | ✅ PASS | Mi 10 路线运动正常可用（2026-11-27 用户实测） |
| GPS L1 600 s 路线 | 动态 | ✅ PASS | truth 5 历元；水平 4.7 m、3D 32.9 m、速度 −0.02 m/s |
| Galileo E1 600 s 路线 | 动态 | ✅ PASS | truth 333 历元；1.0 m、25.8 m、+0.02 m/s |
| BeiDou B1I 600 s 路线 | 动态 | ✅ PASS | 重启后 272 历元；9.3 m、10.8 m、−0.12 m/s |
| GLONASS G1 600 s 路线 | 动态 | ✅ PASS | 196 历元；8.4 m、23.3 m、−0.88 m/s |
| 跨星座切换 | — | ⚠ 注意 | Galileo→B1I 首次 `eph=0`；重启手机后同一信号 PASS |
| GLONASS G2 文件级 | 静态 | ✅ PASS | 7 星，7275 PVT，2D 1.1 m / 3D 25.9 m |
| BeiDou B2I 基带 | 静态 | ✅ PASS | 12 星，1929 PVT，2D 18.2 m / 3D 66.7 m（B1I 链） |
| GPS L5 / E5a / B2a 单发手机 | 静态 | ⛔ 未捕获 | 需主频+副频诊断组合 |
| B210 20.46 Msps | — | ✅ underflows=0 | USB3 已恢复 |
| 手机锁屏采集 | — | ✅ | 150 s 连续 state，GNSScope 前台服务 |

## 6. 下一轮测试计划（按静态/动态分开）

### 静态

| 优先级 | 任务 | 验收 |
|---|---|---|
| P1 | B2I UB482 射频验收 | B2I 跟踪或 PVT |
| P2 | QZSS 单系统手机适配（阻塞：Mi 10 `eph=0`） | QZSS-only fix 或 `used>0` |
| P2 | G2 / B2I UB482 射频（Mi 10 已确认不支持） | 跟踪或 PVT |
| P2 | UB482 天线恢复 + QZSS signal group | QZSS/B1I/B2I 至少一项 PVT |
| P3 | QZSS 生成侧 300 bit 子帧自检（可选） | 独立解码 subframe 1–3 |
| P3 | 各信号冷启动 TTFF / hAcc 统计 | 每个手机可定位信号 ≥10 次 |

### 动态

| 优先级 | 任务 | 验收 |
|---|---|---|
| P1 | GPS/GAL/B1I/GLO 600 s 长时（单系统） | ✅ 已过：水平 1.0–9.3 m、速度误差 ≤0.88 m/s |
| P2 | 跨分块持续流（300 s chunk × ≥3） | chunk 边界 fix 不中断、underflow=0 |
| P2 | G2/B2I 接收机动态 | UB482/其他接收机，轨迹误差可量化 |
| P2 | 高动态/加减速/停车转弯 | 速度/航向/终点误差达标 |
| P3 | 静态 ↔ 动态切换 | 锁定后起步、终点停车不丢星 |
