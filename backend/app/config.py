from __future__ import annotations

import os
from pathlib import Path


class Settings:
    """Runtime configuration. No database; everything is file-based."""

    def __init__(self) -> None:
        self.root = Path(os.environ.get("GNSS_ROOT", "/home/emba/workspace/gnss"))
        self.host = os.environ.get("HOST", "127.0.0.1")
        self.port = int(os.environ.get("PORT", "8080"))
        self.token = os.environ.get("GNSS_TOKEN", "")
        self.fpga_expected_md5 = os.environ.get(
            "GNSS_FPGA_MD5", "f8a3511c7a2a5d13ed07a494b49c874e"
        )
        self.device_serial = os.environ.get("GNSS_DEVICE_SERIAL", "2548123")
        self.allow_tx = os.environ.get("GNSS_ALLOW_TX", "0") == "1"

        self.data = self.root / "data"
        self.jobs = self.root / "jobs"
        self.logs = self.root / "logs"
        self.cal = self.root / "cal"
        self.fpga = self.root / "fpga"
        self.web_dist = Path(__file__).resolve().parents[2] / "web" / "dist"

    def ensure_dirs(self) -> None:
        for path in (self.data, self.jobs, self.logs, self.cal, self.fpga):
            path.mkdir(parents=True, exist_ok=True)


settings = Settings()
