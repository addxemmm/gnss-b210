#!/usr/bin/env python3
"""Reconcile Xiaomi Mi 10 (GNSScope) and Unicore UB482 verification reports.

Reads JSON outputs from ``python/receiver_probe.py`` (or ``phone_validate.py``)
for both bench receivers, normalizes TTFF, 3D/horizontal position error, SV
counts, C/N0 and observed constellations, and emits an aligned JSON + Markdown
comparison summary.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any

from receiver_probe import enu_error


def _float_or_none(value: Any) -> float | None:
    if value is None or isinstance(value, bool):
        return None
    try:
        num = float(value)
    except (TypeError, ValueError):
        return None
    return num


def _compute_enu(
    lat: Any,
    lon: Any,
    alt: Any,
    truth_lla: tuple[float, float, float] | None,
) -> tuple[float | None, float | None]:
    if truth_lla is None or lat is None or lon is None:
        return None, None
    east, north, _, dist_3d = enu_error(
        float(lat),
        float(lon),
        float(alt or 0.0),
        truth_lla[0],
        truth_lla[1],
        truth_lla[2],
    )
    horiz = (east * east + north * north) ** 0.5
    return round(horiz, 2), round(dist_3d, 2)


def summarize_phone(
    data: dict[str, Any],
    truth_lla: tuple[float, float, float] | None = None,
) -> dict[str, Any]:
    fix = data.get("fix") or {}
    truth = data.get("truth") or {}
    last_fix = data.get("last_fix") or {}
    systems_raw = data.get("systems") or {}
    systems = {
        str(k): {
            "used": int(v.get("used", 0)) if isinstance(v, dict) else 0,
            "visible": int(v.get("visible", 0)) if isinstance(v, dict) else 0,
        }
        for k, v in systems_raw.items()
    }
    err_h = _float_or_none(truth.get("last_horizontal_m"))
    err_3d = _float_or_none(truth.get("last_3d_m"))
    if err_3d is None and truth_lla is not None:
        err_h, err_3d = _compute_enu(
            last_fix.get("lat"),
            last_fix.get("lon"),
            last_fix.get("alt_m"),
            truth_lla,
        )
    ttff = _float_or_none(data.get("ttff_s")) or _float_or_none(data.get("first_fix_s"))
    # phone_sidecar.py emits a flat RF snapshot instead of a validation report.
    passed = data.get("passed")
    if passed is None:
        passed = bool(data.get("rf_effective"))
    return {
        "receiver": "Xiaomi Mi 10 (GNSScope)",
        "passed": bool(passed),
        "ttff_s": ttff,
        "used_svs": fix.get("used_max", data.get("used_max")),
        "visible_svs": fix.get("visible_max", data.get("visible_max")),
        "cn0_max_dbhz": _float_or_none(fix.get("cn0_max", data.get("cn0_max_dbhz"))),
        "horizontal_error_m": err_h,
        "error_3d_m": err_3d,
        "systems": systems,
        "fix_mode": fix.get("max"),
    }


def summarize_ub482(
    data: dict[str, Any],
    truth_lla: tuple[float, float, float] | None = None,
) -> dict[str, Any]:
    nmea = data.get("nmea") or {}
    err = data.get("error") or {}
    truth = data.get("truth") or {}
    gsv = nmea.get("gsv") or {}
    systems = {
        str(k): {"visible": len(v) if isinstance(v, list) else int(v or 0)}
        for k, v in gsv.items()
    }
    err_3d = _float_or_none(err.get("error_3d_m"))
    east = _float_or_none(err.get("east_m"))
    north = _float_or_none(err.get("north_m"))
    err_h = (
        round((east * east + north * north) ** 0.5, 2)
        if east is not None and north is not None
        else None
    )
    if err_3d is None and truth_lla is not None:
        err_h, err_3d = _compute_enu(
            nmea.get("lat"),
            nmea.get("lon"),
            nmea.get("alt"),
            truth_lla,
        )
    # A dynamic truth run is authoritative: report its P95 rather than a single
    # static snapshot so Mi 10 and UB482 rows use the same statistic.
    p95_h = _float_or_none(truth.get("p95_horizontal_m"))
    p95_3d = _float_or_none(truth.get("p95_3d_m"))
    if p95_h is not None:
        err_h = p95_h
    if p95_3d is not None:
        err_3d = p95_3d
    ttff = _float_or_none(data.get("ttff_s")) or (
        _float_or_none(data.get("elapsed_s")) if data.get("passed") else None
    )
    dynamic = None
    if truth:
        dynamic = {
            "matched_epochs": truth.get("matched"),
            "displacement_m": _float_or_none(truth.get("displacement_m")),
            "p50_horizontal_m": _float_or_none(truth.get("p50_horizontal_m")),
            "p95_horizontal_m": p95_h,
            "p95_3d_m": p95_3d,
            "max_horizontal_m": _float_or_none(truth.get("max_horizontal_m")),
            "speed_rmse_mps": _float_or_none(truth.get("speed_rmse_mps")),
            "max_speed_error_mps": _float_or_none(truth.get("max_speed_error_mps")),
            "outage_gap_epochs": truth.get("outage_gap_epochs"),
            "reacq_s": _float_or_none(truth.get("reacq_s")),
            "passed": bool(truth.get("passed")),
        }
    return {
        "receiver": "Unicore UB482",
        "passed": bool(data.get("passed")),
        "ttff_s": ttff,
        "used_svs": nmea.get("used"),
        "visible_svs": nmea.get("visible"),
        "cn0_max_dbhz": _float_or_none(nmea.get("cn0_max")),
        "cn0_avg_dbhz": _float_or_none(nmea.get("cn0_avg")),
        "horizontal_error_m": err_h,
        "error_3d_m": err_3d,
        "systems": systems,
        "fix_type": nmea.get("fix_type"),
        "dynamic": dynamic,
    }


def compare_reports(
    phone_data: dict[str, Any] | None = None,
    ub482_data: dict[str, Any] | None = None,
    truth_lla: tuple[float, float, float] | None = None,
) -> dict[str, Any]:
    if phone_data is None and ub482_data is None:
        raise ValueError("at least one of phone_data or ub482_data must be provided")
    rows: list[dict[str, Any]] = []
    phone_summary = summarize_phone(phone_data, truth_lla) if phone_data is not None else None
    ub482_summary = summarize_ub482(ub482_data, truth_lla) if ub482_data is not None else None
    if phone_summary is not None:
        rows.append(phone_summary)
    if ub482_summary is not None:
        rows.append(ub482_summary)
    passed = all(r["passed"] for r in rows)
    delta: dict[str, Any] = {}
    if phone_summary and ub482_summary:
        if (
            phone_summary["error_3d_m"] is not None
            and ub482_summary["error_3d_m"] is not None
        ):
            delta["error_3d_diff_m"] = round(
                phone_summary["error_3d_m"] - ub482_summary["error_3d_m"], 2
            )
        if (
            phone_summary["cn0_max_dbhz"] is not None
            and ub482_summary["cn0_max_dbhz"] is not None
        ):
            delta["cn0_max_diff_dbhz"] = round(
                phone_summary["cn0_max_dbhz"] - ub482_summary["cn0_max_dbhz"], 2
            )
    return {
        "passed": passed,
        "receivers": rows,
        "phone": phone_summary,
        "ub482": ub482_summary,
        "delta": delta,
    }


def render_markdown(summary: dict[str, Any]) -> str:
    def _fmt(val: Any, suffix: str = "") -> str:
        return "—" if val is None else f"{val}{suffix}"

    lines = [
        "# Dual-Receiver Verification Comparison",
        "",
        f"Overall: **{'PASS' if summary['passed'] else 'FAIL'}**",
        "",
        "| Receiver | Result | TTFF (s) | Used / Visible | Max C/N0 (dB-Hz) | 3D Error (m) | Systems |",
        "|---|---|---:|---:|---:|---:|---|",
    ]
    for row in summary["receivers"]:
        sys_str = ", ".join(sorted(row["systems"])) or "—"
        used_vis = f"{_fmt(row.get('used_svs'))}/{_fmt(row.get('visible_svs'))}"
        lines.append(
            "| {rx} | {res} | {ttff} | {uv} | {cn0} | {err} | {sys} |".format(
                rx=row["receiver"],
                res="PASS" if row["passed"] else "FAIL",
                ttff=_fmt(row.get("ttff_s")),
                uv=used_vis,
                cn0=_fmt(row.get("cn0_max_dbhz")),
                err=_fmt(row.get("error_3d_m")),
                sys=sys_str,
            )
        )
    delta = summary.get("delta") or {}
    if delta:
        lines += ["", "## Receiver Deltas (Mi 10 - UB482)", ""]
        if "error_3d_diff_m" in delta:
            lines.append(f"- 3D error delta: `{delta['error_3d_diff_m']:+.2f} m`")
        if "p95_horizontal_diff_m" in delta:
            lines.append(
                f"- P95 horizontal delta: `{delta['p95_horizontal_diff_m']:+.2f} m`"
            )
        if "cn0_max_diff_dbhz" in delta:
            lines.append(f"- Max C/N0 delta: `{delta['cn0_max_diff_dbhz']:+.2f} dB-Hz`")
    dynamic_rows = [row for row in summary["receivers"] if row.get("dynamic")]
    if dynamic_rows:
        lines += [
            "",
            "## Dynamic Route (against truth.csv)",
            "",
            "| Receiver | Matched | Displacement (m) | P50 (m) | P95 (m) | P95 3D (m) | Speed RMSE (m/s) | Outage gap | Reacq (s) |",
            "|---|---:|---:|---:|---:|---:|---:|---:|---:|",
        ]
        for row in dynamic_rows:
            dyn = row["dynamic"]
            lines.append(
                "| {rx} | {m} | {d} | {p50} | {p95} | {p953} | {rmse} | {gap} | {reacq} |".format(
                    rx=row["receiver"],
                    m=_fmt(dyn.get("matched_epochs")),
                    d=_fmt(dyn.get("displacement_m")),
                    p50=_fmt(dyn.get("p50_horizontal_m")),
                    p95=_fmt(dyn.get("p95_horizontal_m")),
                    p953=_fmt(dyn.get("p95_3d_m")),
                    rmse=_fmt(dyn.get("speed_rmse_mps")),
                    gap=_fmt(dyn.get("outage_gap_epochs")),
                    reacq=_fmt(dyn.get("reacq_s")),
                )
            )
    lines.append("")
    return "\n".join(lines)


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(description="Compare Mi 10 and UB482 verification JSON reports")
    p.add_argument("--phone", type=Path, help="GNSScope / phone_validate JSON report path")
    p.add_argument("--ub482", type=Path, help="receiver_probe ub482 JSON report path")
    p.add_argument("--truth-lat", type=float, default=None)
    p.add_argument("--truth-lon", type=float, default=None)
    p.add_argument("--truth-alt", type=float, default=10.0)
    p.add_argument("--out-json", type=Path, default=None)
    p.add_argument("--out-md", type=Path, default=None)
    return p


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if args.phone is None and args.ub482 is None:
        print("error: provide --phone and/or --ub482", file=sys.stderr)
        return 2
    truth_lla = (
        (args.truth_lat, args.truth_lon, args.truth_alt)
        if args.truth_lat is not None and args.truth_lon is not None
        else None
    )
    phone_data = json.loads(args.phone.read_text(encoding="utf-8")) if args.phone else None
    ub482_data = json.loads(args.ub482.read_text(encoding="utf-8")) if args.ub482 else None
    report = compare_reports(phone_data, ub482_data, truth_lla=truth_lla)
    md = render_markdown(report)
    if args.out_json:
        args.out_json.parent.mkdir(parents=True, exist_ok=True)
        args.out_json.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    if args.out_md:
        args.out_md.parent.mkdir(parents=True, exist_ok=True)
        args.out_md.write_text(md, encoding="utf-8")
    print(md)
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
