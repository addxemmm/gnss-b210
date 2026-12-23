# 构建部署、存储体系 v2 与 API 速查 (`OPS_STORAGE_API.md`)

**简体中文** · [English](OPS_STORAGE_API.en.md)

> 更新：2026-12-03（整合自原 `BUILD.md`、`DEPLOY.md`、`STORAGE.md`、`API.md`，纳入 Wave 12 在线调增益 `/quick/gain`、`/bench/preflight`、`/bench/truth` 与 `scripts/check_all.sh`）

---

## 1. 服务器部署与日常运维

- **本地工作区**：`C:\Onedrive\Workspace\addx\GNSS\gnss-b210`（仅用 `main` 分支，遵循 `.gitattributes` LF 换行）。
- **双远端同步**：
  - `origin`：GitHub 私有仓库（代码备份）
  - `deploy`：`ssh://gnss-b210/home/emba/workspace/gnss/repo/app.git`（`post-receive` 自动 checkout 至 `/home/emba/workspace/gnss/app`，该目录无 `.git`）

```powershell
# Windows 推送部署并在服务器构建重启（仅在确认改动无误后执行）
git push origin main
git push deploy main
ssh gnss-b210 "cd /home/emba/workspace/gnss/app && ./scripts/build.sh && ./scripts/gnssctl.sh restart && ./scripts/doctor.sh"
```

- **Windows 辅助脚本**：`.\scripts\connect.ps1`（打开 `http://192.168.100.247:8080`）、`.\scripts\remote-start.ps1`、`.\scripts\remote-stop.ps1`。
- **全栈一键门禁（M12-4）**：`./scripts/check_all.sh`（支持 `--skip-web` / `--quick`），在 Linux 与 Git Bash 下按序跑 Rust `fmt/clippy/test`、CTest、Backend `pytest`、Python `pytest`、`render_progress.py --check` 与 Web `vitest/build` 并汇总退出码。
- **UHD 实时线程调度服务权限与自动重启（Phase 1 加固）**：`deploy/systemd/gnss-web.service` 已配置 `LimitRTPRIO=99` 与 `AmbientCapabilities=CAP_SYS_NICE`，且 `deploy/install.sh` 已将 `enable --now` 改为 `systemctl enable` + `systemctl restart` 以免旧 PID 残留；同时 `gnss-tx` 默认走普通优先级，仅显式传 `--realtime` 时请求 `0.5F` RT（防止单线程 `99` 抢占 USB 传输）。
- **Python 环境差异**：服务器运行后端 pytest 需使用 `/home/emba/workspace/gnss/app/backend/.venv/bin/pytest -q`；Windows 本地可使用系统 Python 跑 `python -m pytest python/tests -q`。

---

## 2. 存储体系 v2 (`GNSS_ROOT = /home/emba/workspace/gnss`)

禁止再在代码或脚本中硬编码旧版 `data/`、`jobs/` 路径；统一由 `backend/app/paths.py` 解析：

```text
GNSS_ROOT/
├── config/      # defaults.json, signal_profiles.json, storage.json, ui.json（永不自动删）
├── inputs/      # 用户上传参考文件（永不自动删）
├── library/     # ephemeris/eph_<sha10>/, routes/, trajectories/, scenes/, motion/
├── runs/        # 每次运行独立自包含目录：j_<hex>/（job.json + inputs/ + out/）或 live_<UTC>/
├── tmp/         # 临时分片与编译目录（TTL 清理；/dev/shm/gnss_live_* 优先）
├── archive/     # 冷归档
├── logs/        # 包含 tx_audit.ndjson 审计日志
└── .storage-layout  # 内容 "2"
```

- 运维脚本：`./scripts/storage.sh status|migrate`、`./scripts/cleanup.sh`、`./scripts/disk-report.sh`。
- 正在 `queued`/`running` 的任务与活跃 `stream_dir`（包括裸 `job_id` 与 `/dev/shm` 分片目录）受 `cleanup._protected()` 保护，不会被误清理。

---

## 3. REST / WebSocket API 核心端点（Base: `/api/v1`）

### 3.1 健康、设备与时间
| 方法 | 路径 | 用途 |
|---|---|---|
| `GET` | `/health` | FPGA MD5、UHD 设备、USB 速率、时钟源、磁盘与活跃任务检查 |
| `GET` | `/devices` | **多 SDR 能力表**（`driver`、`implemented`、`freq_range_hz`、`max_rate_sps`、`shared_tx_lo`、`tx_channels` 等） |
| `POST` | `/devices/{id}/probe` | 重新探测硬件 |
| `GET` | `/time/scales?utc=...` | UTC 换算 GPS / Galileo GST / BDT 周和周内秒 |

### 3.2 一键任务台（`/quick/*`）与任务队列（`/jobs/*`）
| 方法 | 路径 | 用途 |
|---|---|---|
| `GET` | `/quick/status` | 当前生成/发射会话状态、硬件与门禁状态、`defaults`；持续流会话额外暴露 `stream_storage: "shm" \| "disk"`（磁盘回落可见）。2026-12-01 起增补 `shm_free_gb` 与活跃会话的 `underflows` / `tx_rate_msps`，2026-12-03 起增补 `source_stalls` / `gain_online`（仅读取 `tx.log` 末 40 行，O(1) 轻量；均为可选字段，零破坏现有契约） |
| `POST` | `/quick/start` | 启动静态或逐段路线模拟（支持单系统 16 信号、`Multi L1 (GPS+GAL)` / `Multi L1 (GPS+GAL+QZSS)` 及 `Multi Wideband (BDS+GPS+GAL)`、`loop=true` 持续分块流、`tx_channel=0\|1`、`outage_windows` 遮挡窗口、`climb_m` 三维爬坡、`with_gps`、`iono_model` / `tropo_model`（`M15-1`）及 `elev_cn0_model` / `mask_sectors` / `multipath` / `jammers`（`M15-2`/`M17-1`，Pydantic 422 校验）等）。**有活跃会话时默认 409**（`detail.reason="session_active"` 且带 `active_session{id,signal,state,started_at}`），仅 `force=true` 时接管 |
| `POST` | `/quick/stop` | 停止当前生成与 `gnss-tx` 发射，等待目录清理；可选 `?session_id=s_xxxxxx` 做归属校验，不匹配返回 409 `session_mismatch`（无参调用保持兼容） |
| `GET` | `/quick/log?lines=60` | 读取最新发射日志 |
| `POST` | `/quick/gain` | **在线调增益（M12-1）**：`{gain: 0..89.75, session_id?}`；校验归属（不匹配 409 `session_mismatch`），原子写控制文件、更新 `session.gain` 并写 `tx_audit.ndjson`；发射流不中断 |
| `GET` | `/bench/preflight` | **台架体检（M12-3 / Phase 1）**：FPGA MD5 / UHD / `usb3_5000m` / NO_TX / `/dev/shm` / 活跃会话；本地 COM5 与 ADB 标 `local_only` |
| `GET` | `/bench/truth/{kind}/{id}?points=200` | **真值轨迹抽样**：`kind ∈ run\|job`，`points ≤ 300`，严格 id 白名单 + 根目录逃逸校验，`job` 自动兼容 `truth.csv` 与 `out/truth.csv`，返回 `points/total_rows/sha256_16` |
| `GET` | `/bench/skyplot?kind=run\|job&id=...` | **星空图与频段视图（Phase 2）**：无参时优先读取当前活跃 `quick` 会话 `stream_dir` 或最新 `run` 的 `manifest.json`（含路径逃逸校验），返回 `satellites`（方位角/仰角/system/sv/cn0）、`rf_freq_hz`、`sample_rate_hz`、`atmosphere` |
| `GET` | `/bench/dual-rx` | **双机对比与三曲线（`M17-1`）**：读取存储目录 `runs/`、`reports/`、`out/` 下最新 `dual_rx_*.json`（含路径逃逸保护），返回 `summary`（UB482/Mi 10/`underflows`/`source_stalls`）与 `≤300` 点抽样 `tracks{truth,ub482,phone}`；无产物时返回 200 空态 |
| `POST` | `/tracks/import` | **轨迹导入（Wave 19）**：支持 GPX 1.1 / KML 2.2 / NMEA（`$G*GGA`/`$G*RMC`）自动识别（≤2 MB，超限 413、无效 422），返回 GeoJSON `LineString`、距离、起止点与高程范围 |
| `GET` | `/tracks/dual-rx.kml` | **Dual-RX KML 导出（Wave 19）**：读取最新 `dual_rx` 产物导出带配色样式（Truth 绿 / UB482 蓝 / Mi 10 琥珀）的 Google Earth `.kml`（无产物返回 404） |
| `GET/PUT` | `/quick/defaults` | 读写默认参数与 `signal_profiles` |
| `GET/POST` | `/jobs` & `/jobs/{id}/{start,stop,artifacts/{name}}` | 离线/手动队列任务管理（同样校验并透传 `Multi L1`、`Multi Wideband`、`climb_m`、`outage_windows`、`iono_model`/`tropo_model` 与 `M15-2` 物理损伤参数）与产物下载 (`rf.iq`, `truth.csv`, `rf.sigmf-meta`, `manifest.json`) |
| `WS` | `/ws/jobs/{id}` | 任务实时事件流 |

**持续流（`loop=true`）产物与落点审计**：
- 分块 IQ 只存在于 `/dev/shm/gnss_live_<UTC>/` 或 `tmp/gnss_live_<UTC>/`；结束后仅把 `truth.csv`、`tx.log`、`generate.log`、`manifest.json`、`rf.sigmf-meta` 复制到 `runs/live_<UTC>/` 并删除分块。
- `outage_windows` 跨块映射：`_clip_outage_windows(windows, chunk_offset_s, chunk_s)` 自动将场景级 `[start_s, end_s)` 遮挡窗口平移裁剪到各分块相对时间并下发 `--outage`。
- `truth.csv` 跨全部 chunk 连续拼接（首块写表头，后续块仅追加数据行，详见 [`SIGNAL_ENGINE_GUIDE.md`](SIGNAL_ENGINE_GUIDE.md) 第 4 章）；`manifest.json` / `rf.sigmf-meta` 为最后一块覆盖值。
- `run.json` 新增 `stream_storage` 字段，与 `/quick/status` 的 `stream_storage` 一致；若回落磁盘，`generate.log` 必含 `[WARN] /dev/shm free bytes insufficient; falling back to disk tmp/`。
- **高采样率/宽带分块与零欠载调优（2026-12-02 `M9-1b` 收口）**：`chunk_s = max(10, min(300, 3e9/(4*fs)))`；20.46/25 Msps 均约 30 s/块（~3 GB），`LIVE_MAX_AHEAD=3` 需要 `/dev/shm ≥13 GB`。现已落地：`send_frame_size=8192` **字节** + live `num_send_frames=4096`；`FollowDir` 独立预读线程 + 3 s 环形缓冲 + 预打开下一块 + 单一回收线程；chunk 池 **`posix_fallocate` 预分配 + `gnss-sim --reuse-out` 原地重写**（消费完的块由 `FollowDir` 移入 `free/` 复用）；TX 进程 `taskset` 绑 0–3 核、生成器绑 4–23 核（`GNSS_TX_CPUS` / `GNSS_SYNTH_CPUS` 覆盖）。实测 5 Msps 与 20.46 Msps（89.75 dB）均 `underflows=0`。
- **并发会话与链路模式（2026-12-02 `M11`）**：`defaults.LINK_MODES` 提供 `near_field` (`45 dB`) 与 `shield_box` (`85 dB` / B1I 900 s `89.75 dB`)；`/quick/start` 默认 409 + `force=true` 接管、`/quick/stop?session_id=` 归属校验已落地；台架体检用 `python/bench_preflight.py`（doctor/FPGA/UHD/NO_TX/shm/COM5/TCP:5001/ADB），箱内链路标定用 `python/box_link_cal.py`（默认 dry-run，`--execute --confirm-shielded-bench`，产物 `cal/box_link_<serial>.json` 不入库）。
- **在线调增益（2026-12-03 `M12-1`）**：live TX 会接收 `--control-file <stream>/control.txt`；`POST /quick/gain` 原子写 `gain=<dB>`，C++ 侧 `GainControl` 线程每 100 ms 读取并只更新原子量，UHD 送样循环在 `send()` 批次间应用。`/quick/status` 的新增字段：`underflows`、`source_stalls`、`tx_rate_msps`、`gain_online`。停发时删除控制文件。**不要手工编辑控制文件**（并发写会与后端原子写竞争），统一走 API。
- **`Multi Wideband (BDS+GPS+GAL)` 默认档对齐（2026-12-03 `M13-1`）**：`SIGNAL_PROFILES["Multi Wideband (BDS+GPS+GAL)"]` 默认参数由未摸底的 `25 Msps / 85 dB` 切换至已实测闭环的 `fs=20_460_000.0`、`mcr_hz=40_920_000`、`gain=89.75`；`/storage` 运行记录列表新增 `has_truth` 字段，支持普通任务与 `runs/live_*` 持续流轨迹预览。
- **`Galileo E1` 默认档调优（2026-12-02）**：`SIGNAL_PROFILES["Galileo E1"]` 默认从 `2.5 Msps / gal_max_sat=8` 提升至 `fs=5_000_000.0`（`mcr_hz=40_000_000`）与 `gal_max_sat=12`——既完整覆盖 `BOC(1,1)` ±2.046 MHz 主瓣，也为忽略 2019 年后新 PRN（如 `E16`/`E32`）的旧接收机（UB482 2019 固件）保留 ≥5 颗有效星余量；前端 `signalReadiness.ts` 同步将 `Galileo E1` 标为 `主真机已通`。

### 3.3 场景、路线、运动、星历与存储清理
- `/scenes/*`、`/routes/plan`（OSRM / 手动）、`/routes/*`
- `/motion-profiles/*`、`/motion/presets`（10 种内置运动体预设）
- `/ephemeris/*`（RINEX 上传/下载/激活，落 `library/ephemeris/`）
- `/storage/*`（查看各类别磁盘占用、更新 `storage.json`、触发安全清理）
- `/settings`、`/settings/ui`（时区等 UI 设置）
