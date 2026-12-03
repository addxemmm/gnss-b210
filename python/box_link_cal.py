#!/usr/bin/env python3
"""In-box (zero re-wiring) multi-band link calibration for the shielded bench.

The bench keeps the USRP, the UB482 and the Mi 10 inside one shielded box, so
the old ``TX0 -> >=40 dB + DC Block -> RX0`` loopback of M4-2b does not apply.
This tool instead sweeps the *existing* coupled path:

  signal x gain (80 / 85 / 89.75 dB) -> UB482 OBSVMA/GSV + Mi 10 sidecar

and reports C/N0 slope vs gain, the lock threshold, the receiver-to-receiver
C/N0 delta (equivalent in-box path-loss difference) and, when the receiver
exposes it, a clock-offset estimate.

Default is a dry run: it prints the plan and never opens the USRP.  ``--execute``
requires ``--confirm-shielded-bench`` because it really transmits.
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
import time
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

import receiver_probe
from ttff_runner import SshQuick

BANDS: dict[str, dict[str, Any]] = {
    "gps_l1": {
        "signal": "GPS L1 C/A",
        "lat": -1.2864,
        "lon": 36.8172,
        "alt": 1795.0,
        "fs": 2_500_000.0,
        "cn0": 47.0,
    },
    "bds_b1i": {
        "signal": "BeiDou B1I",
        "lat": 39.9042,
        "lon": 116.4074,
        "alt": 50.0,
        "fs": 4_092_000.0,
        "cn0": 50.0,
        "bds_max_sat": 10,
    },
    "gal_e1": {
        "signal": "Galileo E1",
        "lat": 39.9042,
        "lon": 116.4074,
        "alt": 50.0,
        "fs": 5_000_000.0,
        "cn0": 47.0,
        "gal_max_sat": 12,
    },
    "glo_g1": {
        "signal": "GLONASS G1 C/A",
        "lat": 55.7558,
        "lon": 37.6173,
        "alt": 150.0,
        "fs": 10_000_000.0,
        "cn0": 50.0,
    },
}

DEFAULT_GAINS = (85.0, 80.0, 89.75)
FPGA_MD5 = "f8a3511c7a2a5d13ed07a494b49c874e"


def plan(bands: list[str], gains: list[float], seconds: float) -> dict[str, Any]:
    return {
        "mode": "dry_run",
        "strategy": "single_session_live_gain_sweep",
        "bands": [
            {
                "band": name,
                "signal": BANDS[name]["signal"],
                "fs": BANDS[name]["fs"],
                "gains_db": gains,
                "sample_s": seconds,
                "warmup_s": 70.0,
                "settle_s": 15.0,
                "note": "first gain starts the session; later gains use POST /api/v1/quick/gain",
            }
            for name in bands
        ],
    }


def _slope(points: list[tuple[float, float]]) -> float | None:
    """Least-squares dB/dB slope of C/N0 vs TX gain."""
    if len(points) < 2:
        return None
    n = float(len(points))
    mean_x = sum(p[0] for p in points) / n
    mean_y = sum(p[1] for p in points) / n
    denom = sum((p[0] - mean_x) ** 2 for p in points)
    if denom <= 0.0:
        return None
    return sum((p[0] - mean_x) * (p[1] - mean_y) for p in points) / denom


def analyse_band(samples: list[dict[str, Any]]) -> dict[str, Any]:
    """Turn per-gain measurements into link metrics (pure, testable)."""
    ub_points: list[tuple[float, float]] = []
    phone_points: list[tuple[float, float]] = []
    deltas: list[float] = []
    lock_threshold: float | None = None
    for sample in samples:
        gain = float(sample["gain_db"])
        ub = sample.get("ub482") or {}
        phone = sample.get("phone") or {}
        if isinstance(ub.get("cn0_max"), (int, float)):
            ub_points.append((gain, float(ub["cn0_max"])))
            if ub.get("fix_epochs", 0) and (lock_threshold is None or gain < lock_threshold):
                lock_threshold = gain
        if isinstance(phone.get("cn0_median_dbhz"), (int, float)):
            phone_points.append((gain, float(phone["cn0_median_dbhz"])))
        if isinstance(ub.get("cn0_max"), (int, float)) and isinstance(
            phone.get("cn0_median_dbhz"), (int, float)
        ):
            deltas.append(float(phone["cn0_median_dbhz"]) - float(ub["cn0_max"]))

    ub_points.sort()
    phone_points.sort()
    underflows = [
        int(s["tx"]["underflows"])
        for s in samples
        if isinstance((s.get("tx") or {}).get("underflows"), int)
    ]
    stalls = [
        int(s["tx"]["source_stalls"])
        for s in samples
        if isinstance((s.get("tx") or {}).get("source_stalls"), int)
    ]
    return {
        "ub482_cn0_slope_db_per_db": _round(_slope(ub_points)),
        "phone_cn0_slope_db_per_db": _round(_slope(phone_points)),
        "ub482_lock_threshold_db": lock_threshold,
        "phone_minus_ub482_cn0_db": _round(sum(deltas) / len(deltas)) if deltas else None,
        "max_underflows": max(underflows) if underflows else None,
        "max_source_stalls": max(stalls) if stalls else None,
        "points": {
            "ub482": [{"gain_db": g, "cn0_max_dbhz": c} for g, c in ub_points],
            "phone": [{"gain_db": g, "cn0_median_dbhz": c} for g, c in phone_points],
        },
        "tcxo_ppm": None,
        "tcxo_note": "receiver capture does not expose a clock-drift word",
    }


def _round(value: float | None, digits: int = 2) -> float | None:
    return None if value is None else round(value, digits)


def _payload(band: str, gain: float, seconds: float) -> dict[str, Any]:
    cfg = BANDS[band]
    payload = {
        "mode": "static",
        "signal": cfg["signal"],
        "lat": cfg["lat"],
        "lon": cfg["lon"],
        "alt": cfg["alt"],
        "duration_s": max(30.0, seconds + 30.0),
        "fs": cfg["fs"],
        "cn0": cfg["cn0"],
        "gain": gain,
        "loop": True,
        "tx": True,
        "name": f"boxlink_{band}_{gain:g}",
    }
    for key in ("bds_max_sat", "gal_max_sat"):
        if key in cfg:
            payload[key] = cfg[key]
    return payload


def _measure_ub482(serial: str, seconds: float) -> dict[str, Any]:
    text, elapsed = receiver_probe.read_ub482_serial(
        serial, 115200, seconds, cold_reset=False, query_ephem=True
    )
    summary = receiver_probe.summarize_nmea(text, elapsed)
    diag = receiver_probe.parse_unicore_diagnostics(text)
    return {
        "seconds": round(elapsed, 1),
        "fix_epochs": sum(1 for fix in summary.fix_samples if fix.valid),
        "fix_quality": summary.fix_quality,
        "used": summary.used,
        "visible": summary.visible,
        "cn0_max": _round(summary.cn0_max),
        "cn0_avg": _round(summary.cn0_avg),
        "obsvma_max": diag.get("obsvma_max"),
    }


def _phone_detail(serial: str, seconds: float) -> dict[str, Any]:
    """phone_sidecar only prints a line; re-run the summary from its JSON."""
    import tempfile

    with tempfile.TemporaryDirectory(prefix="boxlink_phone_") as tmp:
        target = Path(tmp) / "phone.json"
        subprocess.run(
            [
                sys.executable,
                str(Path(__file__).with_name("phone_sidecar.py")),
                "--serial",
                serial,
                "--seconds",
                str(seconds),
                "--json-out",
                str(target),
            ],
            capture_output=True,
            text=True,
            timeout=seconds + 180.0,
        )
        if target.exists():
            return json.loads(target.read_text(encoding="utf-8"))
    return {"connected": False, "status": "no_report"}


def _tx_telemetry(quick: SshQuick) -> dict[str, Any]:
    """Live TX telemetry exposed by /quick/status (underflows, stalls, gain)."""
    try:
        doc = json.loads(quick._curl("GET", "/api/v1/quick/status"))  # noqa: SLF001
    except Exception:  # noqa: BLE001
        return {}
    session = doc.get("session") or {}
    keys = ("underflows", "source_stalls", "tx_rate_msps", "gain_online")
    return {key: session[key] for key in keys if session.get(key) is not None}


def _set_gain(quick: SshQuick, gain: float, session_id: str | None) -> float:
    """Change TX gain through /api/v1/quick/gain without restarting the stream."""
    payload: dict[str, Any] = {"gain": float(gain)}
    if session_id:
        payload["session_id"] = session_id
    doc = json.loads(quick._curl("POST", "/api/v1/quick/gain", payload))  # noqa: SLF001
    if "detail" in doc:
        raise RuntimeError(f"quick/gain rejected: {doc}")
    return float(doc.get("gain", gain))


def run(
    quick: SshQuick,
    bands: list[str],
    gains: list[float],
    seconds: float,
    serial: str,
    phone_serial: str,
    warmup_s: float = 70.0,
    settle_s: float = 15.0,
) -> dict[str, Any]:
    results: list[dict[str, Any]] = []
    for band in bands:
        cfg = BANDS[band]
        samples: list[dict[str, Any]] = []
        quick.ensure_no_tx()
        session = quick.start(_payload(band, gains[0], seconds))
        session_id = session.get("id") if isinstance(session, dict) else None
        quick.wait_transmitting()
        # One reset + warm-up per band; every later gain is applied live so the
        # UB482 never has to re-acquire from scratch (M12-1).
        receiver_probe.read_ub482_serial(
            serial, 115200, 1.0, cold_reset=True, query_ephem=False
        )
        time.sleep(max(0.0, warmup_s - 5.0))
        for index, gain in enumerate(gains):
            if index > 0:
                applied = _set_gain(quick, gain, session_id)
                time.sleep(max(0.0, settle_s))
                if abs(applied - float(gain)) > 1e-6:
                    print(f"warning: transmitter clamped gain {gain} -> {applied}")
            ub = _measure_ub482(serial, seconds)
            phone = _phone_detail(phone_serial, min(60.0, seconds))
            phone_summary = {
                "connected": phone.get("connected"),
                "visible": phone.get("visible_max"),
                "used": phone.get("used_max"),
                "cn0_median_dbhz": phone.get("cn0_median_dbhz"),
                "cn0_max_dbhz": phone.get("cn0_max_dbhz"),
                "systems": phone.get("systems"),
            }
            samples.append(
                {"gain_db": gain, "ub482": ub, "phone": phone_summary,
                 "tx": _tx_telemetry(quick)}
            )
            print(
                f"{band} {gain:g} dB: ub482 c/n0={ub['cn0_max']} used={ub['used']} "
                f"fix={ub['fix_epochs']} | phone c/n0={phone_summary['cn0_median_dbhz']}"
            )
        quick.stop()
        quick.ensure_no_tx()
        results.append(
            {
                "band": band,
                "signal": cfg["signal"],
                "fs": cfg["fs"],
                "session_id": session_id,
                "samples": samples,
                "analysis": analyse_band(samples),
            }
        )
    return {
        "schema": 1,
        "generated_utc": datetime.now(UTC).isoformat(),
        "device": "serial=2548123",
        "mode": "executed_live_gain_sweep",
        "bands": results,
    }


def render_markdown(report: dict[str, Any]) -> str:
    lines = [
        "# 屏蔽箱内零拆线链路标定 (M4-2c)",
        "",
        f"- 生成时间：{report.get('generated_utc')}",
        f"- 设备：{report.get('device')}",
        "",
        "| 频段 | C/N0 斜率 (dB/dB) | 起锁门限 (dB) | Mi10−UB482 (dB) |",
        "|---|---:|---:|---:|",
    ]
    for band in report.get("bands", []):
        analysis = band.get("analysis") or {}
        lines.append(
            f"| {band['band']} | {analysis.get('ub482_cn0_slope_db_per_db')} | "
            f"{analysis.get('ub482_lock_threshold_db')} | "
            f"{analysis.get('phone_minus_ub482_cn0_db')} |"
        )
    lines.append("")
    return "\n".join(lines)


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--bands", default=",".join(BANDS))
    parser.add_argument("--gains", default=",".join(str(g) for g in DEFAULT_GAINS))
    parser.add_argument("--seconds", type=float, default=25.0)
    parser.add_argument("--warmup-s", type=float, default=70.0)
    parser.add_argument("--serial", default="COM5")
    parser.add_argument("--phone-serial", default="e03e3272")
    parser.add_argument("--ssh", default="gnss-b210")
    parser.add_argument("--out-json", type=Path)
    parser.add_argument("--out-md", type=Path)
    parser.add_argument("--execute", action="store_true")
    parser.add_argument(
        "--confirm-shielded-bench",
        action="store_true",
        help="acknowledge that the USRP/UB482/Mi 10 sit in one shielded box (no re-wiring)",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    bands = [b.strip() for b in args.bands.split(",") if b.strip()]
    unknown = [b for b in bands if b not in BANDS]
    if unknown:
        print(f"error: unknown band(s) {unknown}; known: {', '.join(BANDS)}", file=sys.stderr)
        return 2
    gains = [float(g) for g in args.gains.split(",") if g.strip()]

    if not args.execute:
        doc = plan(bands, gains, args.seconds)
        text = json.dumps(doc, ensure_ascii=False, indent=2)
        print(text)
        if args.out_json:
            args.out_json.parent.mkdir(parents=True, exist_ok=True)
            args.out_json.write_text(text + "\n", encoding="utf-8")
        return 0

    if not args.confirm_shielded_bench:
        print(
            "REFUSED: --execute requires --confirm-shielded-bench (USRP + receivers inside "
            "one shielded box; never an antenna).",
            file=sys.stderr,
        )
        return 2

    quick = SshQuick(args.ssh)
    md5 = quick._remote(  # noqa: SLF001
        "md5sum /usr/share/uhd/images/usrp_b210_fpga.bin | awk '{print $1}'", check=False
    )
    if md5 and md5.strip() != FPGA_MD5:
        print(f"REFUSED: FPGA MD5 {md5.strip()} != {FPGA_MD5}", file=sys.stderr)
        return 2

    try:
        report = run(
            quick,
            bands,
            gains,
            args.seconds,
            args.serial,
            args.phone_serial,
            args.warmup_s,
        )
    finally:
        try:
            quick.stop()
            quick.ensure_no_tx()
        except Exception as exc:  # noqa: BLE001
            print(f"warning: failed to verify NO_TX: {exc}", file=sys.stderr)

    text = json.dumps(report, ensure_ascii=False, indent=2)
    print(text)
    if args.out_json:
        args.out_json.parent.mkdir(parents=True, exist_ok=True)
        args.out_json.write_text(text + "\n", encoding="utf-8")
        print(f"report: {args.out_json}")
    if args.out_md:
        args.out_md.parent.mkdir(parents=True, exist_ok=True)
        args.out_md.write_text(render_markdown(report) + "\n", encoding="utf-8")
        print(f"markdown: {args.out_md}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
