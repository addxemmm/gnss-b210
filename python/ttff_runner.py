#!/usr/bin/env python3
"""Automated Mi 10 cold-start TTFF runner (Track B / M2-3).

For each signal it performs ``runs`` independent cold starts:

1. ``adb reboot`` and wait for ``sys.boot_completed=1``; re-assert airplane
   mode and location.
2. Start a static ``loop=true`` live session through the backend.
3. Wait until ``gnss-tx`` is transmitting, then run one GNSScope capture.
4. Always stop the TX in ``finally`` and verify ``pgrep gnss-tx`` is empty.
5. Pull the session log, compute TTFF from the TX start anchor and persist a
   JSON/CSV record.  Two consecutive runs above ``--ttff-limit`` abort the
   signal (2-strike stop-loss).

The orchestration is dependency-injected (``Runner.http/adb/capture``) so the
unit tests run without a phone, server or radio.
"""

from __future__ import annotations

import argparse
import base64
import csv
import json
import subprocess
import time
from dataclasses import asdict, dataclass, field
from datetime import UTC, datetime
from pathlib import Path
from typing import Any, Callable, Protocol

import ttff_bench
import phone_validate as pv

TTFF_LIMIT_S = 150.0
STABLE_S = 30.0
CAPTURE_S = 190.0
TX_TIMEOUT_S = 120.0
REBOOT_TIMEOUT_S = 240.0


@dataclass(frozen=True)
class SignalProfile:
    name: str
    slug: str
    lat: float
    lon: float
    alt: float
    fs: float
    cn0: float
    gain: float
    extra: dict[str, Any] = field(default_factory=dict)


SIGNALS: dict[str, SignalProfile] = {
    "bds_b1i": SignalProfile(
        name="BeiDou B1I",
        slug="bds_b1i",
        lat=39.9042,
        lon=116.4074,
        alt=50.0,
        fs=4_092_000.0,
        cn0=50.0,
        gain=89.75,
        extra={"bds_max_sat": 10},
    ),
    "gal_e1": SignalProfile(
        name="Galileo E1",
        slug="gal_e1",
        lat=-1.2864,
        lon=36.8172,
        alt=1795.0,
        fs=5_000_000.0,
        cn0=48.0,
        gain=85.0,
        extra={"gal_max_sat": 8},
    ),
    "glo_g1": SignalProfile(
        name="GLONASS G1 C/A",
        slug="glo_g1",
        lat=55.7558,
        lon=37.6173,
        alt=150.0,
        fs=10_000_000.0,
        cn0=50.0,
        gain=85.0,
    ),
}


def build_payload(profile: SignalProfile) -> dict[str, Any]:
    payload = {
        "mode": "static",
        "name": f"m23_{profile.slug}",
        "signal": profile.name,
        "lat": profile.lat,
        "lon": profile.lon,
        "alt": profile.alt,
        "duration_s": 120,
        "fs": profile.fs,
        "cn0": profile.cn0,
        "gain": profile.gain,
        "loop": True,
        "tx": True,
    }
    payload.update(profile.extra)
    return payload


def utc_now() -> str:
    return datetime.now(UTC).isoformat()


def parse_dt(value: str | None) -> datetime | None:
    if not value:
        return None
    text = value.strip().replace("Z", "+00:00")
    try:
        parsed = datetime.fromisoformat(text)
    except ValueError:
        return None
    return parsed.replace(tzinfo=parsed.tzinfo or UTC)


class QuickClient(Protocol):
    def start(self, payload: dict[str, Any]) -> dict[str, Any]: ...
    def status(self) -> dict[str, Any]: ...
    def stop(self) -> dict[str, Any]: ...
    def wait_transmitting(self, timeout: float = TX_TIMEOUT_S) -> dict[str, Any]: ...
    def ensure_no_tx(self, timeout: float = 30.0) -> None: ...


class Phone(Protocol):
    def reboot_and_wait(self, timeout: float = REBOOT_TIMEOUT_S) -> None: ...
    def ensure_ready(self) -> None: ...


CaptureFn = Callable[[str, Path, float], None]


class SshQuick:
    """Backend client over ``ssh <alias> curl`` (works from Windows)."""

    def __init__(self, ssh_alias: str = "gnss-b210", base: str = "http://127.0.0.1:8080"):
        self.ssh_alias = ssh_alias
        self.base = base

    def _remote(self, command: str, check: bool = True) -> str:
        proc = subprocess.run(
            ["ssh", self.ssh_alias, command],
            text=True,
            encoding="utf-8",
            errors="replace",
            capture_output=True,
            timeout=40,
        )
        if check and proc.returncode != 0:
            raise RuntimeError(f"ssh command failed: {proc.stderr.strip() or proc.stdout.strip()}")
        return proc.stdout.strip()

    def _curl(self, method: str, path: str, payload: dict[str, Any] | None = None) -> str:
        url = f"{self.base}{path}"
        if payload is None:
            return self._remote(
                f"curl -s --max-time 20 -X {method} -H 'Content-Type: application/json' {url}"
            )
        encoded = base64.b64encode(json.dumps(payload).encode("utf-8")).decode("ascii")
        return self._remote(
            f"echo {encoded} | base64 -d | curl -s --max-time 20 -X {method} "
            f"-H 'Content-Type: application/json' --data-binary @- {url}"
        )

    def start(self, payload: dict[str, Any]) -> dict[str, Any]:
        doc = json.loads(self._curl("POST", "/api/v1/quick/start", payload))
        if "detail" in doc or "id" not in doc:
            raise RuntimeError(f"quick start rejected: {doc}")
        return doc

    def status(self) -> dict[str, Any]:
        return json.loads(self._curl("GET", "/api/v1/quick/status"))

    def stop(self) -> dict[str, Any]:
        return json.loads(self._curl("POST", "/api/v1/quick/stop"))

    def wait_transmitting(self, timeout: float = TX_TIMEOUT_S) -> dict[str, Any]:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            doc = self.status()
            session = doc.get("session") or {}
            state = session.get("state")
            if state in {"transmitting", "starting_tx"} and session.get("tx_started_at"):
                return session
            if state in {"failed", "stopped"}:
                raise RuntimeError(f"quick session ended before TX: {state} {session.get('message')}")
            time.sleep(2.0)
        raise TimeoutError("timed out waiting for transmitting")

    def ensure_no_tx(self, timeout: float = 30.0) -> None:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            out = self._remote("pgrep -a gnss-tx || true", check=False).strip()
            if not out:
                return
            time.sleep(1.0)
        raise RuntimeError(f"gnss-tx still running: {out}")


class AdbPhone:
    def __init__(self, serial: str):
        self.serial = serial

    def adb(self, *args: str, timeout: float = 30.0) -> str:
        proc = subprocess.run(
            ["adb", "-s", self.serial, *args],
            text=True,
            encoding="utf-8",
            errors="replace",
            capture_output=True,
            timeout=timeout,
        )
        if proc.returncode != 0:
            raise RuntimeError(f"adb {' '.join(args)} failed: {proc.stderr.strip()}")
        return proc.stdout.strip()

    def reboot_and_wait(self, timeout: float = REBOOT_TIMEOUT_S) -> None:
        try:
            self.adb("reboot", timeout=20)
        except RuntimeError:
            pass  # adb often drops the connection during reboot
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            try:
                state = self.adb("get-state", timeout=10)
                boot = self.adb("shell", "getprop", "sys.boot_completed", timeout=10)
            except RuntimeError:
                time.sleep(5)
                continue
            if state == "device" and boot.strip() == "1":
                return
            time.sleep(5)
        raise TimeoutError("phone did not finish rebooting")

    def ensure_ready(self) -> None:
        self.adb("shell", "settings", "put", "global", "airplane_mode_on", "1")
        # MIUI rejects the legacy AIRPLANE_MODE broadcast from the shell UID;
        # the settings write above is what actually persists across reboots.
        try:
            self.adb(
                "shell",
                "am",
                "broadcast",
                "-a",
                "android.intent.action.AIRPLANE_MODE",
                "--ez",
                "state",
                "true",
                timeout=15,
            )
        except RuntimeError:
            pass
        self.adb("shell", "settings", "put", "secure", "location_mode", "3")
        airplane = self.adb("shell", "settings", "get", "global", "airplane_mode_on").strip()
        location = self.adb("shell", "settings", "get", "secure", "location_mode").strip()
        if airplane != "1" or location != "3":
            raise RuntimeError(f"phone prerequisites not met: airplane={airplane} location={location}")


def capture_phone(serial: str, tag: str, out_dir: Path, seconds: float) -> None:
    """Capture one GNSScope session and pull only its NDJSON file.

    ``phone_validate.main`` pulls the whole logs directory, which grows to
    hundreds of MB after a long batch and stalls the USB link.  Here we use
    its session helpers but pull only the newest (this run's) NDJSON.
    """
    out_dir = Path(out_dir).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    pv.start_session(serial, tag, keep_screen_on=True)
    try:
        pv.wait_capture(serial, seconds, screen_off=False)
    finally:
        pv.stop_session(serial)
    pv.dump_logcat(serial, out_dir / f"logcat_{tag}.txt")
    logs_dir = out_dir / "pull" / "logs"
    logs_dir.mkdir(parents=True, exist_ok=True)
    listing = pv.run_adb(
        serial, "shell", "ls", "-t", pv.PHONE_LOGS, check=False, timeout=30
    ).stdout
    for name in listing.splitlines():
        name = name.strip()
        if not name.endswith(".ndjson"):
            continue
        pv.run_adb(
            serial,
            "pull",
            f"{pv.PHONE_LOGS}/{name}",
            str(logs_dir / name),
            check=False,
            timeout=120,
        )
        break


@dataclass
class RunRecord:
    signal: str
    run: int
    tag: str
    started_utc: str
    tx_started_utc: str | None = None
    ttff_s: float | None = None
    hacc_p50_m: float | None = None
    hacc_p90_m: float | None = None
    hacc_max_m: float | None = None
    status: str = "unknown"
    reason: str | None = None
    log: str | None = None

    def as_dict(self) -> dict[str, Any]:
        return asdict(self)


class Runner:
    def __init__(
        self,
        quick: QuickClient,
        phone: Phone,
        capture: CaptureFn,
        out_root: Path,
        capture_s: float = CAPTURE_S,
        ttff_limit_s: float = TTFF_LIMIT_S,
        stable_s: float = STABLE_S,
    ):
        self.quick = quick
        self.phone = phone
        self.capture = capture
        self.out_root = Path(out_root).resolve()
        self.capture_s = capture_s
        self.ttff_limit_s = ttff_limit_s
        self.stable_s = stable_s
        self.results: list[RunRecord] = []
        self.retry_failed = False

    # -- persistence -----------------------------------------------------
    @property
    def results_path(self) -> Path:
        return self.out_root / "results.json"

    def load_results(self) -> None:
        if not self.results_path.is_file():
            return
        raw = json.loads(self.results_path.read_text(encoding="utf-8"))
        self.results = [RunRecord(**item) for item in raw.get("runs", [])]

    def save_results(self) -> None:
        self.out_root.mkdir(parents=True, exist_ok=True)
        payload = {
            "generated_utc": utc_now(),
            "ttff_limit_s": self.ttff_limit_s,
            "capture_s": self.capture_s,
            "runs": [item.as_dict() for item in self.results],
        }
        self.results_path.write_text(
            json.dumps(payload, ensure_ascii=False, indent=2) + "\n",
            encoding="utf-8",
            newline="\n",
        )
        self.write_csv()

    def write_csv(self) -> None:
        path = self.out_root / "results.csv"
        columns = list(RunRecord("", 0, "", "").as_dict())
        with path.open("w", encoding="utf-8", newline="") as handle:
            writer = csv.DictWriter(handle, fieldnames=columns, lineterminator="\n")
            writer.writeheader()
            for item in self.results:
                writer.writerow(item.as_dict())

    def completed(self, signal: str, run: int) -> bool:
        for record in self.results:
            if record.signal != signal or record.run != run:
                continue
            if record.status == "error":
                continue
            if self.retry_failed and (
                record.ttff_s is None or record.ttff_s > self.ttff_limit_s
            ):
                continue
            return True
        return False

    # -- execution -------------------------------------------------------
    def run_once(self, key: str, index: int) -> RunRecord:
        profile = SIGNALS[key]
        tag = f"m23_{profile.slug}_{index:02d}_{datetime.now(UTC).strftime('%H%M%S')}"
        out_dir = self.out_root / profile.slug / f"run_{index:02d}"
        record = RunRecord(signal=profile.slug, run=index, tag=tag, started_utc=utc_now())
        started = False
        try:
            self.phone.reboot_and_wait()
            self.phone.ensure_ready()
            self.quick.ensure_no_tx()
            response = self.quick.start(build_payload(profile))
            started = True
            record.status = "started"
            tx = self.quick.wait_transmitting()
            record.tx_started_utc = tx.get("tx_started_at")
            self.capture(tag, out_dir, self.capture_s)
            record = self._score(record, out_dir, tag)
        except Exception as exc:  # keep the batch alive, but record the reason
            record.status = "error"
            record.reason = str(exc)
        finally:
            if started:
                try:
                    self.quick.stop()
                    self.quick.ensure_no_tx()
                except Exception as exc:
                    record.reason = f"{record.reason + '; ' if record.reason else ''}stop failed: {exc}"
            self.results.append(record)
            # A retried run replaces its previous record instead of adding a
            # duplicate index to the summary.
            self.results = [
                item
                for item in self.results
                if not (
                    item is not record
                    and item.signal == record.signal
                    and item.run == record.run
                )
            ]
            self.save_results()
        return record

    def _score(self, record: RunRecord, out_dir: Path, tag: str) -> RunRecord:
        logs = out_dir / "pull" / "logs"
        session = find_session(logs, tag)
        if session is None:
            record.status = "no_fix"
            record.reason = "no GNSScope session found"
            return record
        record.log = str(session)
        capture = ttff_bench.load_session(session)
        start = parse_dt(record.tx_started_utc)
        result = ttff_bench.summarize_session(capture, start, self.stable_s)
        record.ttff_s = result.ttff_s
        if result.hacc:
            record.hacc_p50_m = result.hacc.p50_m
            record.hacc_p90_m = result.hacc.p90_m
            record.hacc_max_m = result.hacc.max_m
        record.status = result.status
        record.reason = result.reason
        return record

    def run_signal(self, key: str, runs: int, resume: bool = False) -> str:
        """Run one signal; return 'done', 'stop_loss' or 'skipped'."""
        consecutive = 0
        errors = 0
        executed = 0
        for index in range(1, runs + 1):
            if resume and self.completed(key, index):
                continue
            record = self.run_once(key, index)
            executed += 1
            if record.status == "error":
                errors += 1
                print(f"{key} run {index}/{runs}: ERROR {record.reason}", flush=True)
                if errors >= 3:
                    print(f"{key}: 3 consecutive infrastructure errors, abort", flush=True)
                    return "infra_error"
                continue
            errors = 0
            slow = record.ttff_s is None or record.ttff_s > self.ttff_limit_s
            consecutive = consecutive + 1 if slow else 0
            state = f"{record.ttff_s:.1f}s" if record.ttff_s is not None else record.status
            print(
                f"{key} run {index}/{runs}: {state}"
                + (f" ({record.reason})" if record.reason else ""),
                flush=True,
            )
            if consecutive >= 2:
                print(f"{key}: 2 consecutive TTFF > {self.ttff_limit_s}s, stop-loss", flush=True)
                return "stop_loss"
        return "done" if executed else "skipped"


def find_session(logs: Path, tag: str) -> Path | None:
    if not logs.is_dir():
        return None
    files = sorted(logs.glob("*.ndjson"), key=lambda item: item.stat().st_mtime)
    matches = []
    for path in files:
        try:
            first = json.loads(path.open(encoding="utf-8", errors="replace").readline())
        except (OSError, json.JSONDecodeError):
            continue
        if first.get("tag") == tag:
            matches.append(path)
    return matches[-1] if matches else None


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--serial", default="e03e3272")
    parser.add_argument("--ssh", default="gnss-b210")
    parser.add_argument(
        "--signals",
        nargs="+",
        default=["bds_b1i", "gal_e1", "glo_g1"],
        choices=sorted(SIGNALS),
    )
    parser.add_argument("--runs", type=int, default=10)
    parser.add_argument("--capture-s", type=float, default=CAPTURE_S)
    parser.add_argument("--ttff-limit", type=float, default=TTFF_LIMIT_S)
    parser.add_argument("--out-root", type=Path, default=Path("out/ttff_runner"))
    parser.add_argument("--resume", action="store_true")
    parser.add_argument(
        "--retry-failed",
        action="store_true",
        help="with --resume, also rerun no_fix runs and TTFF above the limit",
    )
    parser.add_argument("--dry-run", action="store_true")
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if args.dry_run:
        for key in args.signals:
            print(f"{key}: {json.dumps(build_payload(SIGNALS[key]), ensure_ascii=False)}")
        print(f"runs={args.runs} capture_s={args.capture_s} out={args.out_root}")
        return 0

    runner = Runner(
        quick=SshQuick(args.ssh),
        phone=AdbPhone(args.serial),
        capture=lambda tag, out_dir, seconds: capture_phone(
            args.serial, tag, out_dir, seconds
        ),
        out_root=args.out_root,
        capture_s=args.capture_s,
        ttff_limit_s=args.ttff_limit,
    )
    if args.resume:
        runner.load_results()
    runner.retry_failed = args.retry_failed
    for key in args.signals:
        outcome = runner.run_signal(key, args.runs, resume=args.resume)
        print(f"{key}: {outcome}", flush=True)
    print(f"results: {runner.results_path}", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
