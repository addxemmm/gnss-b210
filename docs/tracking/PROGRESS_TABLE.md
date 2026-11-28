<!-- AUTO-GENERATED FROM docs/tracking/status.json BY python/render_progress.py. DO NOT EDIT DIRECTLY. -->

# GNSS-B210 开发 / 适配 / 验证进度总表

> 最后更新：`2026-11-28` · 基线提交：`84e9f8b` · 浏览器总表：[PROGRESS_TABLE.html](PROGRESS_TABLE.html) · 任务卡：[BACKLOG.md](BACKLOG.md)

## 1. 关键指标汇总

| 维度 | 已通过 / 总数 | 说明 |
|---|---:|---|
| 代码实现 | **16 / 16** | 全部单系统信号接入 CLI/API/Web |
| 自研自检 | **16 / 16** | 码、电文、BCH/LDPC/CRC、相关峰 |
| GNSS-SDR 静态 | **11 / 16** | 文件级 PASS（其余 5 个无接收链） |
| UB482 静态 | **2 / 16** | 已过：GPS L1 C/A · BeiDou B1I（COM5 在线排查 M3） |
| Mi 10 静态 | **4 / 16** | GPS L1 / Galileo E1 / BeiDou B1I / GLONASS G1 |
| Mi 10 动态 | **4 / 16** | 4 信号均已通过 600 s 路线验证 |

## 2. 16 信号三维验证矩阵（静 / 动）

图例：`✅` 通过 · `🟡` 部分通过/待测 · `⛔` 阻塞/未通过 · `—` 硬件不支持

| # | 信号 | 频点 MHz | 代码 | 自检 | GNSS-SDR (静/动) | UB482 (静/动) | Mi 10 (静/动) | 当前结论 / 下一步 |
|---:|---|---:|:---:|:---:|---|---|---|---|
| 1 | **GPS L1 C/A** | 1575.42 | ✅ | ✅ | ✅ PVT / 🟡 未单独跑 | ✅ 5.2 m (8 星) / 🟡 待测 | ✅ 3D Fix 3.8 m / ✅ 600 s · h 4.7 m | 端到端完成；UB482 COM5 3D 误差 5.2 m (SOL_COMPUTED)；Mi 10 600 s 路线 PASS (h 4.7 m / Δv -0.02 m/s)；下一步：M2: Mi 10 900 s 跨分块 + 走停转弯 + 10 次冷启动 TTFF |
| 2 | **GPS L1C** | 1575.42 | ✅ | ✅ | — 无接收链 / — 无接收链 | — 无 L1C 授权 / — 无 L1C 授权 | — 手机不支持 / — 手机不支持 | CNAV-2 / BCH / LDPC / TMBOC 自检 PASS；下一步：M6: 需 PocketSDR / UM980 |
| 3 | **GPS L2C** | 1227.60 | ✅ | ✅ | ✅ 26.9 m (6 星) / 🟡 未跑 | 🟡 单发 0 星 / 需 L1? / — 待静态 | — 无 L2 频段 / — 无 L2 频段 | GNSS-SDR 文件级 PASS；UB482 单发 0 星（单台 B210 不能 L1+L2C 同发）；下一步：M3-6: UB482 热启动缓存后复测 L2C 边界；M4: GNSS-SDR 动态 + 回环 |
| 4 | **GPS L5** | 1176.45 | ✅ | ✅ | ✅ 80.3 m (5 星) / 🟡 未跑 | — 无 L5 硬件 / — 无 L5 硬件 | 🟡 单发未捕获 / — 需主频辅助 | GNSS-SDR 文件级 PASS；Mi 10 需 L1+L5 辅助（单台 B210 共 LO 无法同发）；下一步：M4: B210 1176.45 MHz 回环校准 + GNSS-SDR 动态；M6: 双 SDR 同发 L1+L5 |
| 5 | **Galileo E1** | 1575.42 | ✅ | ✅ | ✅ PVT / ✅ 轨迹正确 | ⛔ 5 Msps 解出 2 星历 / OBS=0 / — 待静态 | ✅ 7/7 · 9.9 m / ✅ 600 s · h 1.0 m | Mi 10 (5 Msps 24.7 m) 与 GNSS-SDR 全 PASS；UB482 5 Msps 解出 #GALEPHEMA PRN 26/33 与 FINE 时标，无 OBSVMA；下一步：M2: Mi 10 900 s / 走停转弯 / TTFF；M3-4: UB482 走 /dev/shm 零 underflow 复测 5/20.46 Msps |
| 6 | **Galileo E5a** | 1176.45 | ✅ | ✅ | ✅ 12.8 m (8 星) / 🟡 未跑 | — 仅支持 E5b / — 无 E5a 硬件 | 🟡 单发未捕获 / — 需 E1 辅助 | GNSS-SDR PASS (12.8 m / 30 页 F/NAV)；Mi 10 需 E1+E5a 双 SDR；下一步：M4: B210 1176.45 MHz 回环 + GNSS-SDR 动态；M6: 双 SDR |
| 7 | **Galileo E5b** | 1207.14 | ✅ | ✅ | ✅ 36.5 m (6 星) / 🟡 未跑 | 🟡 有 E15b 授权待测 / 🟡 待测 | — 无 E5b / — 无 E5b | GNSS-SDR 文件级 PASS；UB482 版本串含 E15b 授权，待串口复测；下一步：M3-6: UB482 串口试测 E5b；M4: GNSS-SDR 动态 |
| 8 | **BeiDou B1I** | 1561.098 | ✅ | ✅ | ✅ PVT 22.2 m / 🟡 未跑 | ✅ 4.2 m (6 星) / 🟡 待测 | ✅ 10/10 · 9.9 m / ✅ 600 s · h 9.3 m | UB482 (4.2 m / 6 星历) + Mi 10 (14.8 m) + GNSS-SDR 全部 PASS；无需改 TGD1；下一步：M2: Mi 10 900 s / 走停转弯 / TTFF |
| 9 | **BeiDou B1C** | 1575.42 | ✅ | ✅ | — 无接收链 / — 无接收链 | — 无 B1C 授权 / — 无 B1C 授权 | — 证据不足 / — 无接收链 | B-CNAV1 / LDPC / QMBOC 自检 PASS；下一步：M6: 需 PocketSDR / UM980 |
| 10 | **BeiDou B2a** | 1176.45 | ✅ | ✅ | — 无接收链 / — 无接收链 | — 无 B2a 授权 / — 无 B2a 授权 | 🟡 单发未捕获 / — 需 B1I 辅助 | B-CNAV2 / GF(64) LDPC 自检 PASS；Mi 10 需双 SDR B1I+B2a；下一步：M6: PocketSDR / 双 SDR |
| 11 | **BeiDou B2b** | 1207.14 | ✅ | ✅ | — 无接收链 / — 无接收链 | — B2I ≠ B2b / — 无 B2b | — 手机不支持 / — 手机不支持 | B-CNAV3 / GF(64) LDPC 自检 7/7 帧 PASS；下一步：M6: PocketSDR / UM980 |
| 12 | **BeiDou B3I** | 1268.52 | ✅ | ✅ | ✅ 11.4 m (7 星) / 🟡 未跑 | 🟡 需 SignalGroup 2 / — 待静态 | — 手机不支持 / — 手机不支持 | GNSS-SDR 文件级 PASS；UB482 版本含 B123 授权，待查 SignalGroup 2；下一步：M3-6: 测试 UB482 CONFIG SIGNALGROUP 2；M4: GNSS-SDR 动态 |
| 13 | **GLONASS G1 C/A** | 1602.0 | ✅ | ✅ | ✅ 10.1 m (6 星) / 🟡 未跑 | 🟡 6 星 VARIANCE (~8 m 平面) / 🟡 待测 | ✅ 7 used · 3D Fix / ✅ 600 s · h 8.4 m | Mi 10 静/动 PASS；UB482 首次锁定 6/6 星解出莫斯科坐标，因磁盘发射 489 underflow 触发 VARIANCE；下一步：M2: Mi 10 900 s / 走停转弯 / TTFF；M3-5: UB482 改 /dev/shm 零 underflow 复测 G1 |
| 14 | **QZSS L1 C/A** | 1575.42 | ✅ | ✅ | — 无接收链 / — 无接收链 | ⛔ 解出 PRN 34/35 星历 / 无 PVT / — 待静态 | ⛔ 单系统 eph=0 / ⛔ 单系统未适配 | UB482 在 #GPSEPHEMA 中解码 PRN 34/35 (194/195)，无 OBSVMA；Mi 10 见 5 星 C/N0 49.8 但 eph=0；下一步：M3-5: UB482 零 underflow 延长至 240 s / 检查跟踪门限 |
| 15 | **GLONASS G2 C/A** | 1246.0 | ✅ | ✅ | ✅ 25.9 m (7 星) / 🟡 未跑 | 🟡 待测 (R12) / 🟡 待测 | — 1246 未见 / — 不支持 L2 | GNSS-SDR PASS；Mi 10 实测不支持 GLONASS L2；待 UB482 验收；下一步：M3-6: UB482 串口测 G2；M4: GNSS-SDR 动态 |
| 16 | **BeiDou B2I** | 1207.14 | ✅ | ✅ | ✅ 66.7 m* (基带等效) / 🟡 未跑 | 🟡 待测 (B123) / 🟡 待测 | — 1207 未见 / — 不支持 B2I | B1I 链基带等效 PASS (1929 PVT)；Mi 10 实测不支持；待 UB482 1207.14 MHz 验收；下一步：M3-6: UB482 串口测 B2I 射频；M4: GNSS-SDR 动态 |

## 3. 分阶段里程碑 (M1–M6)

| 里程碑 | 优先级 | 目标 | 验收标准 | 状态 |
|---|---|---|---|---|
| **M1** | P0 | 工程目录重构、参考清理与文档/进度 SSOT 化 | reference-icds 收纳 PDF、presets/{gnss-sdr,scenes} 分离、status.json→render_progress.py 校验零漂移、新文档/BACKLOG/AGENTS 落地 | ✅ |
| **M2** | P0 | Mi 10 优先：完成小米 10 支持的 4 信号全场景验收（900 s 持续流 / 高动态 / TTFF） | GPS L1 / GAL E1 / BDS B1I / GLO G1 均完成 300 s × 3 跨分块不中断（underflows=0）、走停转弯轨迹与 ≥10 次冷启动 TTFF 统计 | 🟡 |
| **M3** | P1 | UB482 串口诊断工具与多系统射频验证（L1 / B1I / E1 / G1 / QZSS / 副频） | M3-1/M3-2/M3-3 已 PASS（GPS L1 5.2 m、BDS B1I 4.2 m）；下一步以 /dev/shm 零 underflow 完成 G1/E1/QZSS 及副频 M3-6 | 🟡 |
| **M4** | P2 | GNSS-SDR 动态批量验证（其余 10 信号）与 B210 TX→RX 传导回环校准 | 11 个 GNSS-SDR 静态 PASS 信号全部补齐动态轨迹 PASS；B210 全频段（含 1176.45 MHz）回环频偏/增益校准表生成 | 🟡 |
| **M5** | P3 | Web 控制台多 SDR 能力联动与第二个非 UHD 驱动实现 | 前端接入 /api/v1/devices 能力边界拦截；C++ SdrSink 新增一个实际驱动及单测 | 🟡 |
| **M6** | P4 | 硬件扩展：PocketSDR / UM980 新信号验收 & 双 LO（双 B210 / X310）真双频同发 | L1C/B1C/B2a/B2b 独立接收端到端 PASS；真实 L1+L5 双频同发让手机捕获副频 | ⛔ |

## 4. 验证与变更日志

| 日期 | 项目 | 模式 | 结果 |
|---|---|---|---|
| 2026-11-28 | 屏蔽箱双机联动实测 · GPS/B1I/E1/G1/QZSS | Mi 10 + UB482 COM5 | ✅ M3-1 串口探针完成 (19 pytest)；✅ UB482 GPS L1 (5.2 m) & BeiDou B1I (4.2 m / 6 星历) 3D Fix PASS；🟡 UB482 G1 锁定 6/6 星解出莫斯科坐标 8 m (489 underflow 触发 VARIANCE)；UB482 E1 5 Msps 解出 2 星历、QZSS 解出 PRN 34/35 星历；Mi 10 B1I/E1/G1 3D Fix PASS |
| 2026-11-28 | M1 重构 + UB482 COM5 实测诊断 | 工程 / 串口 | ✅ 清理旧参考目录，建立 status.json SSOT 流水线；COM5 实测推翻 MASK 假设（MASK -0.0），确认 GPSEPHEMA 残留 17 条旧星历、ANTENNAA=OFF，制定 Mi 10 优先 + UB482 分阶段计划 |
| 2026-11-27 | GPS L1 C/A · Mi 10 · 内罗毕 | 动态 600 s | ✅ truth 匹配 5 fix 历元；末次水平 4.7 m、3D 32.9 m、速度误差 -0.02 m/s |
| 2026-11-27 | Galileo E1 · Mi 10 · 内罗毕 | 动态 600 s | ✅ 匹配 333 历元；水平 1.0 m、3D 25.8 m、速度误差 +0.02 m/s |
| 2026-11-27 | BeiDou B1I · Mi 10 · 北京 | 动态 600 s | ✅ 重启手机后 PASS；匹配 272 历元；水平 9.3 m、3D 10.8 m、速度误差 -0.12 m/s |
| 2026-11-27 | GLONASS G1 · Mi 10 · 莫斯科 | 动态 600 s | ✅ 匹配 196 历元；水平 8.4 m、3D 23.3 m、速度误差 -0.88 m/s；静态 7 used 3D Fix |
| 2026-11-27 | GLONASS G2 · GNSS-SDR / Mi 10 | 静态 180 s / 200 s | ✅ GNSS-SDR 7 星 7275 PVT 3D 25.9 m；⛔ Mi 10 不支持 1246 MHz |
| 2026-11-27 | BeiDou B2I · GNSS-SDR / Mi 10 | 静态 120 s / 200 s | ✅ GNSS-SDR 基带等效 12 星 1929 PVT 3D 66.7 m；⛔ Mi 10 不支持 1207.14 MHz |
| 2026-11-27 | QZSS L1 C/A · Mi 10 · 东京 | 静态 / 诊断组合 | ⛔ QZSS 单系统 3–6 星 C/N0 54.5 仍 eph=0；GPS+QZSS 诊断组合 QZS 3/3 used（不计入单系统） |
| 2026-11-27 | GPS L5 / GAL E5a / BDS B2a · Mi 10 | 静态 20.46 Msps | 🟡 USB3 underflows=0，Mi 10 单发未捕获 1176.45 MHz；GNSS-SDR 此前已 PASS (L5/E5a) |
| 2026-11-26 | UB482 初测 · TCP 5001/5002 | 静态 | ✅ GPS L1 24 m；🟡 B1I 8 星但 INSUFFICIENT_OBS；⛔ E1 0 星；之后 ANTENNAA=OFF |
