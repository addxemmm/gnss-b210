<!-- AUTO-GENERATED FROM docs/tracking/status.json BY python/render_progress.py. DO NOT EDIT DIRECTLY. -->

# GNSS-B210 开发 / 适配 / 验证进度总表

> 最后更新：`2026-11-29` · 基线提交：`3956995` · 浏览器总表：[PROGRESS_TABLE.html](PROGRESS_TABLE.html) · 任务卡：[BACKLOG.md](BACKLOG.md)

## 1. 关键指标汇总

| 维度 | 已通过 / 总数 | 说明 |
|---|---:|---|
| 代码实现 | **16 / 16** | 全部单系统信号接入 CLI/API/Web |
| 自研自检 | **16 / 16** | 码、电文、BCH/LDPC/CRC、相关峰 |
| GNSS-SDR 静态 | **11 / 16** | 文件级 PASS（其余 5 个无接收链） |
| UB482 静态 | **3 / 16** | 已过：GPS L1 C/A · BeiDou B1I · GLONASS G1 C/A（COM5 在线排查 M3） |
| Mi 10 静态 | **4 / 16** | GPS L1 / Galileo E1 / BeiDou B1I / GLONASS G1 |
| Mi 10 动态 | **4 / 16** | 4 信号均已通过 600 s 路线验证 |

## 2. 当前下一步优先事项（Next Up）

- **[M3-5 · P1] UB482 主→副频交接硬件实验（脚本已就绪）**：ub482_handover.py + 5 mock tests 已完成；批跑结束后测 B1I→B3I/B2I、G1→G2、L1→L2C，只读 OBSVMA，禁止 SIGNALGROUP/freset/saveconfig。
- **[M4-1 · P0] GNSS-SDR 动态补测（7/11 PASS，剩余 4 项 partial）**：GPS L1/L2C、GLO G1/G2、BDS B2I、GAL E1/E5B 已通过；BDS B1I、GPS L5、GAL E5A、BDS B3I 保留 100 m 门禁失败证据，后续单独调 PLL/DLL 或轨迹速度。
- **[M5-2 · P2] 实现第二个非 UHD SDR 驱动（HackrfSink）**：按 SDR_ABSTRACTION.md 在 cpp/gnss-tx 实现条件编译 sink、工厂注册与 C++/后端单测；无第二台硬件时仅构建与 mock 验证。

## 3. 16 信号三维验证矩阵（静 / 动）

图例：`✅` 通过 · `🟡` 部分通过/待测 · `⛔` 阻塞/未通过 · `—` 硬件不支持

| # | 信号（频点） | 代码 | 自检 | GNSS-SDR (静/动) | UB482 (静/动) | Mi 10 (静/动) | 当前结论 / 下一步 |
|---:|---|---:|:---:|:---:|---|---|---|---|
| 1 | **GPS L1 C/A**<br>1575.42 MHz | ✅ | ✅ | ✅ PVT / ✅ 动态 1338 m / 末点 9.8 m | ✅ 5.2 m (8 星) / 🟡 待测 | ✅ 3D Fix 3.8 m / ✅ 600 s · h 4.7 m | 端到端完成；UB482 COM5 3D 误差 5.2 m；Mi 10 历史 600 s 路线 PASS；2026-11-29 150 s 短采 12 星 eph/alm=true 但 el=0/无 Fix，判定商业 HAL 限制；下一步：GPS 保持历史 600 s 基线结项；不再长时发射/盲改 LNAV；后续如需 GPS 用外部接收机验证 |
| 2 | **GPS L1C**<br>1575.42 MHz | ✅ | ✅ | — 无接收链 / — 无接收链 | — 无 L1C 授权 / — 无 L1C 授权 | — 手机不支持 / — 手机不支持 | CNAV-2 / BCH / LDPC / TMBOC 自检 PASS；下一步：M6: 需 PocketSDR / UM980 |
| 3 | **GPS L2C**<br>1227.60 MHz | ✅ | ✅ | ✅ 26.9 m (6 星) / ✅ 动态 212831 m* / 末点 17.2 m（PVT 位移含离群） | 🟡 L1热身后单发0星 / — 待静态 | — 无 L2 频段 / — 无 L2 频段 | GNSS-SDR 文件级 PASS；UB482 L1 热身后切 L2C 仍 OBS=0（单台 B210 不能 L1+L2C 同发）；下一步：M4: GNSS-SDR 动态 + 回环；M6: 双发 L1+L2C 实测 UB482 |
| 4 | **GPS L5**<br>1176.45 MHz | ✅ | ✅ | ✅ 80.3 m (5 星) / 🟡 动态末点 338.8 km，PVT 离群/失锁 | — 无 L5 硬件 / — 无 L5 硬件 | 🟡 单发未捕获 / — 需主频辅助 | GNSS-SDR 文件级 PASS；Mi 10 需 L1+L5 辅助（单台 B210 共 LO 无法同发）；下一步：M4: B210 1176.45 MHz 回环校准 + GNSS-SDR 动态；M6: 双 SDR 同发 L1+L5 |
| 5 | **Galileo E1**<br>1575.42 MHz | ✅ | ✅ | ✅ PVT / ✅ 轨迹正确 | ⛔ 5/20M 解星历 / OBS=0 / — 待静态 | ✅ 7/7 · 9.9 m / ✅ 600s 1.0m · 走停 3.8m | Mi 10 600 s & M2-2 城市走停转弯 PASS (h 3.8 m / Δv -0.00 m/s)；M2-1 900 s 811 历元 / h 2.2 m / 0 underflow；UB482 20.46 Msps 刷新星历但 OBSVMA=0；下一步：M2-3: TTFF/hAcc 实测；M3-4: 排查 UB482 解星历无 OBSVMA 原因 |
| 6 | **Galileo E5a**<br>1176.45 MHz | ✅ | ✅ | ✅ 12.8 m (8 星) / 🟡 动态末点 1.4 Mm 离群；尾10%中位 70 m | — 仅支持 E5b / — 无 E5a 硬件 | 🟡 单发未捕获 / — 需 E1 辅助 | GNSS-SDR PASS (12.8 m / 30 页 F/NAV)；Mi 10 需 E1+E5a 双 SDR；下一步：M4: B210 1176.45 MHz 回环 + GNSS-SDR 动态；M6: 双 SDR |
| 7 | **Galileo E5b**<br>1207.14 MHz | ✅ | ✅ | ✅ 36.5 m (6 星) / ✅ 动态 1941 m / 末点 14.2 m | 🟡 单发 OBS=0 (5 uf) / 🟡 待静态 | — 无 E5b / — 无 E5b | GNSS-SDR 文件级 PASS；UB482 1207.14 MHz 20.46 Msps 单发 120 s OBSVMA=0（需 E1+E5b 或继续排查）；下一步：M4: GNSS-SDR 动态；M6: 双发 E1+E5b 验证 UB482 |
| 8 | **BeiDou B1I**<br>1561.098 MHz | ✅ | ✅ | ✅ PVT 22.2 m / 🟡 动态仅 256 m / 末点 1137 m | ✅ 4.2 m (6 星) / 🟡 待测 | ✅ 10/10 · 9.9 m / ✅ 600s 9.3m · 走停 11.5m · 900s 4.8m | UB482 (4.2 m) + Mi 10 600 s & M2-2 走停转弯 (h 11.5 m / 227 历元) + M2-1 900 s (803 历元 / h 4.8 m) + GNSS-SDR 全 PASS；900 s 有 1 次 underflow；下一步：M2-3: TTFF 实测；M4-1: GNSS-SDR 动态 |
| 9 | **BeiDou B1C**<br>1575.42 MHz | ✅ | ✅ | — 无接收链 / — 无接收链 | — 无 B1C 授权 / — 无 B1C 授权 | — 证据不足 / — 无接收链 | B-CNAV1 / LDPC / QMBOC 自检 PASS；下一步：M6: 需 PocketSDR / UM980 |
| 10 | **BeiDou B2a**<br>1176.45 MHz | ✅ | ✅ | — 无接收链 / — 无接收链 | — 无 B2a 授权 / — 无 B2a 授权 | 🟡 单发未捕获 / — 需 B1I 辅助 | B-CNAV2 / GF(64) LDPC 自检 PASS；Mi 10 需双 SDR B1I+B2a；下一步：M6: PocketSDR / 双 SDR |
| 11 | **BeiDou B2b**<br>1207.14 MHz | ✅ | ✅ | — 无接收链 / — 无接收链 | — B2I ≠ B2b / — 无 B2b | — 手机不支持 / — 手机不支持 | B-CNAV3 / GF(64) LDPC 自检 7/7 帧 PASS；下一步：M6: PocketSDR / UM980 |
| 12 | **BeiDou B2I**<br>1207.14 MHz | ✅ | ✅ | ✅ 66.7 m* (基带等效) / ✅ 动态 1266 m / 末点 51.4 m | 🟡 单发 OBS=0 (0 uf) / 🟡 待静态 | — 1207 未见 / — 不支持 B2I | GNSS-SDR 基带等效 PASS；UB482 1207.14 MHz 零 underflow 单发 120 s OBS=0；Mi 10 不支持；下一步：M4: GNSS-SDR 动态；M6: 双发 B1I+B2I 验证 UB482 |
| 13 | **BeiDou B3I**<br>1268.52 MHz | ✅ | ✅ | ✅ 11.4 m (7 星) / 🟡 动态 1804 m 但北向滞后，末点 688.8 m | 🟡 SIGNALGROUP 禁用；20.46M/85s 仍 0 观测 / — 待静态 | — 手机不支持 / — 手机不支持 | GNSS-SDR 文件级 PASS；UB482 单发 120 s OBS=0；CONFIG SIGNALGROUP 已证伪且禁止执行，待 B1I→B3I 主副频短时交接；下一步：M3-5: B1I→B3I 交接实验；M4: GNSS-SDR 动态 |
| 14 | **GLONASS G1 C/A**<br>1602.0 MHz | ✅ | ✅ | ✅ 10.1 m (6 星) / ✅ 动态 1333 m / 末点 13.6 m | ✅ 8/8 SOL_COMPUTED · GST 3.54 m（预热 55 s） / 🟡 待测 | ✅ 8/8 · 3D Fix / ✅ 600 s · h 8.4 m · 900 s h 7.2 m | Mi 10 静/动 + M2-2 走停转弯 PASS（361 历元，h 2.5 m）+ M2-1 900 s 849 历元 / h 7.2 m / 0 uf；UB482 GLO 预热 55 s 后 8/8 SOL_COMPUTED，GST 3.54 m；下一步：M3-4/5: QZSS/B3I 按 55 s 预热流程；E1 暂停调参；M2-3: TTFF |
| 15 | **GLONASS G2 C/A**<br>1246.0 MHz | ✅ | ✅ | ✅ 25.9 m (7 星) / ✅ 动态 1337 m / 末点 4.9 m | 🟡 单发 0；G1→G2 交接 7 星观测 / 🟡 待静态 | — 1246 未见 / — 不支持 L2 | GNSS-SDR PASS；UB482 单发 G2 OBS=0，但 G1 预热后 13.7 s 间隙交接可出现 7 颗 G2 观测（16 历元）；下一步：M6-2 双 LO 同时 G1+G2；交接工具已证 G2 可伴随 |
| 16 | **QZSS L1 C/A**<br>1575.42 MHz | ✅ | ✅ | — 无接收链 / — 无接收链 | ⛔ 55/120 s 预热仍 0 观测（QZS eph=0） / — 待静态 | ⛔ 单系统 eph=0 / ⛔ 单系统未适配 | UB482 在 #GPSEPHEMA 中解码 PRN 34/35 (194/195)，无 OBSVMA；Mi 10 见 5 星 C/N0 49.8 但 eph=0；下一步：M3-5: UB482 OBSVMA/PSR 链路 + 主频辅助短时交接 |

## 4. 分阶段里程碑 (M1–M6)

| 里程碑 | 优先级 | 目标 | 验收标准 | 状态 |
|---|---|---|---|---|
| **M1** | P0 | 工程目录重构、参考清理与文档/进度 SSOT 化 | reference-icds 收纳 PDF、presets/{gnss-sdr,scenes} 分离、status.json→render_progress.py 校验零漂移、新文档/BACKLOG/AGENTS 落地 | ✅ |
| **M2** | P0 | Mi 10 优先：完成小米 10 支持的 4 信号全场景验收（900 s 持续流 / 高动态 / TTFF） | BDS/GAL/GLO 均完成 900 s 跨分块（BDS 1 uf，GAL/GLO 0 uf；803/811/849 历元）；走停转弯 GAL/BDS/GLO PASS；GPS 长时 eph=0 已止损；TTFF 工具就绪 | 🟡 |
| **M3** | P1 | UB482 串口诊断工具与多系统射频验证（L1 / B1I / E1 / G1 / QZSS / 副频） | M3-1/M3-2/M3-3 已 PASS（GPS L1 5.2 m、BDS B1I 4.2 m）；GLO G1 预热 55 s 后 8/8 SOL_COMPUTED（GST 3.54 m）；SIGNALGROUP 已证伪禁用；E1/QZSS/B3I 多次预热 0 观测，暂停调参 | 🟡 |
| **M4** | P2 | GNSS-SDR 动态批量验证（其余 10 信号）与 B210 TX→RX 传导回环校准 | 11 个 GNSS-SDR 静态 PASS 信号全部补齐动态轨迹 PASS；B210 全频段（含 1176.45 MHz）回环频偏/增益校准表生成 | 🟡 |
| **M5** | P3 | Web 控制台多 SDR 能力联动与第二个非 UHD 驱动实现 | 前端接入 /api/v1/devices 能力边界拦截；C++ SdrSink 新增一个实际驱动及单测 | 🟡 |
| **M6** | P4 | 硬件扩展：PocketSDR / UM980 新信号验收 & 双 LO（双 B210 / X310）真双频同发 | L1C/B1C/B2a/B2b 独立接收端到端 PASS；真实 L1+L5 双频同发让手机捕获副频 | ⛔ |

## 5. 验证与变更日志

| 日期 | 项目 | 模式 | 结果 |
|---|---|---|---|
| 2026-11-29 | 进度总表信号分组与频点内联 | render_progress.py | ✅ 16 信号按 GPS → Galileo → BeiDou → GLONASS → QZSS 重排（B2I 回到 B1I/B2I/B3I 组，G2 紧随 G1）；信号列内联显示频点，移除独立频点列 |
| 2026-11-29 | M5-1 · Web 多 SDR 能力联动与磁盘回落告警 | web + Vitest | ✅ getDevices() + deviceCapabilities 校验 freq/fs/gain/channel，越界告警并阻止启动；面板显示当前/规划驱动；LaunchDock 显示 stream_storage=disk 风险；npm test 11 passed、build OK |
| 2026-11-29 | M4-1 · GNSS-SDR 动态批量验证 | 10 信号离线动态 IQ | ✅ 7/11 动态 PASS（GPS L1/L2C、GLO G1/G2、BDS B2I、GAL E1/E5B）；BDS B1I、GPS L5、GAL E5A、BDS B3I 保留 partial；门禁未放宽 |
| 2026-11-29 | 默认 TX 增益下调至 45 dB | backend/presets/docs | ✅ DEFAULT_DOC 与全部 SIGNAL_PROFILES 的 gain 由 85/89.75 统一为 45（40–50 区间）；scenes/文档同步；服务器持久化 defaults.json 也已改为 45；后端服务器 262 passed |
| 2026-11-29 | M3-5 · UB482 G1→G2 短间隙交接 | COM5 / 只读 OBSVMA | ✅ 主频 G1 4 历元 → gap 13.659 s → 副频 G2 7 星 / 16 历元（psr +19.4~23.4 Mm）；B1I→B3I 与 L1→L2C 主频未起，无效轮；全程无配置修改 |
| 2026-11-29 | M2-3 · 3×10 冷启动完成 | ttff_runner / 30 轮 | ✅ BDS 10/10（P50 61.2 s）、GAL 9/10（P50 89.6 s，run1 no_fix）、GLO 10/10（P50 58.8 s）；合计 29/30=96.7%，所有 Fix <120 s |
| 2026-11-29 | M2-4 · GPS 150 s 短采诊断 | 静态 150 s + logcat | ⛔ 12 星 eph/alm=true、C/N0 49.7，但 el=0/used=false/无 Fix；无 HAL 拒收日志，判定商业 HAL 限制，未改 LNAV |
| 2026-11-29 | M3-5 · UB482 主副频交接工具 | python + mock tests | ✅ 新增 ub482_handover.py（主频预热→stop→副频短间隙→只读 OBSVMA 解析/JSON），5 例 mock 单测；硬件执行待 TTFF 批跑结束 |
| 2026-11-29 | M2-3 · runner 单轮日志拉取优化 | python | ✅ 改为只 pull 本轮 tag 的 NDJSON，避免累积日志拖慢 USB；新增单测，python/tests 60 passed |
| 2026-11-29 | M2-3 · 冷启动批测（部分） | ttff_runner 30 轮 | BDS 10 轮 9 Fix（P50 56.8 s / Max 66.1），GAL 7 Fix（P50 106.8 s / Max 107.5）+1 no_fix +2 USB error；GLO 因 Mi 10 USB 掉线待续跑；resume 已支持重试 error 轮 |
| 2026-11-29 | M2-3 · 自动冷启动 runner + mock 单测 | python/ttff_runner.py | ✅ 自动 reboot→静态 loop 发射→GNSScope 采集→try/finally 停发→TTFF 评分；7 例 mock 单测，试点 BDS TTFF 45.9 s；3×10 批跑已启动 |
| 2026-11-29 | M2-4 · GPS LNAV 离线审计 | 只读 | ✅ SF1–SF3 字段与 IS-GPS-200 一致（δi 已修）；发现 page18/25 单星约 750 s 才出现一次，列为候选根因，待 150 s 短采 + logcat 验证 |
| 2026-11-29 | M2-3 · Mi 10 TTFF/hAcc 今日日志回放 | ttff_bench.py | ✅ BDS 33 s / hAcc P50 8.92 m；GAL 82 s / 5.46 m；GLO 59–61 s / 3.79 m（锚点 session_start，TTFF 为上限）；4×10 批量待执行 |
| 2026-11-29 | M3 · UB482 E1/QZSS/B3I 止损 | COM5 / 55–120 s 预热 | ⛔ E1 5.0M/20.46M、QZSS 2.5M/5.0M、B3I 20.46M 均 0 观测；需主副频交接工具或接收机对比，暂停盲调 |
| 2026-11-29 | M3-5 · UB482 GLONASS G1 预热后 3D Fix | COM5 / 10 Msps / 55 s 预热 | ✅ BESTPOSA=SOL_COMPUTED/SINGLE 8/8，55.75581491,37.61728554,113.84 m，GST RMS 3.54 m；确认此前 INSUFFICIENT_OBS/负伪距为锁定前瞬态，预热 55 s 后 OBSVMA psr 正常正值 |
| 2026-11-28 | M2-1 · GPS L1 950 s 复测（止损） | 2.5 Msps / loop=true / /dev/shm | ⛔ 12 星 C/N0 49.8 但 eph=0/el=0，930.5 s 无 Fix；GPS 长时尝试按 2 次止损结束，保留 GnssStatus/logcat，转查高通 HAL 导航解码 |
| 2026-11-28 | live 发射上限调整为 30 min（仅安全上限） | backend | ✅ LIVE_TX_CAP_S 8 h→30 min 仅用于防止遗留进程长时间发射；900 s 长稳验证不受影响，正常由 quick/stop 结束；17 项 live 单测通过 |
| 2026-11-28 | M2-1 · GLONASS G1 900 s 跨分块持续流 | 10 Msps / loop=true / /dev/shm | ✅ 849 历元 truth 匹配，末次水平 7.2 m / 3D 20.9 m / Δv +0.00 m/s；13 个 70 s 边界 ±10 s 均 20–21/21 Fix；underflows=0 |
| 2026-11-28 | M2-1 · Galileo E1 900 s 跨分块持续流 | 5.0 Msps / loop=true / /dev/shm | ✅ 811 历元 truth 匹配，末次水平 2.2 m / 3D 19.1 m / Δv +0.00 m/s；150/300/450/600/750/900 s 六个边界 ±10 s 均 20/20 Fix；underflows=0 |
| 2026-11-28 | M3-6 Step 1 · UB482 GLO G1 实时星历与观测 | COM5 只读 / 10 Msps 120 s | ✅ 基线 GLOEPHEMA=0；发射后 GLOEPHEMA=8、GLGSV 8 星、OBSVMA=8、C/N0 46.8，确认 live 解码与跟踪正常；但 psr=-40,614,994.595 m（负值）且 BESTPOSA=INSUFFICIENT_OBS，根因转向 GLONASS 伪距/时标链路 |
| 2026-11-28 | M2-1 · BeiDou B1I 900 s 跨分块持续流 | 4.092 Msps / loop=true / /dev/shm | ✅ 803 历元 truth 匹配，末次水平 4.8 m / 3D 18.1 m / Δv +0.00 m/s；180/360/540/720 s 边界 ±10 s 均 20/20 Fix；🟡 underflows=1（861.9 s，非边界）；手机重启后 USB 掉线，其余 3 信号待恢复 |
| 2026-11-28 | M2-2 · GLONASS G1 城市走停转弯 | 10 Msps / loop=true / /dev/shm | ✅ 8/8 FDMA used，361 历元 truth 匹配，末次水平 2.5 m / 3D 30.8 m / Δv +0.00 m/s；underflows=0，stream_storage=shm |
| 2026-11-28 | P0-0b · 流式真值边界加固 | backend + tests | ✅ chunk 边界 UTC 去重、缺失换行修复、同秒目录随机后缀、0.1 s 对齐 epsilon；新增 3 例，本地后端 200 / 服务器 246 passed |
| 2026-11-28 | M2-3 · TTFF/hAcc 基准脚本 | python + tests | ✅ 新增 python/ttff_bench.py（fix>=3 TTFF、30 s hAcc P50/P90/Max、JSON/CSV）；25 例单测，python/tests 46 passed；回放 11-27 日志：GPS 418 s / GAL 71 s / B1I 31 s / GLO 37–146 s |
| 2026-11-28 | P0-1 · GPS LNAV 历书 δi 编码修复 | core + tests | ✅ 定位 4 轮 Mi 10 GPS 冷启动无 Fix 根因：almanac_words 把完整 i0 写入 16-bit signed δi 导致环绕；改为 δi=i0-0.30 semicircles 并新增解包单测；cargo test 269 passed，待重建 gnss-sim 后 09:30Z 复测 |
| 2026-11-28 | Wave 3 · P0-0 控制面流式真值修复 | backend + tests | ✅ 多 chunk truth.csv 连续拼接（仅首块写表头，后续追加数据行，UTC/TOW 绝对时标连续）；✅ 非流式路线时长 ceil 到 0.1 s 并 extend_hold(+0.2 s) 杜绝 365.096 vs 365.1 报错；✅ /quick/status 与 run.json 暴露 stream_storage=shm|disk，磁盘回落写 generate.log [WARN]；新增 test_quick_stream_truth.py 13 例（本地 197 / 服务器 218 passed），doctor OK，NO_TX |
| 2026-11-28 | Wave 2 · /dev/shm 实测 & Mi 10 走停转弯 | M2-2 + M3-4/5/6 | ✅ M2-2 GAL E1 (3.8 m / 58 历元) 与 BDS B1I (11.5 m / 227 历元) 走停转弯 PASS；✅ 清理 /dev/shm 至 16G 后 GLO G1 (0–2 uf) 同期 Mi 10 8/8 3D Fix、UB482 刷新 6 条星历；✅ GAL E1 20.46M 刷新 PRN 26 星历；M3-6 实测 B2I/G2/E5b/L1→L2C 单发均 OBSVMA=0 |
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
