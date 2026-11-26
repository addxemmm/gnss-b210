"""One-shot migration from the legacy layout (v1) to the current one (v2).

The migration only *moves* directories on the same filesystem.  Big IQ files
are never copied, so applying it is fast.  Every move is recorded in a
manifest under ``archive/legacy/`` before the layout marker is written, which
makes the operation auditable and reversible by hand.

Run it with the web service stopped::

    cd /home/emba/workspace/gnss/app
    ./scripts/storage.sh migrate            # dry run
    ./scripts/storage.sh migrate --apply    # move data + write marker
"""

from __future__ import annotations

import argparse
import json
import shutil
import time
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

from ..paths import MARKER, Layout, store
from ..storage import atomic_write_json, read_json

# Directory moves that are identical for every installation.
FIXED_MOVES: tuple[tuple[str, str], ...] = (
    ("data/config", "config"),
    ("data/in", "inputs"),
    ("data/eph", "library/ephemeris"),
    ("data/routes", "library/routes"),
    ("data/trajectories", "library/trajectories"),
    ("data/scenes", "library/scenes"),
    ("data/motion", "library/motion"),
    ("data/out", "archive/legacy/data-out"),
    ("data/val", "tmp/legacy/data-val"),
)


def _now() -> str:
    return datetime.now(UTC).isoformat().replace("+00:00", "Z")


def _active_reasons(layout: Layout) -> list[str]:
    """Refuse to move data that a running job or TX session is using."""
    reasons: list[str] = []
    runs = layout.legacy_jobs
    if runs.is_dir():
        for job in sorted(runs.glob("*/job.json")):
            try:
                doc = read_json(job, {}) or {}
            except (OSError, ValueError):
                continue
            if str(doc.get("state") or "") in {"queued", "running"}:
                reasons.append(f"任务 {job.parent.name} 正在运行")
    shm = Path("/dev/shm")
    if shm.is_dir():
        for p in sorted(shm.glob("gnss_live_*")) + sorted(shm.glob("live_*")):
            if any(p.glob("chunk_*.iq")):
                reasons.append(f"持续发射会话 {p.name} 仍有分片")
    return reasons


def plan(root: Path | None = None) -> list[dict[str, Any]]:
    """Return the moves needed to reach the v2 layout (no side effects)."""
    layout = store(root)
    moves: list[dict[str, Any]] = []
    if layout.version == 2:
        return moves

    def add(src: Path, dst: Path, kind: str) -> None:
        if not src.exists():
            return
        moves.append(
            {
                "kind": kind,
                "src": str(src),
                "dst": str(dst),
                "exists": dst.exists(),
            }
        )

    for rel_src, rel_dst in FIXED_MOVES:
        add(layout.root / rel_src, layout.root / rel_dst, "dir")

    jobs = layout.legacy_jobs
    if jobs.is_dir():
        for child in sorted(jobs.iterdir()):
            if child.name == "out":
                add(child, layout.root / "archive" / "legacy" / "jobs-out", "stray")
            elif child.name.startswith("gnss_live_"):
                add(child, layout.root / "tmp" / "legacy" / child.name, "stream")
            else:
                add(child, layout.root / "runs" / child.name, "run")
    return moves


def apply(
    root: Path | None = None,
    *,
    dry_run: bool = True,
    merge: bool = False,
    force: bool = False,
) -> dict[str, Any]:
    layout = store(root)
    if layout.version == 2:
        return {
            "dry_run": dry_run,
            "layout": layout.describe(),
            "migrated": False,
            "reason": "already on layout v2",
            "moves": [],
            "conflicts": [],
        }

    blocked = [] if force else _active_reasons(layout)
    moves = plan(root)
    conflicts = [m for m in moves if m["exists"]]
    if blocked:
        return {
            "dry_run": dry_run,
            "layout": layout.describe(),
            "migrated": False,
            "reason": "active work in progress",
            "blocked": blocked,
            "moves": moves,
            "conflicts": conflicts,
        }
    if conflicts and not merge:
        return {
            "dry_run": dry_run,
            "layout": layout.describe(),
            "migrated": False,
            "reason": "destination already exists (use --merge)",
            "blocked": [],
            "moves": moves,
            "conflicts": conflicts,
        }

    done: list[dict[str, Any]] = []
    errors: list[dict[str, str]] = []

    def move(src: Path, dst: Path) -> None:
        dst.parent.mkdir(parents=True, exist_ok=True)
        if dst.exists() and dst.is_dir() and src.is_dir() and merge:
            for child in sorted(src.iterdir()):
                target = dst / child.name
                if target.exists():
                    errors.append({"src": str(child), "error": f"仍存在: {target}"})
                    continue
                shutil.move(str(child), str(target))
                done.append({"src": str(child), "dst": str(target)})
            try:
                src.rmdir()
            except OSError:
                pass
            return
        if dst.exists():
            errors.append({"src": str(src), "error": f"仍存在: {dst}"})
            return
        shutil.move(str(src), str(dst))
        done.append({"src": str(src), "dst": str(dst)})

    if not dry_run:
        for item in moves:
            src = Path(item["src"])
            dst = Path(item["dst"])
            if not src.exists():
                continue
            try:
                move(src, dst)
            except OSError as exc:
                errors.append({"src": str(src), "error": str(exc)})

        # New empty classes, even when there was nothing to move.
        try:
            v2 = Layout(layout.root)
            v2.version = 2
            v2.ensure()
        except OSError as exc:
            errors.append({"src": str(layout.root), "error": str(exc)})

        # Drop the now-empty legacy parents.
        for name in ("data", "jobs"):
            child = layout.root / name
            try:
                if child.is_dir() and not any(child.iterdir()):
                    child.rmdir()
            except OSError:
                pass

        manifest = {
            "schema": 1,
            "created_at": _now(),
            "root": str(layout.root),
            "moves": done,
            "errors": errors,
        }
        manifest_path = layout.root / "archive" / "legacy" / f"migration-{int(time.time())}.json"
        try:
            atomic_write_json(manifest_path, manifest)
        except OSError:
            pass

        if not errors:
            (layout.root / MARKER).write_text("2\n", encoding="utf-8")

    return {
        "dry_run": dry_run,
        "layout": {
            "version": 2 if (not dry_run and not errors) else layout.version,
            "root": str(layout.root),
        },
        "migrated": not dry_run and not errors,
        "blocked": [],
        "moves": moves if dry_run else done,
        "conflicts": conflicts,
        "errors": errors,
    }


def _print(doc: dict[str, Any]) -> None:
    if doc.get("reason") == "already on layout v2":
        print("已经是 v2 布局，无需迁移")
        return
    for reason in doc.get("blocked") or []:
        print(f"阻止迁移: {reason}")
    for conflict in doc.get("conflicts") or []:
        print(f"目标已存在: {conflict['src']} -> {conflict['dst']}")
    mode = "预览" if doc.get("dry_run") else "执行"
    print(f"迁移{mode}: {len(doc.get('moves') or [])} 项")
    for item in doc.get("moves") or []:
        print(f"  {item['src']} -> {item['dst']}")
    for err in doc.get("errors") or []:
        print(f"  失败: {err['src']}: {err['error']}")
    if doc.get("migrated"):
        print("完成，已写入 .storage-layout=2")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="GNSS 存储布局迁移（v1 → v2）")
    parser.add_argument("--apply", action="store_true", help="真正执行（默认只预览）")
    parser.add_argument("--merge", action="store_true", help="合并到已存在的目标目录")
    parser.add_argument("--force", action="store_true", help="忽略运行中的任务/会话")
    parser.add_argument("--json", action="store_true", help="输出 JSON")
    parser.add_argument("--root", default=None, help="覆盖 GNSS_ROOT")
    args = parser.parse_args(argv)

    root = Path(args.root).expanduser() if args.root else None
    doc = apply(
        root,
        dry_run=not args.apply,
        merge=args.merge,
        force=args.force,
    )
    if args.json:
        print(json.dumps(doc, ensure_ascii=False, indent=2))
    else:
        _print(doc)
    if doc.get("blocked") or doc.get("conflicts") or doc.get("errors"):
        return 2
    return 0


if __name__ == "__main__":  # pragma: no cover
    raise SystemExit(main())
