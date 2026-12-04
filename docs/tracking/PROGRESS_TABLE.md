<!-- AUTO-GENERATED FROM docs/tracking/status.json BY python/render_progress.py. DO NOT EDIT DIRECTLY. -->

# GNSS-B210 开发 / 适配 / 验证进度总表

> 最后更新：`2026-12-04` · 基线提交：`02a3161` · 浏览器总表：[PROGRESS_TABLE.html](PROGRESS_TABLE.html) · 任务卡：[BACKLOG.md](BACKLOG.md)

## 1. 关键指标汇总

| 维度 | 已通过 / 总数 | 说明 |
|---|---:|---|
| 代码实现 | **16 / 16** | 全部单系统信号接入 CLI/API/Web |
| 自研自检 | **16 / 16** | 码、电文、BCH/LDPC/CRC、相关峰 |
| GNSS-SDR 静态 | **11 / 16** | 文件级 PASS（其余 5 个无接收链） |
| UB482 静态 | **4 / 16** | 已过：GPS L1 C/A · Galileo E1 · BeiDou B1I · GLONASS G1 C/A（COM5 在线排查 M3） |
| Mi 10 静态 | **4 / 16** | GPS L1 / Galileo E1 / BeiDou B1I / GLONASS G1 |
| Mi 10 动态 | **4 / 16** | 4 信号均已通过 600 s 路线验证 |

## 2. 当前下一步优先事项（Next Up）

- **[M17-UI · P1] Phase 2 · Web UI 专业仪器工作台大改版 & M15-1 大气参数透传**：深色/浅色双主题与等宽遥测字体、顶部硬件安全光带（USB3 5000M/FPGA/shm/急停）、Skyplot 星空图、RF 频带标尺、TruthSpark 升级、4 工作区导航 + 路由懒加载拆包，以及 /quick/start 透传 iono_model/tropo_model。
- **[M15-2 · P1] Wave 15 · M15-2 城市峡谷扇区遮蔽、2-Ray 多径与可控干扰注入（NO_TX）**：实现方位/仰角遮挡扇区、--elev-cn0-model、2-Ray 镜面多径与定时 CW/带限 J/S 干扰，完成后执行 M15-3 UB482 vs Mi 10 损伤对照。
- **[M16 · P1] Wave 16 · 小米 10 (GNSScope 1.3.0) + UB482 #OBSVMA/#BESTVELA 原始观测适配**：升级 GNSScope 1.3.0（CLEAR_AIDING + GnssMeasurement NDJSON），补齐 phone_sidecar --tag，新增 obs_quality.py 评定伪距/多普勒残差并打通全双机宽带 3D Fix 与牵引对照。
- **[M17 · P2] Wave 17 · Web 物理损伤控面、三曲线轨迹叠绘与 bench_suite.py 自动回归**：Web 控制台接入损伤参数与 Truth/UB482/Mi10 三曲线叠绘，新增自动化屏蔽箱批量回归测试套件。
- **[M6 · P4] 双 LO / 第二台 SDR / PocketSDR / UM980（远期硬件）**：QZSS/GAL 独立新硬件与 L1+L5/副频真双发需第二台 SDR 或新接收机；未购置前暂缓。

## 3. 16 信号三维验证矩阵（静 / 动）

图例：`✅` 通过 · `🟡` 部分通过/待测 · `🟡 单LO受限` 单台 B210 单 LO 发射限制 · `⛔` 阻塞/未通过 · `— 接收端不支持` 接收机硬件/授权/接收链不支持 · `— 发送端受限` 单 LO 无法协同发射

| # | 信号（频点） | 代码 | 自检 | GNSS-SDR (静/动) | UB482 (静/动) | Mi 10 (静/动) | 当前结论 / 下一步 |
|---:|---|---:|:---:|:---:|---|---|---|---|
| 1 | **GPS L1 C/A**<br>1575.42 MHz | ✅ | ✅ | ✅ PVT / ✅ 动态 1338 m / 末点 9.8 m | ✅ 5.2 m (8 星) / ✅ 走停 450 s P95 3.40 m；900 s 高速 18.1 km P95 1.53 m；遮挡 reacq 2.0 s；200 m 爬坡 Up P95 8.20–9.38 m | ✅ 3D Fix 3.8 m / ✅ 600 s · h 4.7 m | 端到端完成；UB482 COM5 3D 误差 5.2 m；Mi 10 历史 600 s 路线 PASS；2026-11-29 150 s 短采 12 星 eph/alm=true 但 el=0/无 Fix，判定商业 HAL 限制；下一步：GPS 保持历史 600 s 基线结项；不再长时发射/盲改 LNAV；后续如需 GPS 用外部接收机验证 |
| 2 | **GPS L1C**<br>1575.42 MHz | ✅ | ✅ | — 接收端不支持 无接收链 / — 接收端不支持 无接收链 | — 接收端不支持 无 L1C 授权 / — 接收端不支持 无 L1C 授权 | — 接收端不支持 手机不支持 / — 接收端不支持 手机不支持 | CNAV-2 / BCH / LDPC / TMBOC 自检 PASS；下一步：M6: 需 PocketSDR / UM980 |
| 3 | **GPS L2C**<br>1227.60 MHz | ✅ | ✅ | ✅ 26.9 m (6 星) / ✅ 平滑 15 m/s：1868 m / 末点 40.8 m | 🟡 单LO受限 单 LO 借 L1→L2C 交接 gain 85 0 观测 / — 发送端受限 单 B210 单 LO 无法同发 L1+L2C | — 接收端不支持 无 L2 频段 / — 接收端不支持 无 L2 频段 | GNSS-SDR 静/动 PASS (1868 m / 末点 40.8 m)；UB482 单发及 gain 85 L1→L2C 交接均 OBS=0（单 B210/UB482 已判不可用）；下一步：单 B210/UB482 副频已闭环判不可用；M6 双 LO 同发 L1+L2C |
| 4 | **GPS L5**<br>1176.45 MHz | ✅ | ✅ | ✅ 80.3 m (5 星) / 🟡 15 m/s FAIL；8 m/s validate PASS（末点 26.2 m，位移偏差 22 m） | — 接收端不支持 无 L5 硬件 / — 接收端不支持 无 L5 硬件 | 🟡 单LO受限 单发未捕获，缺 L1 辅助 / — 发送端受限 单 B210 单 LO 无法同发 L1+L5 | GNSS-SDR 静态 PASS + 8 m/s 动态 PASS (26.2 m)；15 m/s 保留 partial；Mi 10 需 L1+L5 双 SDR；下一步：M4-2: 1176.45 MHz 回环校准；L1+L5 留待第二台 SDR (M6) |
| 5 | **Galileo E1**<br>1575.42 MHz | ✅ | ✅ | ✅ PVT / ✅ 轨迹正确 | ✅ 北京 6 星 3D 3.3 m（5 Msps / gal_max_sat=12） / ✅ 北京 5 Msps / gal_max_sat=12 / route_hold 120 s：uf=0、matched 507、位移 1282.7 m、P95 2.44 m / 3D 21.92 m、速度 0.78 m/s；900 s 高速 22.2 km uf=0、matched 1025、P95 1.95 m / 3D 12.13 m、速度 0.32 m/s；210–230 s 遮挡位置全 PASS（reacq 29–44 s，I/NAV 30 s 下限） | ✅ 7/7 · 9.9 m · TTFF 89.6s / ✅ 600s 1.0m · 走停 3.8m · 900s 2.2m | GNSS-SDR / Mi 10 / UB482 三平台静+动+900 s+遮挡全 PASS；UB482 4/4 主星座静+动全满贯；下一步：全平台静/动/900 s/遮挡档案已齐套；M13-2 可选验证 E1-C π 相偏置离线 A/B |
| 6 | **Galileo E5a**<br>1176.45 MHz | ✅ | ✅ | ✅ 12.8 m (8 星) / ✅ 平滑 15 m/s：1843 m / 末点 22.2 m | — 接收端不支持 仅支持 E5b / — 接收端不支持 无 E5a 硬件 | 🟡 单LO受限 单发未捕获，缺 E1 辅助 / — 发送端受限 单 B210 单 LO 无法同发 E1+E5a | GNSS-SDR 静/动双 PASS (15 m/s 末点 22.2 m)；Mi 10 需 E1+E5a 双 SDR；下一步：M4-2: 1176.45 MHz 回环校准；E1+E5a 留待第二台 SDR (M6) |
| 7 | **Galileo E5b**<br>1207.14 MHz | ✅ | ✅ | ✅ 36.5 m (6 星) / ✅ 动态 1941 m / 末点 14.2 m | 🟡 单LO受限 单发 OBS=0 (5 uf)，需 E1 辅助 / 🟡 单LO受限 单 LO 受限，待静态突破 | — 接收端不支持 无 E5b / — 接收端不支持 无 E5b | GNSS-SDR 静/动双 PASS (末点 14.2 m)；UB482 单发 OBSVMA=0；下一步：M6-2: 双发 E1+E5b 验证 UB482 |
| 8 | **BeiDou B1I**<br>1561.098 MHz | ✅ | ✅ | ✅ PVT 22.2 m / ✅ 平滑 15 m/s：1232 m / 末点 78.4 m | ✅ 4.2 m (6 星) / ✅ 走停 450 s P95 6.31 m；900 s 高速 18.1 km（gain 89.75）P95 2.86 m；210–230 s 遮挡 reacq 2.0 s / P95 7.05 m | ✅ 10/10 · 9.9 m · TTFF 61.2s / ✅ 600s 9.3m · 走停 11.5m · 900s 4.8m | UB482 (静/动/900s/遮挡) + Mi 10 全场景 + GNSS-SDR 静/动全闭环 PASS；Mi 10 旁路确认遮挡轮 RF 45.3 dB-Hz；下一步：全支持平台静/动/900 s/遮挡及宽带 B1I+L1+E1 静+动均已闭环 |
| 9 | **BeiDou B1C**<br>1575.42 MHz | ✅ | ✅ | — 接收端不支持 无接收链 / — 接收端不支持 无接收链 | — 接收端不支持 无 B1C 授权 / — 接收端不支持 无 B1C 授权 | — 接收端不支持 证据不足 / — 接收端不支持 无接收链 | B-CNAV1 / LDPC / QMBOC 自检 PASS；下一步：M6: 需 PocketSDR / UM980 |
| 10 | **BeiDou B2a**<br>1176.45 MHz | ✅ | ✅ | — 接收端不支持 无接收链 / — 接收端不支持 无接收链 | — 接收端不支持 无 B2a 授权 / — 接收端不支持 无 B2a 授权 | 🟡 单LO受限 单发未捕获，缺 B1I 辅助 / — 发送端受限 单 B210 单 LO 无法同发 B1I+B2a | B-CNAV2 / GF(64) LDPC 自检 PASS；Mi 10 需双 SDR B1I+B2a；下一步：M6: PocketSDR / 双 SDR |
| 11 | **BeiDou B2b**<br>1207.14 MHz | ✅ | ✅ | — 接收端不支持 无接收链 / — 接收端不支持 无接收链 | — 接收端不支持 B2I ≠ B2b / — 接收端不支持 无 B2b | — 接收端不支持 手机不支持 / — 接收端不支持 手机不支持 | B-CNAV3 / GF(64) LDPC 自检 7/7 帧 PASS；下一步：M6: PocketSDR / UM980 |
| 12 | **BeiDou B2I**<br>1207.14 MHz | ✅ | ✅ | ✅ 66.7 m* (基带等效) / ✅ 动态 1266 m / 末点 51.4 m | 🟡 单LO受限 单发及 B1I→B2I 交接 gain 85 均 0 观测 / — 发送端受限 单 B210 单 LO 无法同发 B1I+B2I | — 接收端不支持 1207 未见 / — 接收端不支持 不支持 B2I | GNSS-SDR 基带等效静/动双 PASS (末点 51.4 m)；UB482 单发及 gain 85 B1I→B2I 交接 (20.7 s gap) 均 OBS=0；Mi 10 不支持；下一步：单 B210/UB482 副频已闭环判不可用；M6 双 LO 同发 B1I+B2I |
| 13 | **BeiDou B3I**<br>1268.52 MHz | ✅ | ✅ | ✅ 11.4 m (7 星) / 🟡 15 m/s 末点 784 m；8 m/s validate PASS（末点 21.6 m，偏差 13 m） | 🟡 单LO受限 禁 SIGNALGROUP；B1I→B3I 交接 0 观测 / — 发送端受限 单 B210 单 LO 无法同发 B1I+B3I | — 接收端不支持 手机不支持 / — 接收端不支持 手机不支持 | GNSS-SDR 静态 + 8 m/s 动态 PASS (21.6 m，15 m/s 滞后保留 partial)；UB482 禁 SIGNALGROUP 且 gain 85 B1I→B3I 交接 0 观测；下一步：单 B210/UB482 副频已闭环判不可用；M6 双 LO 同发 B1I+B3I |
| 14 | **GLONASS G1 C/A**<br>1602.0 MHz | ✅ | ✅ | ✅ 10.1 m (6 星) / ✅ 动态 1333 m / 末点 13.6 m | ✅ 8/8 SOL_COMPUTED · GST 3.54 m（预热 55 s） / ✅ 城市走停 480 s P95 6.16 m / uf=0；900 s 高速 900 历元/18.1 km/P95 6.67 m / 3D 10.31 m / 速度 0.14 m/s / uf=0（M9-1 收零完成） | ✅ 8/8 · TTFF 58.8s / ✅ 600 s 8.4 m · 走停 2.5 m · 900 s 7.2 m | Mi 10 全通过 + GNSS-SDR 静/动 PASS + UB482 静/走停/900 s 高速 (uf=0) 全闭环 PASS；下一步：全支持平台静/动/900 s 已闭环（GNAV 字 6–15 历书占位归 M13-2 可选评估） |
| 15 | **GLONASS G2 C/A**<br>1246.0 MHz | ✅ | ✅ | ✅ 25.9 m (7 星) / ✅ 动态 1337 m / 末点 4.9 m | 🟡 单LO受限 单发 0；G1→G2 交接 7 星 / 🟡 单LO受限 单 LO 受限，待静态方案 | — 接收端不支持 1246 未见 / — 接收端不支持 不支持 L2 | GNSS-SDR PASS；UB482 单发 G2 OBS=0，但 G1 预热后 13.7 s 间隙交接可出现 7 颗 G2 观测（16 历元）；下一步：M6-2 双 LO 同时 G1+G2；交接工具已证 G2 可伴随 |
| 16 | **QZSS L1 C/A**<br>1575.42 MHz | ✅ | ✅ | — 接收端不支持 无接收链 / — 接收端不支持 无接收链 | 🟡 单系统无独立 PVT；东京 Multi L1 合播静态 #OBSVMA PRN34/35/36=170/174/128 + PVT / 🟡 东京合播动态 PRN34/35/36=333/325/41，matched 327 / P95 1.85 m / 3D 19.22 m | ⛔ 单系统 eph=0 / ⛔ 单系统未适配 | 东京 Multi L1 (GPS+GAL+QZSS) 合播闭环：UB482 解出 PRN34/35/36 星历与观测并持续 PVT；Mi 10 静态旁路见 QZS 3 星；单系统两台硬件仍无独立定位；下一步：单系统归 M6；合播路线 M9-2a 已完成 |

## 4. 分阶段里程碑 (M1–M17)

| 里程碑 | 优先级 | 目标 | 验收标准 | 状态 |
|---|---|---|---|---|
| **M1** | P0 | 工程目录重构、参考清理与文档/进度 SSOT 化 | reference-icds 收纳 PDF、presets/{gnss-sdr,scenes} 分离、status.json→render_progress.py 校验零漂移、新文档/BACKLOG/AGENTS 落地 | ✅ |
| **M2** | P0 | Mi 10 优先：完成小米 10 支持的 4 信号全场景验收（900 s 持续流 / 高动态 / TTFF） | BDS/GAL/GLO 三信号在 600 s / 走停转弯 / 900 s / 3×10 TTFF 全场景 PASS；GPS L1 完成历史 600 s 基线并以商业 HAL 限制结项 | 🟡 |
| **M3** | P1 | UB482 串口诊断工具与多系统射频验证（L1 / B1I / E1 / G1 / QZSS / 副频） | M3-1/2/3 已 PASS（GPS L1 5.2 m、BDS B1I 4.2 m）；GLO G1 预热 55 s PASS（3.54 m）；G1→G2 交接带起 7 星 G2；SIGNALGROUP 永久禁用 | 🟡 |
| **M4** | P2 | GNSS-SDR 动态批量验证（11 信号）与 B210 TX→RX 传导回环校准 | 11 个 GNSS-SDR 静态 PASS 信号全部补齐动态轨迹 PASS；B210 全频段（含 1176.45 MHz）回环频偏/增益校准表生成 | 🟡 |
| **M5** | P3 | Web 控制台多 SDR 能力联动与第二个非 UHD 驱动实现 | 前端接入 /api/v1/devices 能力边界拦截；C++ SdrSink 新增一个实际驱动及单测 | ✅ |
| **M6** | P4 | 硬件扩展（未购置新硬件暂缓）：PocketSDR / UM980 & 双 LO 真双频同发 | L1C/B1C/B2a/B2b 独立接收端到端 PASS；真实 L1+L5 双频同发让手机捕获副频 | ⛔ |
| **M7** | P0 | 现有 3 设备深度演进：1575.42 同频多星座合播 / UB482 动态与交接 / 增益标定 | 单 B210 同频合播 GPS+GAL(+QZSS) 落地并过 GNSS-SDR/双机；UB482 完成主频动态与 B1I→B3I/L1→L2C 交接及 GPS+GAL 带 E1 实验 | ✅ |
| **M8** | P1 | 进阶仿真能力与双机对比报告：隧道遮挡重捕 / 宽带 B1I+L1+E1 合播 / 箱内标定 | gnss-sim 支持 --outage 隧道遮挡；dual_rx_report.py 产出 Mi 10 + UB482 双机对比报告；验证 B1I+L1+E1 宽带同发与链路标定工具 | ✅ |
| **M9** | P1 | Wave 7b–10 协议全闭环：零欠载调优 / GLO 900 s / 东京 QZSS 合播 / GAL E1 4/4 满贯 | M9-1 消除 5–20.46 Msps uf>0 并通过 GLO 900 s 与宽带真发；M9-2 完成东京 GPS+GAL+QZSS 合播；M9-3 完成 UB482 GAL E1 动态转正实现 4/4 主星座静+动全满贯 | ✅ |
| **M10** | P1 | Web 控制台界面美化、人机交互与全功能调优（场景模板 / 链路增益 / 实时遥测 / 地图轨迹回显） | M10-1 场景模板 + 链路增益模式 + climb_m + QZSS/25M 闭环；M10-2 /dev/shm + 实时 uf 遥测 + 日志抽屉 + 地图光标；M10-3 1080p 布局优化与 Console.tsx 拆解，Vitest/build 全绿 | ✅ |
| **M11** | P1 | Wave 10–11 生产加固：会话并发互斥 / 台架一键预检 / 北京 GAL 预设 / 箱内零拆线标定 (M4-2c) | backend /quick/start 409 会话锁 + python/bench_preflight.py 预检脚本 + Web 北京 GAL 模板与 409 处理 + python/box_link_cal.py 箱内多频标定 | ✅ |
| **M12** | P1 | Wave 12 产品化与极限验收收官：在线动态增益 / 宽带动态与 GAL 900 s / Web 台架体检与复盘 | M12-1 gnss-tx --control-file + /quick/gain + box_link_cal 单会话 85→50 dB 扫频；M12-2 宽带 20.46M 动态 uf=0 + GAL E1 遮挡/900s 满贯；M12-3 Web 台架体检徽标/实时增益/宽带预设/Runs 轨迹复盘；M12-4 scripts/check_all.sh 全栈门禁 | ✅ |
| **M13** | P1 | Wave 13 · 配置一致化与 Live 轨迹联动 / 算法 A/B 与 25 Msps 极限压测 / 宽带复合长稳 | M13-1 宽带默认档对齐 20.46M + Storage Live TruthSpark + telemetry 补齐；M13-2 E1-C π A/B + 25 Msps/MCR 50 摸底 + GNAV 历书评估；M13-3 宽带 20.46M 遮挡爬坡与 900 s 30 块复用长稳；M13-4 全仓配置/进度一致性门禁 | 🟡 |
| **M14** | P0 | Wave 14 · 合成引擎 2–3× 提速 / UHD RT 零欠载 / 25 Msps 突破 | M14-1 gnss-synth 30s 宽带 20.46M<=15s 且 25M<=20s；M14-2 gnss-tx RT 优先级与启动超时分离；M14-3 复测 20.46M 遮挡爬坡与 900s 30 块复用 uf=0 + 25M 240s+ uf=0 转正 | 🟡 |
| **M15** | P1 | Wave 15 · 物理层仿真深化（电离层/对流层 + 城市峡谷/2-Ray 多径/可控干扰） | M15-1 Klobuchar + Saastamoinen（GNSS-SDR 偏移收敛 <=10m）；M15-2 方位扇区遮挡/多径/定时 CW 与带限干扰；M15-3 UB482 vs Mi 10 屏蔽箱物理损伤对照基准 | 🟡 |
| **M16** | P1 | Wave 16 · Mi 10 GNSScope 1.3.0 + UB482 #OBSVMA/#BESTVELA 原始观测深度适配 | M16-1 GNSScope 1.3.0（CLEAR_AIDING + GnssMeasurement NDJSON）与 phone_sidecar --tag/180s 修复；M16-2 obs_quality.py 伪距<1m/多普勒<0.1m/s 残差评定；M16-3 全双机宽带 3D Fix 与安全位置牵引对照 | — |
| **M17** | P2 | Wave 17 · Web 物理损伤控面、双机三曲线对比面板与 bench_suite.py 自动回归 | M17-1 Console 损伤控面 + /bench/dual-rx + Truth/UB482/Mi10 三曲线叠绘；M17-2 bench_suite.py 无人值守屏蔽箱回归报告 | — |

## 5. 验证与变更日志

| 日期 | 项目 | 模式 | 结果 |
|---|---|---|---|
| 2026-12-04 | Wave 15 · M15-1 Klobuchar 电离层 + Saastamoinen 对流层物理模型实现与 GNSS-SDR A/B 收敛验证（herdr-omp-dispatch · t1j） | NO_TX 纯软件 + 服务器隔离离线 GNSS-SDR | ✅ 新增 atmo.rs、接入 plan.rs 码延/载波超前与 LNAV SF4 Page 18、CLI --iono/--tropo（默认 off 逐位等价）；Rust 300 passed（+19）；GNSS-SDR 120 s 4/4 PASS，末 10% 中位 3D GPS 10.59→1.57 m (-85.2%) / GAL 10.66→0.63 m (-94.1%)，并查明旧脚本 E −34.2 m 源自 INFO 日志 3 位经度截断 |
| 2026-12-04 | Wave 14 · M14-3 Round 2 RT 机制退化定位 & Phase 1 系统加固（herdr-omp-dispatch · t1g + t1k） | 授权屏蔽箱对比实测 + 纯软件 C++/Deploy/Preflight 加固 | 🟡 Round 2 验证启用 SCHED_FIFO(99) 会抢占同核 USB 线程致退化（14-3B uf 2→24 / 历元 785→38）触发 2 次止损收口；✅ 已改 gnss-tx --realtime 默认关闭、deploy/install.sh 改 restart、bench_preflight.py 增 usb3_5000m 硬阻断（CTest 4/4 / 0 警告，Python 121 passed） |
| 2026-12-04 | Wave 14 · M14-3 Round 1 屏蔽箱宽带复测与 25 Msps 转正（herdr-omp-dispatch · batch 20261204-120300-2ddb6a） | 授权屏蔽箱真发（20.46 Msps + 25 Msps · gain 89.75 dB） | 🟡 14-3C 25 Msps/MCR 50 MHz 突破 333.63 s uf=0/stalls=0（M14-1 2.6× + 3D 1.5 m + used=13 + Mi 10 used=6，OBSVMA_max=14）；14-3B 1005.97 s/36 块精度全 PASS（785 历元/P95 3.23 m）但 uf=2、14-3A uf=19；根因查明为 gnss-web.service LimitRTPRIO=0 阻塞 UHD RT 提权，已补 LimitRTPRIO=99 + CAP_SYS_NICE 待 sudo install.sh 后重跑 14-3A/3B |
| 2026-12-04 | Wave 14 · M14-2 C++ gnss-tx UHD RT 线程优先级与启动超时分离（omp 执行 + AGY 审查） | NO_TX 纯软件编译与单测 | ✅ 启用 uhd::set_thread_priority_safe(1.0F, true)，新增 is_startup_timeout_window / record_send_timeout 将 --start-delay+2s 内 startup_timeouts 与稳态 send_timeouts 分离统计并在摘要打印；新增 test_tx_stats.cpp，-Wall -Wextra 0 警告，CTest 4/4 PASS，test_quick_telemetry/gain 13 passed；RT 首行日志待 M14-3 真发复核 |
| 2026-12-04 | Wave 14 · M14-1 Rust gnss-synth 2.3–2.7× 提速与并行几何/直写（AGY 调度 + omp 执行） | NO_TX 纯软件 + 服务器离线回归 | ✅ ZIGNOR Ziggurat RNG + 1 ms f32 NCO/12 倍频 LUT + 持久线程池/pwrite + plan.rs 并行几何；30 s 宽带 20.46M 磁盘 9.30 s / shm 11.1 s（2.4–2.5×），25M 磁盘 10.68 s / shm 13.5 s（2.3–2.7×）；输出 SHA 逐字节等价、AGC 不变、clipped=0；GNSS-SDR 5/5 PASS，Rust 281 passed |
| 2026-12-04 | 发布 Wave 14–17 深化演进总计划与任务书（M14–M17 · AGY + omp + Mi 10 + UB482） | 规划 + 文档/SSOT + 预制简报 | ✅ 发布 WAVE14_17_ROADMAP.md（4 波次 11 张可执行卡片：M14 合成 2–3× 提速与 20.46M/25M 零欠载 → M15 大气/多径/干扰注入 → M16 Mi 10 GNSScope 1.3.0 + UB482 #OBSVMA 残差与全双机闭环 → M17 Web 损伤控面与自动回归）；✅ 同步 INDEX/BACKLOG/status.json/AGENTS 并预置 M14-1_brief.md 待确认起跑 |
| 2026-12-03 | Wave 13 · M13-4 全仓配置/进度一致性门禁与 Wave 13 收口（AGY 调度 + omp 执行） | NO_TX 纯软件 | ✅ 新增 test_repo_consistency.py（+8 校验 SSOT/场景预设/宽带 20.46M 三方对齐/INDEX 链接）；✅ check_all.sh 支持 --log 与跨平台 Python/fastapi 探活；✅ gnav.rs 新增字 6–15 nA=0/C=0 占位回归测试；✅ check_all 9/9 全绿（Rust 278 / Backend 257 / Python 120 / Web 60），M13 记为 partial 并转 Wave 14 长流优化 |
| 2026-12-03 | Wave 13 · M13-3 宽带 20.46 Msps 复合压力验收（3B PASS · 3A/3C PARTIAL，AGY 调度 + omp 执行） | 真发（20.46 Msps，授权屏蔽环境） | ✅ Test 3B 动态在线调增益 89.75→75→85 dB 全 PASS（uf=0/stalls=0/P95 2.83 m/3D 16.67 m/审计齐全）；🟡 Test 3A (uf=1/431 s) 与 Test 3C 33 块 shm 循环 (uf=5/961 s) 精度与块复用全过（3A P95 3.85/Up 18.70 m；3C matched 789/20.19 km/P95 6.18 m/3D 17.41 m/stalls=0），但 30 s 合成耗时 29.25–29.83 s 致长流 USB3/CPU 裕量不足，已止损并转 Wave 14 优化 |
| 2026-12-03 | Wave 13 · M13-2 Phase 2 屏蔽箱真发收口（25 Msps 摸底 + UB482 E1-C A/B，AGY 调度 + omp 执行） | 真发（25 / 5.0 Msps，授权屏蔽环境） | ✅ 25 Msps / MCR 50 MHz 硬件/shm 全通且 UB482 3D 5.45 m PASS，但 gnss-sim 合成 30.94 s/30 s 块（96.9% 实时），204 s uf=0、282 s uf=6/stalls=5 → 定论仅作短时实验档、维持 20.46M 为持续基线；✅ UB482 5.0M 纯 GAL 4 臂 C/N0 等价（π 48.5 vs 0.0 46.9–48.1），因 160 s 未出合法 PVT 且保护既有多轮基线，Wave 13 保留 E1-C 0.0 待 M6 |
| 2026-12-03 | Wave 13 · M13-2 Phase 1 离线实验与评估（E1-C π A/B + GNAV 历书，AGY 调度 + omp 执行） | NO_TX 纯离线 + 架构评估 | ✅ E1-C 0.0 vs π 离线 2.5/5.0/20.46M GNSS-SDR 6/6 PASS（RMS 差分 <0.1%，末 10% 3D 34.6–36.3 m，等价无回归，暂留 0.0 待 UB482 终决）；✅ GNAV 字 6–15 核对 ICD 5.1 为 nA=0/C=0 安全占位，Wave 13 不实现；Phase 2 (25 Msps/MCR 50 + UB482 A/B) 待用户授权真发 |
| 2026-12-03 | Wave 13 · M13-1 配置漂移收口与 Storage Live 轨迹预览（AGY 调度 + omp 执行） | NO_TX 纯软件 | ✅ defaults/presets/multiband_wideband 对齐至 20.46M/89.75 dB；cleanup 暴露 has_truth 且 bench/truth/job 兼容 out/truth.csv；抽取共享 TruthSpark.tsx 接入 Storage.tsx；telemetry.ts 补齐 sourceStalls/gainOnline 解析；Backend 257 / Web 60 / Python 112 / Rust 277 全绿 |
| 2026-12-03 | Wave 12 审校收口、全手册同步与 Wave 13 立项 | 审校 + 文档/SSOT + 门禁 | ✅ 核验 df5c26b 实测数据与 check_all.sh 9/9 全绿（NO_TX、FPGA MD5 f8a3511c...）；✅ 修复 status.json（M12 pass、gal_e1/glo_g1 状态、git_baseline）、BACKLOG、INDEX、README 与全部手册/SOP 漂移；✅ 发布 Wave 13 规划（M13-1~M13-4）与 Antigravity + oh-my-pi (omp) 双 Agent 协同工作流 |
| 2026-12-03 | Wave 12 · 在线调增益 + 宽带动态满贯 + 台架体检 API + 全栈门禁脚本 | 真发（5/20.46 Msps）+ 纯软件 | ✅ M12-1：SdrSink::set_tx_gain / --control-file（100 ms 监听、send 批次间应用）/ POST /quick/gain（原子写 + 审计 + 409 归属），4 频段 85→50 dB 单会话扫频 uf=0/stalls=0，真实门限 60 dB、C/N0 斜率 0.55–1.00 dB/dB；✅ M12-2：宽带 20.46M 北京动态 uf=0、matched 571、位移 1337.6 m、P95 4.00 / 3D 11.35 m、ephem GPS16+BDS10+GAL5；GAL 210–230 s 遮挡与 900 s 高速见 EVIDENCE；✅ M12-3：/bench/preflight、/bench/truth 抽样（≤300 点，防穿越）、Web 台架胶囊/在线增益/Runs 轨迹；✅ M12-4：scripts/check_all.sh（--skip-web / --quick） |
| 2026-12-02 | 进度表 rx vs tx 边界可视区分 + Wave 10–11 手册同步 + Wave 12 计划发布 | 文档 + SSOT 渲染 | ✅ PROGRESS_TABLE 新增「接收端不支持（灰虚线框）」与「发送端受限 / 单LO受限（紫框）」区分、星座彩色标签、顶部图例与 TX_LIMITED/RX_UNSUPPORTED 筛选，保持零横向滚动；✅ 同步 SDR_ABSTRACTION / SIGNAL_ENGINE_GUIDE / HARDWARE_AND_SAFETY 消除 M9-1b/M9-3/M11 漂移；✅ 结项 M8/M11 并立项 Wave 12（M12-1 在线调增益 → M12-2 宽带动态与 GAL 900 s → M12-3 Web 体检与轨迹复盘 → M12-4 check_all.sh） |
| 2026-12-02 | Wave 10–11 · M9-1b 零欠载 + M9-3 GAL 动态转正 + M11 运维加固 + M4-2c 箱内标定 | 真发（5/20.46 Msps）+ 纯软件 | ✅ M9-1b：send_frame_size 8192 字节 + FollowDir 异步环形缓冲 + tmpfs 页复用 + CPU 隔离 + 4096 帧缓冲；5 Msps 动态 uf=0（matched 429 / P95 2.75 m），20.46 Msps 宽带 uf=0（UB482 used=23 / HDOP 0.7 / ephem GPS12+BDS11+GAL6，Mi 10 C/N0 45.4）；✅ M9-3：北京 GAL E1-only 动态 uf=0、matched 507、位移 1282.7 m、P95 2.44 / 3D 21.92 m、速度 0.78 m/s → UB482 4/4 主星座静+动全满贯；✅ M11：/quick/start 409 + force 接管、/quick/stop?session_id= 归属校验、bench_preflight.py、Web「北京·Galileo E1」模板与 409 接管确认；✅ M4-2c：box_link_cal.py 箱内零拆线链路标定与建档 |
| 2026-12-02 | Wave 9 后全面复盘、技术手册修编与 Wave 10–11 计划发布 | 代码审计 + 全手册同步 + 计划书 | ✅ 定位 5/20.46 Msps 欠载直接代码根因：tx_engine.cpp:159 将 send_frame_size 设为 2040（UHD 单位为字节非样本，等效仅 ~506 样本，缩水 4×）且 FollowDir 在 TX 线程同步调 stat()/pthread_create/endl；另测算 28 通道宽带稀释 ~4.5 dB 需 gain=89.75 dB；✅ 同步全部 5 本手册/SOP/status.json/BACKLOG，发布 M9-1b → M9-3 → M11 → M4-2c 任务书与 3 份 Agent 提示词 |
| 2026-12-02 | UB482 纯 Galileo E1 独立定位根因定位与实测闭环 | defaults + web + 真发（5.0 Msps / gal_max_sat=12） | ✅ 推翻 Wave 8 不可定位误判：确认 m9_2b_gal_5m 4 星伪距残差离散度仅 0.317 m，根因为 UB482 PVT ≥5 星门禁 + 2019 固件 R3.00Build20655 忽略 E16/E32 + 默认 2.5 Msps 截断 BOC(1,1) 且 gal_max_sat=8 余量不足；✅ defaults.py 调为 5.0 Msps / gal_max_sat=12，signalReadiness.ts 升为「主真机已通」；✅ 北京静态 6 星（3D 3.3 m / 183 历元 / uf=0）PASS，动态 7 星 1019.5 m P50 0.97 m / 3D P95 23.22 m / 速度 RMSE 0.176 m/s（uf=0，收敛后 389 历元 P95 1.31 m；首 25 历元 5 星 HDOP 7.8 致全段 P95_h 23.06 m，第二轮 w105 TCP 复现后按 2 次止损收口并定级 partial） |
| 2026-12-02 | Wave 8 · M9-2 东京 QZSS 合播闭环 + GAL-only 终判 + 高程基准修复 | 真发（5.0/20.46 Msps）+ 离线评分 | ✅ 东京 Multi L1 (GPS+GAL+QZSS) 静态 PASS（matched 174、P95 h 7.00/3D 14.01 m、QZSS PRN34/35/36 观测 170/174/128）；动态 PASS（used 13、ephem GPS8+GAL3+QZS3、matched 327、P95 1.85/3D 19.22 m），dual_rx_report Overall PASS；✅ GAL-only 终判：5 Msps 跟踪 4 星但 soln=0、20.46 Msps OBSVMA=0 → 需 GPS 合播带起；🔧 receiver_probe 增加 GGA geoid separation 换算（东京 36.83 m），修复 3D 门禁假差，Python 93 单测；🟡 5 Msps 静态/动态 uf=2/1、GAL 5M uf=3、20.46M uf=16，归 M9-1；⏸ M4-2b 仅 dry-run（用户确认箱内不接 TX0→RX0 回环） |
| 2026-12-01 | Wave 7b · M8-3c 三链闭环 + M9-1 GLO 900 s uf=0 | Rust retime + GNSS-SDR + 真发 | ✅ 每系统 `retimed_per_system` 修复，离线 B1I/GPS/GAL 3D 12.6/9.4/11.2 m 3/3 PASS；✅ GLO G1 900 s（10 Msps）`uf=0`、900 历元、P95 6.67 m/3D 10.31 m/速度 0.14 m/s；🟡 宽带 20.46 Msps 三轮 `uf=15/44/8`，Mi 10 旁路见 BDS+GPS+GAL，但 UB482 仍无 PVT，按止损保留 |
| 2026-12-01 | M10-1/2/3 · 任务台场景模板、实时遥测与页面拆解 | web + backend + pytest/Vitest | ✅ 8 个一键场景（内罗毕走停/北京 B1I/东京 QZSS/莫斯科 GLO/900s 高速/遮挡 210:230/200m 爬坡/宽带 B1I+L1+E1）；localStorage 链路模式（屏蔽箱 85/89.75 ↔ 近场 45）切换信号不再回落；climb_m 透传与距离/耗时/高程摘要；QZSS 健康位放宽 + 东京坐标；25 Msps 默认档与宽带 /dev/shm≥13 GB 校验；/quick/status 增补 shm_free_gb、underflows、tx_rate_msps（+5 pytest）；顶栏 shm 胶囊、LaunchDock UF、LiveLogDrawer、地图运动光标；Console 1241→388 行；Vitest 53 passed + build OK |
| 2026-12-01 | M8-3b 深度复盘（--retime 冲突定位）与全协议闭环+UI调优总计划 | 只读诊断 + 文档/任务书 | ✅ 精确定位 GPS 4.9–7.3 km / GAL 0 PVT 根因：`main.rs:403` 与 `rinex.rs:268` 对宽带全文件共用 `8 s @ BDT`（`8k+14` 永不整除 GPS `16 s` 与 GAL `60 s`，分别引入 2 s≈7.7 km 与 ≤30 s≈100 km 量化差；非 240 s 倍数 `Multi L1` 亦受影响）；✅ 发布 `M8-3c → M9-1 → M9-2 → M4-2b → M10` 全技术清单与多 Agent 提示词 |
| 2026-12-01 | M8-3b · 宽带频偏规划修复 + 三链离线（部分） | Rust 修复/单测 + GNSS-SDR | ✅ 根因修复：宽带通道改为 `replan_with_baseband_offset()` 重跑每毫秒规划，`MsStep.dphase` 真实包含 ±7.161 MHz；SIGMF/meta 改为 `BDS+GPS+Galileo` / `B1I+L1 C/A+E1`；新增 dphase / 短 IQ 相关峰 / meta 3 项确定性单测；✅ BDS_B1I 复混频 10.23/4.092 Msps 均 PASS（8 星、3D 11.6/11.7 m）；⛔ GPS_L1CA（4.092：3D 7276.9 m；10.23：4878.3 m）与 GAL_E1（0 PVT）仍未闭环，按止损未开真发 |
| 2026-11-30 | Wave 6 复盘、文档同步与 M8-3 宽带根因定位 | 只读审校 + 文档/计划 | ✅ 定位 M8-3 零捕获根因：`crates/gnss-synth/src/lib.rs:641` 在 `plan_channel()` 之后赋值 `baseband_offset_hz`，导致 22 星均按 0 Hz (1568.259 MHz) 合成（FFT 旁瓣来自 GAL CBOC(6,1)），且 `lib.rs:678` 误标 meta；✅ 重写 BACKLOG/status/手册同步 Wave 6 结论并立项 Wave 7（M8-3b → M9-1 → M9-2 → M4-2b） |
| 2026-11-30 | Wave 6 · UB482 收口：遮挡/900s/爬坡/副频 | 真发 + truth 评分 | ✅ B1I 与 Multi L1 隧道 210–230 s：丢锁 21 历元、reacq 2.0 s（P95 7.05/1.78 m）；✅ 爬坡 200 m @30/50 m/s：Up P95 9.38/8.20 m、速度 RMSE 0.17/0.33 m/s、uf=0；🟡 GLO 900 s 位置 PASS（790 历元/P95 2.96 m）但 uf=4；⛔ B3I/B2I/L2C 副频仍 0 观测；⛔ Nairobi QZSS 无健康星，合播仅 10 s 定位 |
| 2026-11-30 | M8-3 · 单 B210 宽带 B1I+GPS+GAL 合播（代码/离线） | Rust + backend + 25/20.46 Msps | ✅ gnss-sim `--wideband-b1i-l1`：1568.259 MHz 中心、±7.161 MHz 双群、120 s 22 星、clipped 0、双峰裕度 17.5 dB；backend 新增 `Multi Wideband (BDS+GPS+GAL)`（25 Msps/MCR 50）；🟡 真机 25 Msps uf=8、20.46 Msps uf=3，UB482/Mi 10 均未锁定，按止损保留 |
| 2026-11-30 | 工具 · 串口分块 / 旁路 / 爬坡 / 增益预设 | python + web + backend | ✅ `--serial-chunk-s`、`phone_sidecar.py`、`--climb-m` 平滑三维爬升、RfTunePanel 45/85/89.75 dB 预设、handover `--gain`、truth `p95_up_m`/速度滞后诊断；Python 91 / Web 19 / Rust 273 / Backend 317 全绿 |
| 2026-11-30 | Wave 5 · UB482 动态真机验收（M7-2 / M8-2） | 45→89.75 dB 增益扫频 + 城市/高速/合播/遮挡 | ✅ GPS/B1I/GLO 城市动态 3/3 PASS（P95 3.40/6.31/6.16 m，3D P95 14.98/7.44/7.21 m，速度 RMSE 0.85/0.72/0.84 m/s，位移 1243 m）；✅ 900 s 高速 GPS 18.1 km（P95 1.53 m）+ B1I 18.1 km（gain 89.75，P95 2.86 m），全部 uf=0；✅ Multi L1 合播 UB482 used=15/GAL GAGSV 3 星/缓存 GALEPHEMA=4（P95 2.27 m、3D 4.97 m）；✅ GPS 遮挡 210–230 s 丢锁 21 历元、reacq 2.0 s、post P95 2.20 m；⚠️ 45–80 dB 零观测，稳定增益须 85 dB（B1I 长跑 89.75 dB） |
| 2026-11-30 | UB482 动态真值/回放/遮挡评分工具 | python + pytest | ✅ receiver_probe.py ub482 新增 GGA+RMC 逐历元融合（RMC 日期锚定/跨日）、--truth/--replay/--min-displacement-m/--min-matched/--expect-outage，输出 P50/P95/3D/位移/速度 RMSE/reacq_s；dual_rx_report.py 优先读取 ub482.truth 动态指标；新增 7 例离线/回放/遮挡单测（python 78 passed） |
| 2026-11-30 | UI · 任务台信号真值联动与定向切换 | web + Vitest | ✅ 新增 lib/signalScope.ts：状态栏/信号卡/发射坞一律以 QuickSession.signal+mode 为准，修复「实际发 BeiDou B1I、全屏仍显示 GPS L1 C/A」；running 时按 session.id 同步一次选择器，星座瓦片叠加绿色「发射中」标记，信号下拉严格只列当前星座的信号（可搜索），会话结束后显示「最近任务」并可一键载入；npm test 19 passed + build OK |
| 2026-11-30 | Track A (M7-1 / M8-1 / M4-2a) 全栈交付与离线实测 | NO_TX 全栈 + GNSS-SDR | ✅ M7-1（1575.42 MHz GPS+GAL 双链 PASS：3714 PVT/33.5 m & 3708 PVT/30.7 m，clipped=0）；✅ M8-1（--outage 90:105 停滞期 0 定位、出窗口重捕 4732 历元/31.4 m + dual_rx_report.py）；✅ M4-2a（loopback_cal.py 硬件衰减确认锁 + 纯 Python FFT/ppm）；Rust 272 / Backend 289 / Python 71 / Web 14 全绿 |
| 2026-11-29 | M4-1b · 平滑轨迹重跑 5 信号 | GNSS-SDR 离线动态 | ✅ BDS B1I（1232 m / 78.4 m）、GAL E5A（1843 / 22.2）、GPS L2C（1868 / 40.8）PASS；GPS L5/BDS B3I 15 m/s 仍 FAIL，8 m/s 对比末点 26.2/21.6 m、偏差 <25 m；严格 15 m/s 9/11，未放宽门禁 |
| 2026-11-29 | M5-2 · HackrfSink 条件编译 | C++ / CMake / CTest | ✅ sc16→sc8 纯函数 + 5 边界断言；HackrfSink 仅在 GNSS_TX_ENABLE_HACKRF=ON 且有 libhackrf 时编译；默认 UHD 构建与 --driver uhd 零回归；无库时 --driver hackrf 明确提示 |
| 2026-11-29 | M3-5 Part B · Galileo/QZSS 离线 ICD 审计 | 只读 | ✅ CBOC E1B/E1C 符号、CS25/100 ms、I/NAV 同步/奇偶页/SISA/DVS/HS、QZSS PRN/健康字均无明确违规；未改编码 |
| 2026-11-29 | M4-1 / M3-5 / M5-1 审校与缺陷修复 | python + web + bash | ✅ 修复 dynamic_trajectory.py 15G 阶跃速度与急转弯（改平滑余弦加减速+弯道+收尾停稳）；修复 validate_dynamic_batch.sh 用起点→末点位移校验消除 First-fix 离群误算；ub482_handover.py 新增 primary_no_obs 熔断；Web LaunchDock 补全越界禁用与 SHM tmpfs 徽标；python 66 passed / web 11 passed + build OK |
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
