#!/usr/bin/env bash
# Read-only disk inventory for the GNSS host.
#
# Answers "why is the root filesystem full?" without deleting anything.
# Uses sudo only when it is already cached/passwordless; otherwise the
# root-only directories (docker, /root, /var/lib) are simply skipped.
set -uo pipefail

ROOT="${GNSS_ROOT:-$HOME/workspace/gnss}"
if sudo -n true 2>/dev/null; then
  SUDO="sudo -n"
else
  SUDO=""
fi

echo "== filesystems =="
df -h / /data 2>/dev/null || df -h /

echo
echo "== root: depth 1 =="
$SUDO du -x -h -d1 / 2>/dev/null | sort -h | tail -15

echo
echo "== root: depth 2 =="
$SUDO du -x -h -d2 / 2>/dev/null | sort -h | tail -20

echo
echo "== GNSS project =="
du -x -h -d1 "$ROOT" 2>/dev/null | sort -h | tail -12
echo "-- jobs --"
du -x -h -d1 "$ROOT/jobs" 2>/dev/null | sort -h | tail -15

echo
echo "== /tmp files > 200 MB =="
find /tmp -maxdepth 2 -type f -size +200M -printf '%12s  %p\n' 2>/dev/null |
  sort -rn | head -20

echo
echo "== docker =="
if command -v docker >/dev/null 2>&1; then
  $SUDO docker system df 2>/dev/null || echo "docker needs root (run with sudo)"
fi

echo
echo "== journal =="
journalctl --disk-usage 2>/dev/null || true

echo
echo "提示:"
echo "  GNSS 数据: ./scripts/cleanup.sh --apply"
echo "  /tmp 测试残留: 确认后 rm -rf /tmp/<dir>"
echo "  旧 docker 镜像: sudo docker image prune -a    # 会删除所有未被容器使用的镜像"
echo "  日志: sudo journalctl --vacuum-size=200M"