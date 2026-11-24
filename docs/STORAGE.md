# 存储占用与清理（Storage）

信号模拟会产生很大的 IQ 文件：`gnss-sim` 输出 interleaved int16 I/Q，
**4 字节/采样**，所以

| 时长 | 2.5 Msps | 5 Msps |
|---|---|---|
| 30 s | 300 MB | 600 MB |
| 90 s | 900 MB | 1.8 GB |
| 300 s（持续流的分片） | 3 GB | 6 GB |

之前只有 `_cleanup_quick_jobs()` 在任务结束时删掉一部分 quick 任务，
没有统一策略，也不看磁盘剩余，所以几天测试就会把根分区吃掉。
现在所有删除都集中在 `backend/app/services/cleanup.py`：

- Web 控制台「存储 / 清理」页可以看占用、改策略、预览并执行清理；
- 后端每完成一个任务、以及后台每 N 分钟自动 sweep 一次；
- 生成前估算所需空间，不够时先回收，再不够就明确报错，不会写到磁盘满；
- `scripts/cleanup.sh` 提供同样的能力给 SSH / cron 使用。

## 1. 数据在哪

| 路径 | 内容 | 是否自动清理 |
|---|---|---|
| `jobs/j_*/out/rf.iq` | IQ 大文件 | 是（按策略） |
| `jobs/j_*/out/{truth.csv,manifest.json,rf.sigmf-meta}` | 元数据 | 随任务删除 |
| `jobs/j_*/{job.json,run.log,events.ndjson,tx.log}` | 任务记录/日志 | 随任务删除 |
| `jobs/live_*/` | 持续发射的日志/truth 副本 | 只保留最新 `keep_live` 个 |
| `jobs/out/` | 手工 CLI 遗留产物 | 超过 `max_age_days` 删除 |
| `/dev/shm/gnss_live_*` | 持续发射的临时分片（tmpfs） | 非当前会话的残留会删除 |
| `data/out/` | 早期手工产物 | **不自动删除**，需手动确认 |
| `data/in/` | 导入的原始数据 | **不自动删除** |
| `data/eph/` | 星历 | **不自动删除** |
| `logs/`、`cal/`、`fpga/` | 运行日志/校准/FPGA 备份 | **不自动删除** |

安全约束：

1. 只会删除 `GNSS_ROOT` 下的任务目录和 `/dev/shm/gnss_live_*`；
2. `queued/running` 的任务、当前会话的 `job_id` / `stream_dir` 永不删除；
3. 先删 IQ，必要时才删整个任务目录，`truth.csv` / `manifest` / 日志优先保留；
4. `data/eph`、`data/in`、`cal`、`fpga` 不在自动清理范围内。

## 2. 默认策略（`data/config/storage.json`）

| 字段 | 默认 | 含义 |
|---|---|---|
| `auto_clean` | `true` | 任务结束 + 后台定时自动 sweep |
| `sweep_interval_min` | `30` | 后台巡检间隔（分钟） |
| `min_free_gb` | `15` | 根分区剩余低于此值触发紧急回收 |
| `max_total_gb` | `40` | `jobs/` 总量上限，超出时从最旧的开始删 |
| `max_age_days` | `14` | 整任务保留天数 |
| `keep_newest` | `5` | 无论超限都保留最新 N 个任务目录 |
| `keep_iq_newest` | `2` | 只保留最新 N 个任务的 IQ |
| `purge_iq_after_hours` | `48` | 任何 IQ 最多保留的小时数（元数据仍保留） |
| `keep_live` | `5` | 保留最新 N 个 `live_*` 记录 |
| `clean_shm` | `true` | 清理 `/dev/shm` 中的残留分片 |

一次 90 s / 2.5 Msps 的模拟约 0.9 GB，默认策略下稳态占用大约
「2 个 IQ + 少量元数据」≈ 2 GB，远低于手工测试时的水平。
如果经常做 300 s / 5 Msps 的持续发射，建议把 `max_total_gb` 调到 60–80。

## 3. Web 控制台

侧边栏「存储 / 清理」：

- 顶部卡片：根分区剩余、`jobs` 总量、IQ 总量、按当前策略可回收量；
- 占用分布：`jobs` / `data/out` / `data/in` / `data/eph` / 日志…；
- 清理策略：直接编辑并保存（写入 `data/config/storage.json`）；
- 任务数据表：每个任务的大小、年龄、是否还有 IQ，可单个「清 IQ」或删除；
- 「预览清理」只显示计划动作；「立即清理」才真正执行。

## 4. API

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/api/v1/storage` | 占用报告 + 当前策略 + 预演计划（`plan`） |
| GET/PUT | `/api/v1/storage/policy` | 读取/修改策略 |
| POST | `/api/v1/storage/cleanup` | `{dry_run:true}` 预览；`dry_run:false` 执行 |
| POST | `/api/v1/storage/jobs/{dir}/iq` | 只清理一个任务的 IQ |
| DELETE | `/api/v1/storage/jobs/{dir}` | 删除一个任务目录（运行中返回 409） |

`{dir}` 用目录名（`j_xxx` / `live_xxx`），与 `GET /api/v1/jobs` 里的 `id`
一致。

## 5. 命令行

```bash
cd /home/emba/workspace/gnss/app

./scripts/cleanup.sh                 # 预览（不删除）
./scripts/cleanup.sh --report        # 占用报告
./scripts/cleanup.sh --apply         # 执行清理
./scripts/cleanup.sh --json --apply  # 机器可读结果
./scripts/cleanup.sh --set keep_iq_newest=1 --apply   # 临时覆盖
```

放到 cron 里每天补一刀（自动 sweep 已足够，仅作兜底）：

```cron
15 4 * * * /home/emba/workspace/gnss/app/scripts/cleanup.sh --apply >>/home/emba/workspace/gnss/logs/cleanup.log 2>&1
```

## 6. 服务器层面的空间

GNSS 项目本身（`/home/emba/workspace/gnss`）通常只有几个 GB，真正的大头往往在
系统层。用只读脚本排查：

```bash
cd /home/emba/workspace/gnss/app
./scripts/disk-report.sh
```

2026-11-24 实测该服务器（`/dev/sdb2` 457 G，剩余 107 G）的大头：

| 位置 | 占用 | 说明 |
|---|---|---|
| `/var/lib/docker` | 115 GB | 63 个镜像，98% 未被运行中的容器使用 |
| `/home/emba/workspace` | 108 GB | `firmware_scan` 31 G、`NoFirmware` 29 G、`emba` 12 G… |
| `/tmp` | 21 GB | `single300`、`nai300` 等测试 IQ 残留 |
| `/usr` | 33 GB | 系统与 CUDA |
| `/var/cuda-repo-...` | 3.8 GB | 已安装的 CUDA 本地仓库，可删 |

常见回收命令（**执行前确认**）：

```bash
# 未被任何容器使用的镜像/构建缓存/悬空卷
sudo docker system df
sudo docker image prune -a          # 会删除旧 EMBA、yakit、mobsf 等镜像
sudo docker builder prune -f
sudo docker volume prune

# 日志
sudo journalctl --vacuum-size=200M

# 测试残留（先看再删）
du -sh /tmp/*/ | sort -h | tail
rm -rf /tmp/single300 /tmp/nai300 /tmp/gal8s ...

# apt / snap 旧版本
sudo apt clean
sudo snap list --all        # 手动禁用旧 revision 后 snap set system refresh.retain=2
```

注意：`/data` 是另一块盘（1.8 T），`/data/Backup` 里有一份约 184 G 的整机备份，
与根分区空间无关。