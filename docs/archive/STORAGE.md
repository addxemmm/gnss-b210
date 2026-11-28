# 存储体系（Storage Layout）

> 目标：把「配置、输入、共享素材、运行结果、临时数据、归档」分开，每个运行目录
> 自包含、可整体搬走；清理按数据类别执行，不会误删输入，也不会因为删了库文件
> 让历史任务无法复现。

## 1. 目录布局（v2）

```
GNSS_ROOT/
├── config/                     # 小、重要、要备份
│   ├── defaults.json
│   ├── signal_profiles.json
│   ├── storage.json            # 保留策略本体
│   └── ui.json
├── inputs/                     # 用户提供、不可再生（上传 IQ、参考文件）
├── library/                    # 共享素材
│   ├── ephemeris/eph_<sha10>/  # 星历，可重新下载
│   ├── routes/
│   ├── trajectories/
│   ├── scenes/
│   └── motion/
├── runs/                       # 每次运行一个自包含目录
│   ├── j_<hex>/                # 普通生成任务
│   └── live_<UTC戳>/           # 持续发射会话
├── tmp/                        # 一次性 scratch，统一 TTL
├── archive/                    # 冷数据（可指向另一块盘/网络盘）
├── logs/  cal/  fpga/          # 运维数据
└── .storage-layout             # 布局标记（内容：2）
```

### 运行目录（自包含）

```
runs/j_1a2b3c4d5e/
├── job.json        # schema=2, 参数、状态、inputs[]、outputs[]
├── inputs/         # 本次实际使用的星历/轨迹副本
│   ├── ephemeris.rnx
│   └── trajectory.csv
├── out/            # rf.iq, truth.csv, rf.sigmf-meta, manifest.json
├── run.log
├── events.ndjson
└── tx.log
```

`job.json` 里的输入路径是**相对路径**，所以 `runs/<id>/` 可以整个 `mv` /
`rsync` / 打包归档，之后再放回去仍然可用。

```json
{
  "schema": 2,
  "kind": "job",
  "id": "j_1a2b3c4d5e",
  "state": "finished",
  "params": { "signal": "GPS L1 C/A", "duration_s": 90, "fs": 2500000 },
  "inputs": [
    {"role": "ephemeris", "source": "/…/library/ephemeris/eph_x/nav.rnx",
     "path": "inputs/ephemeris.rnx", "bytes": 108632, "sha256": "…"}
  ],
  "outputs": [{"name": "rf.iq", "bytes": 900000000}]
}
```

持续发射会话结束后只保留小文件（truth/tx.log/generate.log/manifest + `run.json`），
分片在会话结束时删除；`tmp/` 或 `/dev/shm` 里残留的分片由 sweep 兜底。

## 2. 数据分类与生命周期

| 类别 | 路径 | 可再生 | 默认保留 | 自动清理 |
|---|---|---|---|---|
| 配置 | `config/` | 否 | 永久 | 否 |
| 用户输入 | `inputs/` | 否 | 永久 | 否，需人工确认 |
| 星历库 | `library/ephemeris/` | 是 | 最新 5 个 / 30 天 | 可开关（默认关） |
| 路线/轨迹/场景 | `library/*` | 否 | 永久 | 否 |
| 运行记录 | `runs/` | 部分 | 最新 5 个 / 40 GB / 14 天 | 是，先删 IQ |
| 临时数据 | `tmp/` | 是 | 24 小时 | 是 |
| 归档 | `archive/` | — | 手动 | 否 |
| 日志 | `logs/` | — | 200 MB | 轮转 |

策略文件 `config/storage.json`（Web「存储 / 清理」页可直接改）：

| 字段 | 默认 | 含义 |
|---|---|---|
| `auto_clean` | `true` | 任务结束 + 定时 sweep |
| `sweep_interval_min` | `30` | 巡检间隔（分钟） |
| `min_free_gb` | `15` | 剩余空间低于此值触发紧急回收 |
| `max_total_gb` | `40` | `runs/` 总量上限 |
| `max_age_days` | `14` | 整个运行目录保留天数 |
| `keep_newest` | `5` | 无论超限都保留最新 N 个 |
| `keep_iq_newest` | `2` | 只保留最新 N 个运行的 IQ |
| `purge_iq_after_hours` | `48` | 任何 IQ 最多保留小时数 |
| `keep_live` | `5` | 保留最新 N 个 live 记录 |
| `clean_shm` | `true` | 清理 `/dev/shm` 残留分片 |
| `tmp_max_age_hours` | `24` | `tmp/` 保留小时数 |
| `prune_ephemeris_days` | `0` | 星历 LRU 天数，0 = 关闭 |
| `keep_ephemeris` | `5` | 星历至少保留最新 N 个 |

安全约束：

1. 只会删除 `runs/`、`tmp/`、`/dev/shm/{gnss_,}live_*`、以及可选的
   `library/ephemeris/`，其他路径一律拒绝；
2. `queued/running` 的运行和当前会话的 `stream_dir` 永不删除；
3. 先删 IQ，必要时才删整个运行目录，truth/manifest/日志优先保留；
4. `inputs/`、`config/`、`library/{routes,trajectories,scenes,motion}` 不在自动清理范围内。

## 3. 临时数据

| 位置 | 内容 | 说明 |
|---|---|---|
| `tmp/live_<戳>/` | 持续发射分片 `chunk_*.iq`、`build/` | `/dev/shm` 空间不足时回退到这里 |
| `/dev/shm/gnss_live_<戳>/` | 同上 | 默认优先，tmpfs，不落盘 |
| `tmp/legacy/` | 迁移时收进来的旧 `val/` 等 | 24 小时后自动清 |

分片大小按约 3 GB/段计算（2.5 Msps → 300 s，4.092 Msps → 180 s，
20.46 Msps → 30 s），最多预读 3 段 + 正在播放 1 段。

## 4. 从 v1 迁移

v1 是旧布局（`data/{config,in,eph,routes,trajectories,out,val}` + `jobs/`）。
代码在 `.storage-layout` 标记缺失时按以下顺序判断：

1. `data/` 或 `jobs/` 存在 → 仍按 v1 读写（不会“数据消失”）；
2. 都不存在、但有 `runs/` → v2；
3. 全新目录 → v2。

迁移只移动目录（同一文件系统内瞬间完成，不复制 IQ），并写清单：

```bash
cd /home/emba/workspace/gnss/app

./scripts/storage.sh migrate             # 预览：会移到哪
./scripts/storage.sh migrate --apply     # 执行（建议先停 gnss-web）
```

映射关系：

| v1 | v2 |
|---|---|
| `data/config/` | `config/` |
| `data/in/` | `inputs/` |
| `data/eph/` | `library/ephemeris/` |
| `data/{routes,trajectories,scenes,motion}/` | `library/*` |
| `data/out/` | `archive/legacy/data-out/` |
| `data/val/` | `tmp/legacy/data-val/` |
| `jobs/j_*` | `runs/j_*` |
| `jobs/live_*` | `runs/live_*` |
| `jobs/out/` | `archive/legacy/jobs-out/` |
| `jobs/gnss_live_*` | `tmp/legacy/` |

执行前后：

- 有 `queued/running` 任务或仍有分片的持续发射会话时**拒绝执行**，可用 `--force` 跳过；
- 每次执行在 `archive/legacy/migration-<ts>.json` 写清单；
- 成功后才写 `.storage-layout`；中断的话下次仍按 v1 启动，可重跑；
- 回滚：按清单反移目录并删除 `.storage-layout`。

## 5. 命令行

```bash
cd /home/emba/workspace/gnss/app

./scripts/storage.sh report              # 占用报告（只读）
./scripts/storage.sh plan                # 预览清理动作
./scripts/storage.sh apply               # 执行清理
./scripts/storage.sh migrate [--apply]   # 布局迁移
```

等价旧入口仍然保留：`./scripts/cleanup.sh [--report|--apply]`。

可选环境变量：

| 变量 | 作用 |
|---|---|
| `GNSS_ROOT` | 数据根目录（默认 `~/workspace/gnss`） |
| `GNSS_TMP_DIR` | 临时目录（默认 `$GNSS_ROOT/tmp`，可指向 tmpfs/另一块盘） |
| `GNSS_ARCHIVE_DIR` | 归档目录（默认 `$GNSS_ROOT/archive`，可指向大容量盘） |
| `GNSS_STORAGE_LAYOUT` | 强制 `1` 或 `2`，一般不需要 |

## 6. Web 控制台

侧边栏「存储 / 清理」：

- 顶部卡片：根分区剩余、`runs` 总量、IQ 总量、归档/临时占用、按策略可回收量；
- 占用分布：`runs` / `library/*` / `inputs` / `config` / `tmp` / `archive` / 日志；
- 清理策略：直接编辑保存（写入 `config/storage.json`）；
- 运行记录表：每个目录的大小、年龄、是否还有 IQ，可单独清 IQ 或删除；
- 「预览清理」只显示计划动作；「立即清理」才真正执行。

## 7. 常见问题

**为什么 IQ 生成在 `tmp/` 而不是 `runs/`？**
持续发射的 IQ 是中间产物，播完即弃；`runs/` 只留小文件。普通任务仍直接写入
`runs/<id>/out/`，因为它本身就是最终产物。

**删了星历，历史任务还能复现吗？**
能。每个运行目录的 `inputs/` 里有当时使用的星历/轨迹副本和 sha256。

**波动盘/容量盘怎么接？**
把 `GNSS_ARCHIVE_DIR` 指过去，`archive/legacy` 归档和手动归档都落在那里；
`GNSS_TMP_DIR` 可指向 tmpfs 或独立 SSD。
