# 部署与运维

## 1. 服务器事实（已审计）

| 项 | 值 |
|---|---|
| 主机 | `emba@192.168.100.247`（`embaUbuntu`） |
| OS | Ubuntu 24.04.4 LTS，kernel 6.17 |
| CPU | i7-13700F，24 线程 |
| 内存 | 31 GiB（可用 28 GiB） |
| 磁盘 | 457 GB，剩 137 GB |
| Docker | 28.4，active；`emba` 在 docker 组 |
| UHD | 4.6.0（Ubuntu 包） |
| 设备 | B210 mini 克隆，serial `2548123`，`type=b200`，USB3 5000M |
| GPSDO | **无**；内部时钟；`ref_locked=false` |
| FPGA | 自定义 blackSDR，MD5 `f8a3511c7a2a5d13ed07a494b49c874e` |
| 端口 | 22/3389/28000/27000/5201 等已监听；80/443 空闲；8080 可用 |
| sudo | 需要密码（非免密） |

## 2. 目录布局（服务器）

```
/home/emba/workspace/gnss/
├── repo/app.git           # bare 仓库
├── app/                   # post-receive checkout（部署树）
├── config/                # defaults/ui/storage/signal_profiles
├── inputs/                # 上传数据、不可再生
├── library/               # eph/ routes/ trajectories/ scenes/ motion/
├── runs/                  # 每次任务/会话，自包含目录
├── tmp/                   # 临时分片与编译目录（TTL）
├── archive/               # 冷归档（可指向另一块盘）
├── logs/                  # 非 journal 日志
├── cal/                   # 校准
├── fpga/                  # 自定义 FPGA + known_good.md5
├── venv/                  # Python 环境
├── releases/              # 可选：原子发布
└── backups/               # 备份
```

旧布局（`data/` + `jobs/`）由 `scripts/storage.sh migrate` 迁移，详见
`docs/STORAGE.md`。

权限：`750 emba:emba`；`fpga/` 建议 `root:emba 555`（防误改）。

## 3. Git 同步（推荐）

### 3.1 一次性设置

服务器：

```bash
ssh emba@192.168.100.247
mkdir -p ~/workspace/gnss/repo ~/workspace/gnss/logs
cd ~/workspace/gnss/repo
git init --bare app.git
cat > app.git/hooks/post-receive <<'EOF'
#!/bin/sh
set -e
GIT_DIR=$PWD
WT=/home/emba/workspace/gnss/app
mkdir -p "$WT"
git --work-tree="$WT" --git-dir="$GIT_DIR" checkout -f main
echo "$(date -Is) $(git rev-parse --short main)" >> /home/emba/workspace/gnss/logs/deploy.log
EOF
chmod +x app.git/hooks/post-receive
```

Windows：

```powershell
ssh-keygen -t ed25519 -f $env:USERPROFILE\.ssh\id_ed25519_gnss_b210 -N '""'
# 把 .pub 内容追加到服务器 ~/.ssh/authorized_keys
ssh -i $env:USERPROFILE\.ssh\id_ed25519_gnss_b210 emba@192.168.100.247 "echo ok"
```

`~/.ssh/config`：

```
Host gnss-b210
  HostName 192.168.100.247
  User emba
  IdentityFile ~/.ssh/id_ed25519_gnss_b210
  IdentitiesOnly yes
```

本地仓库：

```powershell
cd C:\Onedrive\Workspace\addx\GNSS\gnss-b210
git init; git branch -M main
git remote add deploy ssh://gnss-b210/home/emba/workspace/gnss/repo/app.git
git add .; git commit -m "chore: initial skeleton"
git push -u deploy main
```

### 3.2 日常

```powershell
git add -A; git commit -m "feat: ..."; git push deploy main
# 服务器 post-receive 自动 checkout 到 ~/workspace/gnss/app
ssh gnss-b210 "cd ~/workspace/gnss/app && ./scripts/restart.sh"
```

大文件（IQ/FPGA/日志）不进 Git；用 `scp`/SFTP 走 `data/in`。

## 4. 进程管理：systemd（默认）

### 4.1 Web

`/etc/systemd/system/gnss-web.service`：

```ini
[Unit]
Description=GNSS B210 Web Console
After=network.target
[Service]
Type=simple
User=emba
WorkingDirectory=/home/emba/workspace/gnss/app/backend
Environment=HOST=0.0.0.0
Environment=PORT=8080
Environment=GNSS_ROOT=/home/emba/workspace/gnss
Environment=GNSS_ALLOW_TX=1
ExecStart=/home/emba/workspace/gnss/app/backend/.venv/bin/uvicorn app.main:app --host 0.0.0.0 --port 8080
Restart=always
RestartSec=3
[Install]
WantedBy=multi-user.target
```

### 4.2 TX（按需）

`/etc/systemd/system/gnss-tx@.service` 模板；或由 Web 后端 spawn，不常驻。

```ini
[Unit]
Description=GNSS B210 TX (%i)
After=network.target
[Service]
Type=simple
User=emba
WorkingDirectory=/home/emba/workspace/gnss/app
Environment=GNSS_ALLOW_TX=1
ExecStart=/home/emba/workspace/gnss/app/cpp/build/gnss-tx --args serial=2548123 --file %i
Restart=no
TimeoutStopSec=20
KillSignal=SIGINT
Nice=-5
LimitMEMLOCK=infinity
NoNewPrivileges=yes
PrivateTmp=yes
```

### 4.3 一键脚本

`scripts/gnssctl.sh`（服务器）：

```bash
#!/usr/bin/env bash
set -euo pipefail
cmd=${1:-status}
case "$cmd" in
  start)   sudo systemctl start gnss-web ;;
  stop)    sudo systemctl stop gnss-web ;;
  restart) sudo systemctl restart gnss-web ;;
  status)  systemctl --no-pager status gnss-web || true ;;
  logs)    journalctl -u gnss-web -n 200 -f ;;
  doctor)  ./scripts/doctor.sh ;;
  *) echo "usage: $0 start|stop|restart|status|logs|doctor"; exit 2 ;;
esac
```

如果不想每次输 sudo 密码，加一条受限 sudoers（用 `visudo` 校验）：

```
emba ALL=(root) NOPASSWD: /usr/bin/systemctl start gnss-web, /usr/bin/systemctl stop gnss-web, /usr/bin/systemctl restart gnss-web, /usr/bin/systemctl status gnss-web, /usr/bin/journalctl -u gnss-web
```

## 5. Docker（可选）

只建议容器化 **Web/Worker**；**TX 原生**（USB 实时性、FPGA 镜像、UHD 版本一致性）。

`deploy/docker/Dockerfile`（Web）：

```dockerfile
FROM python:3.12-slim
WORKDIR /app
COPY backend/ /app/backend/
RUN pip install --no-cache-dir -e /app/backend
WORKDIR /app/backend
CMD ["uvicorn","app.main:app","--host","0.0.0.0","--port","8080"]
```

`docker-compose.yml`：

```yaml
services:
  web:
    build: { context: ., dockerfile: deploy/docker/Dockerfile }
    ports: ["8080:8080"]
    volumes:
      - ./data:/data
      - ./jobs:/jobs
    environment:
      GNSS_ROOT: /data
    restart: unless-stopped
```

TX 若必须容器化：

```yaml
  tx:
    devices: ["/dev/bus/usb:/dev/bus/usb"]
    environment: [UHD_IMAGES_DIR=/images]
    volumes:
      - ./fpga:/images:ro
      - ./data/in:/data:ro
    ulimits: { memlock: -1 }
```

风险：UHD 版本必须与宿主/镜像一致；`privileged` 等于 root；`uhd_images_downloader` 会覆盖自定义 FPGA，**禁止**在容器/宿主执行。

## 6. 端口与反代

- 应用：`0.0.0.0:8080`（uvicorn，局域网直连）；如加 Caddy 反代则改为 `127.0.0.1:8080`；
- **当前无登录认证，仅限可信局域网**；能访问 8080 等同能操作发射；不要暴露公网；
- Caddy/Nginx：80/443 → 8080；
- 局域网直连：`0.0.0.0:8080` + 防火墙限制 + token；
- 不要暴露到公网；3389/28000/27000/5201 等按需限制。

Caddy 示例：

```
gnss.lan {
    bind 192.168.100.247
    basic_auth { emba <bcrypt> }
    reverse_proxy 127.0.0.1:8080
    encode zstd gzip
}
```

## 7. 备份与回滚

| 对象 | 方式 |
|---|---|
| 自定义 FPGA | `/home/emba/workspace/gnss/fpga/usrp_b210_fpga.blackSDR.bin` + `known_good.md5` + 离线副本 |
| 代码 | bare 仓库快照 / Git tag |
| 配置/校准 | `tar.zst` 备份 `data/`、`cal/`、`config.local.json` |
| 场景/IQ | 外置盘增量备份；`data/out` 可重生成 |

**UHD 锁定**：`sudo apt-mark hold uhd-host libuhd4.6.0`；升级前先备份 FPGA，禁止 `uhd_images_downloader`。

## 8. doctor 检查

`scripts/doctor.sh` 至少检查：

1. FPGA MD5 == `f8a3511c7a2a5d13ed07a494b49c874e`；
2. `uhd_find_devices` 能看到 `2548123`；
3. `uhd_usrp_probe --args serial=2548123` 通过；
4. USB 速率 5000M；
5. UHD 版本 4.6.0；
6. 磁盘剩余 >20 GB；
7. 8080 未被占用；
8. 星历目录有 7 天内文件（或提示上传）；
9. `ref_locked`/GPSDO 状态（当前无 GPSDO，给出警告）；
10. Python/Node/Rust/C++ 工具链版本。

## 9. 测试体系

| 层 | 位置 | 触发 |
|---|---|---|
| 单元 | Windows/服务器 | `cargo test`、`pytest`、`npm test` |
| 集成（无硬件） | 服务器 | `pytest` + 黄金 IQ |
| 硬件 smoke | 服务器 | 手动，`GNSS_ALLOW_TX=1` + 衰减/假负载 |
| 黄金 IQ | 本地+远程 | SHA-256 对比 |
| 回归 | 服务器 | 每日 cron（只生成，不发射） |

CI 禁止 TX；硬件测试必须人工确认。
