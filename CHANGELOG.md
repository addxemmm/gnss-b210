# 变更日志

**简体中文** · [English](CHANGELOG.en.md)

本项目按开发与验证波次（Wave）记录主要里程碑。完整原始实测数据见 [`docs/testing/EVIDENCE_LOG.md`](docs/testing/EVIDENCE_LOG.md)，实时任务状态见 [`docs/tracking/PROGRESS_TABLE.md`](docs/tracking/PROGRESS_TABLE.md)。

## 2026-12-23 · 开源发布与中英双语文档体系

- **双语文档（中/英独立文件）**：新增/重写 `README.md` + `README.en.md`、`docs/USAGE.md` + `docs/USAGE.en.md`、`docs/INDEX.md` + `docs/INDEX.en.md`，并为 `ARCHITECTURE`、`SIGNAL_ENGINE_GUIDE`、`SDR_ABSTRACTION`、`HARDWARE_AND_SAFETY`、`OPS_STORAGE_API`、`VALIDATION_SOP` 补齐完整英文版与顶部双向语言切换链接。
- **GitHub 开源工程配套**：新增 MIT `LICENSE`、`CONTRIBUTING.{md,en.md}`、`SECURITY.{md,en.md}`、`CHANGELOG.{md,en.md}`、`.github/ISSUE_TEMPLATE/`、`.github/PULL_REQUEST_TEMPLATE.md` 与 `.github/workflows/ci.yml`。
- **Wave 20 实测归档**：将 `M15-3A/B/C` 与 `W20-4 --spoof-ramp` 屏蔽箱实测数据同步写入 `EVIDENCE_LOG.md`、`BACKLOG.md`、`status.json` 及自动生成的 `PROGRESS_TABLE.{html,md}`。

## 2026-12-18 · Wave 18–20（重构瘦身、功能跃迁与屏蔽箱基准）

- **Wave 20（`M15-3A/B/C` + `W20-4`，PARTIAL）**：4 轮授权屏蔽箱实测全部 `uf=0 / stalls=0 / NO_TX`；UB482 定量数据完整 PASS（大气 A/B 伪距 `0.236 → 0.154 m`；城市峡谷滚降 `-2.66 dB`；两级干扰 `+12/+22 dB` 全程 192/192 不断锁；`C² --spoof-ramp 75:45:120:0:0` 平滑牵引至 `+121.98 m`、峰值速度 `4.999 m/s`、`#BESTVELA 0.010 m/s`）。Mi 10 (`GNSScope 1.3.1`) 单文件 `adb pull` `0.066 s`，但全 4 轮无 Fix / 0 `measurement` 历元待排查。
- **Wave 19（功能丰富度跃迁）**：
  - Rust 新增 `--multipath-sv`（逐星/仰角多径）、`--horizon-profile`（360° 天际线插值）与 `--spoof-ramp`（五次多项式 `C²` 平滑牵引，GNSS-SDR `+100.95 m` 不断锁）；
  - Python/Backend 新增 `track_io.py`、`scenario_dsl.py`、`POST /api/v1/tracks/import`（GPX/KML/NMEA）与 `GET /api/v1/tracks/dual-rx.kml`；
  - Web 新增离线轨迹导入、损伤一键预设、Dual-RX 对比表与 KML 导出；
  - 配套 `gnsscope 1.3.1` 拆出 `GnssSessionLogger` / `GnssMeasurementFormatter` / `GnssIntentController`。
- **Wave 18（模块化瘦身与 `M16-3` 复算）**：移除 `echarts` 改为原生 SVG `SpeedChart`（Web 产物体积 `-38%`）；拆分 `plan.rs`/`lib.rs`（SHA-256 逐位一致，`293.4 Msps`）、`quick.py`（5 子模块，ruff 0 警告）、`api.ts` 与 `Jobs.tsx`；修复 `obs_quality.py` RINEX 3.05 定列/星钟+ISB 与衍生 `L2P` 抑制（`M16-3A` 伪距 `0.310 m`、`M16-3B` `0.284 m`）；上传 `dual_rx_latest.json` 点亮 `/bench/dual-rx`；`phone_sidecar.py` 升级单文件按需拉取（`<1 s`）。

## 2026-12-04 · Wave 14–17（合成提速、物理损伤与仪器台改版）

- **Wave 17（`M17-1 / M17-2`）**：后端透传 `M15-2` 损伤参数（422 校验）并新增 `GET /api/v1/bench/dual-rx`；前端上线折叠 `ImpairmentsPanel`、三曲线 `TruthSpark` 叠绘与 Storage Dual-RX 卡片；新增无人值守回归套件 `python/bench_suite.py`。
- **Wave 16（`M16-1 / M16-2 / M16-3`）**：配套 `GNSScope 1.3.0` 增加 `CLEAR_AIDING` 与 `GnssMeasurementsEvent`/AGC 采集（`M16-3A` 宽带 Mi 10 冷启动 `36.3 s` 3D Fix、`131` 测量历元、`agc=-15.77 dB`）；新增 `python/obs_quality.py` 与 `receiver_probe.py --bestvel`。
- **Wave 15（`M15-1 / M15-2`）**：新增 `atmo.rs`（Klobuchar + Saastamoinen，GNSS-SDR 末 10% 3D 收敛至 `1.57 m` / `0.63 m`）与 `impairments.rs`（仰角衰落、扇区遮蔽、2-Ray 多径与定时 CW/带限干扰，默认全 `off` 逐位一致）。
- **Wave 14（`M14-1 / M14-2 / M14-3`）**：`gnss-synth` 引入 `ZIGNOR` RNG、`f32` NCO/LUT、并行几何与 `pwrite` 直写，提速 **2.3–2.7×**（`25 Msps / MCR 50 MHz` `333.6 s uf=0` 突破）；`gnss-tx` 分离 `startup_timeouts` 与稳态 `send_timeouts`，并针对实测退化将 `--realtime` 设为默认关闭；`bench_preflight.py` 新增 `usb3_5000m` 硬阻断；Web 完成深/浅双主题、硬件安全光带、`SkyplotCard` 与拆包优化（`index.js` `2.62 MB → ~118 kB`）。

## 2026-12-03 · Wave 12–13（在线调增益、宽带动态与全栈门禁）

- **Wave 13（`M13-1 ~ M13-4`）**：宽带默认档对齐 `20.46 Msps / 89.75 dB`；新增 `python/tests/test_repo_consistency.py` 锁定 SSOT/场景预设/INDEX 链接一致性；完成 `E1-C π` 离线 A/B 与 `GNAV` 字 6–15 占位回归测试。
- **Wave 12（`M12-1 ~ M12-4`）**：C++ `SdrSink::set_tx_gain()` + `--control-file` 与 `POST /api/v1/quick/gain` 实现不断流在线调增益（4 频段 `85→50 dB` 单会话扫频 `uf=0`）；宽带 `20.46 Msps` 动态与 `Galileo E1` `900 s` 高速双双 `uf=0` PASS；上线 `/bench/preflight`、`/bench/truth` 与 `./scripts/check_all.sh`。

## 2026-11-26 – 2026-12-02 · Wave 1–11（16 信号引擎、零欠载流式与 UB482 4/4 满贯）

- **Wave 9–11（`M9 / M10 / M11`）**：修复 `send_frame_size` 字节单位 Bug（`8192 B`）+ `FollowDir` 3 s 环形缓冲 + `tmpfs` `fallocate` 页复用 + CPU 核隔离，实现 `5 Msps` 与 `20.46 Msps` 宽带 `uf=0`；东京 `Multi L1 (GPS+GAL+QZSS)` 静/动 PASS；北京 `Galileo E1` 动态转正实现 **UB482 4/4 主星座静+动全满贯**；控制台引入场景模板、链路模式与实时遥测；后端增加 409 会话锁、`bench_preflight.py` 与 `box_link_cal.py`。
- **Wave 1–8（`M1 ~ M8`）**：完成 5 星座 16 信号 Clean-Room 实现与自检、Storage v2、SSOT `status.json` 进度渲染器、GPS LNAV 历书 `δi` 修复、Mi 10 3×10 TTFF 冷启动（`29/30=96.7%`）、`HackrfSink` 条件编译、`Multi L1` 同频合路、`--outage` 隧道遮挡重捕与 `dual_rx_report.py`。
