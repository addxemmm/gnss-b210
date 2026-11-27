"""TX safety gates and audit logging."""

from __future__ import annotations

import json
import threading
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

from ..paths import store
from . import health

_audit_lock = threading.Lock()


def verify_fpga_for_tx() -> tuple[bool, str]:
    """Verify the USRP B210 FPGA image MD5 before allowing RF transmission."""
    status = health.fpga_status()
    if status.get("ok"):
        return True, f"fpga md5 ok ({status.get('md5')})"
    actual = status.get("md5") or "missing"
    expected = status.get("expected")
    path = status.get("path")
    return (
        False,
        f"FPGA MD5 mismatch at {path}: actual={actual}, expected={expected}; TX blocked",
    )


def audit_log_path() -> Path:
    """Return the NDJSON path used for TX audit records."""
    return store().logs / "tx_audit.ndjson"


def record_tx_audit(
    source: str,
    allowed: bool,
    reason: str,
    params: dict[str, Any] | None = None,
) -> Path:
    """Append one TX authorization/execution audit event as NDJSON."""
    path = audit_log_path()
    entry = {
        "ts": datetime.now(UTC).isoformat().replace("+00:00", "Z"),
        "source": str(source),
        "allowed": bool(allowed),
        "reason": str(reason),
        "params": params if params is not None else {},
    }
    line = json.dumps(entry, ensure_ascii=False, default=str) + "\n"
    with _audit_lock:
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("a", encoding="utf-8") as f:
            f.write(line)
    return path
