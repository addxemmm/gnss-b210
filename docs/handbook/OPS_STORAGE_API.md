# 构建部署、存储体系 v2 与 API 速查 (`OPS_STORAGE_API.md`)

> 更新：2026-12-02（整合自原 `BUILD.md`、`DEPLOY.md`、`STORAGE.md`、`API.md`，纳入 `M9-1` / `M10` / `GAL E1` 新默认与 `M9-1b` UHD 帧修正说明）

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
- **Python 环境差异**：服务器运行后端 pytest 需使用 `/home/emba/workspace/gnss/app/backend/.venv/bin/pytest -q`；Windows 本地可使用系统 Python 跑 `python -m pytest python/tests -q` 与 `backend/tests/{test_cleanup,test_storage_layout,test_sdr}.py`。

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
| `GET` | `/quick/status` | 当前生成/发射会话状态、硬件与门禁状态、`defaults`；持续流会话额外暴露 `stream_storage: "shm" \| "disk"`（磁盘回落可见）。2026-12-01 起增补 `shm_free_gb` 与活跃会话的 `underflows` / `tx_rate_msps`（仅读取 `tx.log` 末 40 行，O(1) 轻量；均为可选字段，零破坏现有契约） |
| `POST` | `/quick/start` | 启动静态或逐段路线模拟（支持单系统 16 信号、`Multi L1 (GPS+GAL)` / `Multi L1 (GPS+GAL+QZSS)` 及 `Multi Wideband (BDS+GPS+GAL)`、`loop=true` 持续分块流、`tx_channel=0\|1`、`outage_windows` 遮挡窗口、`climb_m` 三维爬坡、`with_gps` 等） |
| `POST` | `/quick/stop` | 停止当前生成与 `gnss-tx` 发射，等待目录清理 |
| `GET` | `/quick/log?lines=60` | 读取最新发射日志 |
| `GET/PUT` | `/quick/defaults` | 读写默认参数与 `signal_profiles` |
| `GET/POST` | `/jobs` & `/jobs/{id}/{start,stop,artifacts/{name}}` | 离线/手动队列任务管理（同样透传 `Multi L1`、`Multi Wideband`、`climb_m` 与 `outage_windows`）与产物下载 (`rf.iq`, `truth.csv`, `rf.sigmf-meta`, `manifest.json`) |
| `WS` | `/ws/jobs/{id}` | 任务实时事件流 |

**持续流（`loop=true`）产物与落点审计**：
- 分块 IQ 只存在于 `/dev/shm/gnss_live_<UTC>/` 或 `tmp/gnss_live_<UTC>/`；结束后仅把 `truth.csv`、`tx.log`、`generate.log`、`manifest.json`、`rf.sigmf-meta` 复制到 `runs/live_<UTC>/` 并删除分块。
- `outage_windows` 跨块映射：`_clip_outage_windows(windows, chunk_offset_s, chunk_s)` 自动将场景级 `[start_s, end_s)` 遮挡窗口平移裁剪到各分块相对时间并下发 `--outage`。
- `truth.csv` 跨全部 chunk 连续拼接（首块写表头，后续块仅追加数据行，详见 [`SIGNAL_ENGINE_GUIDE.md`](SIGNAL_ENGINE_GUIDE.md) 第 4 章）；`manifest.json` / `rf.sigmf-meta` 为最后一块覆盖值。
- `run.json` 新增 `stream_storage` 字段，与 `/quick/status` 的 `stream_storage` 一致；若回落磁盘，`generate.log` 必含 `[WARN] /dev/shm free bytes insufficient; falling back to disk tmp/`。
- **高采样率/宽带分块与零欠载调优（2026-12-01 `M9-1` / 待 `M9-1b`）**：`chunk_s = max(10, min(300, 3e9/(4*fs)))`；20.46/25 Msps 均约 30 s/块（~3 GB），`LIVE_MAX_AHEAD=3` 需要 `/dev/shm ≥13 GB`。当前 `tx_engine.cpp:159` 实际设置了 `send_frame_size=2040 / num_send_frames=512`（⚠️ 复盘已确认 `2040` 在 UHD 中单位为字节而非样本，等效仅 ~506 样本，属 `M9-1b` 必改 Bug，目标改为 `8192` 字节 + `FollowDir` 独立读线程环形缓冲）；`gnss-synth` 对 `/dev/shm` 输出使用 `available-2`（上限 12）生成线程，离线最多 20，`GNSS_SYNTH_THREADS` 可覆盖；`backend/jobs.py` 同步传递上限。
- **并发会话与链路模式（2026-12-02）**：`defaults.LINK_MODES` 提供 `near_field` (`45 dB`) 与 `shield_box` (`85 dB` / B1I 900 s `89.75 dB`)；多 Agent 并发互斥 (`409 Conflict` unless `force=true`) 计划在 `M11` 落地。
- **`Galileo E1` 默认档调优（2026-12-02）**：`SIGNAL_PROFILES["Galileo E1"]` 默认从 `2.5 Msps / gal_max_sat=8` 提升至 `fs=5_000_000.0`（`mcr_hz=40_000_000`）与 `gal_max_sat=12`——既完整覆盖 `BOC(1,1)` ±2.046 MHz 主瓣，也为忽略 2019 年后新 PRN（如 `E16`/`E32`）的旧接收机（UB482 2019 固件）保留 ≥5 颗有效星余量；前端 `signalReadiness.ts` 同步将 `Galileo E1` 标为 `主真机已通`。

### 3.3 场景、路线、运动、星历与存储清理
- `/scenes/*`、`/routes/plan`（OSRM / 手动）、`/routes/*`
- `/motion-profiles/*`、`/motion/presets`（10 种内置运动体预设）
- `/ephemeris/*`（RINEX 上传/下载/激活，落 `library/ephemeris/`）
- `/storage/*`（查看各类别磁盘占用、更新 `storage.json`、触发安全清理）
- `/settings`、`/settings/ui`（时区等 UI 设置）
