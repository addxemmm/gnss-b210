#!/usr/bin/env python3
"""Benchmark cold-start TTFF and post-fix horizontal accuracy from GNSScope logs.

One GNSScope NDJSON session contains a ``type=session_start`` header and one
``type=state`` record per second (see ``../gnsscope/docs/LOGGING.md``).  This
script derives two numbers per capture:

* **TTFF** — seconds from an anchor UTC to the first valid 3-D fix.
* **hAcc** — P50/P90/Max horizontal accuracy over a stable window
  (default 30 s) that starts at the first fix.

The accuracy values come from the phone-reported ``location.hacc_m``
(``Location.getAccuracy()``).  If that key is absent the loader also accepts a
top-level ``hacc_m``, ``accuracy_m`` or ``accuracy`` number; when none of them
exist the statistics are reported as ``null`` with an explicit reason instead
of a synthetic value.

Fix rule: a state counts as a 3-D fix when its ``fix`` field is ``>= 3``
(GNSScope reports 3 for >= 4 satellites in the solution).  Only when ``fix`` is
absent do we fall back to ``solution == "3d"`` and then to
``location_fix``/``gga_fix``, matching ``receiver_probe.PhoneStats`` semantics.

Anchor rule: ``--start`` wins; otherwise the ``session_start`` UTC is used;
otherwise the UTC of the first timed ``state`` record.  The choice is reported
per session as ``anchor_source``.

Examples
--------
    python ttff_bench.py --log ../gnss_logs --tag gps_l1_20261128 \
        --start "2026-11-28 09:00:00 UTC" --json-out ttff.json --csv-out ttff.csv
    python ttff_bench.py --log ../gnss_logs --stable-s 30

Exit code 0 means every selected session produced a fix (and stayed within
``--max-ttff-s`` when given), 1 means at least one session failed.
"""

from __future__ import annotations

import argparse
import csv
import json
import math
import sys
from collections.abc import Iterable, Sequence
from dataclasses import dataclass, field
from datetime import UTC, datetime, timedelta
from pathlib import Path

import receiver_probe

HACC_FIELDS = ("hacc_m", "accuracy_m", "accuracy")
HACC_FIELD_HINT = "location.hacc_m, hacc_m, accuracy_m or accuracy"
FIX_RULE = (
    "fix>=3; else solution=='3d'; else location_fix or gga_fix (only when fix is absent)"
)

STATUS_FIXED = "fixed"
STATUS_NO_FIX = "no_fix"
STATUS_NO_ANCHOR = "no_anchor"
STATUS_NO_FIX_TIME = "no_fix_time"
STATUS_EMPTY = "empty"

CSV_COLUMNS = (
    "tag",
    "log",
    "anchor_source",
    "anchor_utc",
    "first_fix_utc",
    "ttff_s",
    "fix",
    "used",
    "cn0_max",
    "lat",
    "lon",
    "hacc_source",
    "hacc_samples",
    "hacc_window_s",
    "hacc_p50_m",
    "hacc_p90_m",
    "hacc_max_m",
    "status",
    "reason",
)


# --------------------------------------------------------------------------
# Small value helpers (JSON may carry nulls, strings or booleans anywhere)
# --------------------------------------------------------------------------


def _as_float(value: object) -> float | None:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return None
    out = float(value)
    return out if math.isfinite(out) else None


def _as_int(value: object) -> int | None:
    if isinstance(value, bool):
        return None
    if isinstance(value, int):
        return value
    if isinstance(value, float) and math.isfinite(value) and value.is_integer():
        return int(value)
    return None


def _as_bool(value: object) -> bool | None:
    return value if isinstance(value, bool) else None


def _as_text(value: object) -> str | None:
    if not isinstance(value, str):
        return None
    text = value.strip()
    return text or None


def parse_utc(value: str | datetime | None) -> datetime | None:
    """Parse an ISO-8601/UTC timestamp and normalise it to aware UTC.

    Reuses ``receiver_probe._parse_utc`` so that GNSScope's
    ``"2026-11-28 09:00:00 UTC"`` format, trailing ``Z`` and numeric offsets
    behave exactly like the rest of the probe scripts.  Naive values are
    treated as UTC.
    """
    if value is None:
        return None
    if isinstance(value, datetime):
        parsed = value if value.tzinfo is not None else value.replace(tzinfo=UTC)
        return parsed.astimezone(UTC)
    text = value.strip()
    if not text:
        return None
    parsed = receiver_probe._parse_utc(text)
    if parsed is None:
        # Tolerate a few hand-written --start spellings fromisoformat rejects.
        for pattern in ("%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S"):
            try:
                parsed = datetime.strptime(text, pattern).replace(tzinfo=UTC)
            except ValueError:
                continue
            break
    return parsed.astimezone(UTC) if parsed is not None else None


def percentile(values: Sequence[float], q: float) -> float | None:
    """Linear-interpolated percentile (numpy's default ``linear`` method)."""
    if not 0.0 <= q <= 1.0:
        raise ValueError(f"percentile fraction must be within [0, 1], got {q}")
    if not values:
        return None
    ordered = sorted(values)
    if len(ordered) == 1:
        return ordered[0]
    rank = (len(ordered) - 1) * q
    lower = math.floor(rank)
    upper = math.ceil(rank)
    if lower == upper:
        return ordered[lower]
    weight = rank - lower
    return ordered[lower] * (1.0 - weight) + ordered[upper] * weight


def _round(value: float | None, digits: int) -> float | None:
    return None if value is None else round(value, digits)


def _iso(value: datetime | None) -> str | None:
    return None if value is None else value.isoformat()


# --------------------------------------------------------------------------
# NDJSON parsing
# --------------------------------------------------------------------------


@dataclass(frozen=True)
class StateSample:
    """One ``type=state`` record reduced to the fields this benchmark needs."""

    utc: datetime | None
    utc_text: str | None
    fix: int | None
    used: int | None
    cn0_max: float | None
    solution: str | None
    location_fix: bool | None
    gga_fix: bool | None
    lat: float | None
    lon: float | None
    hacc_m: float | None
    hacc_field: str | None


@dataclass
class SessionCapture:
    path: Path
    tag: str | None = None
    started_utc: datetime | None = None
    states: list[StateSample] = field(default_factory=list)


def _hacc_from(record: dict, location: dict) -> tuple[float | None, str | None]:
    for container, prefix in ((location, "location."), (record, "")):
        for key in HACC_FIELDS:
            value = _as_float(container.get(key))
            if value is not None and value >= 0.0:
                return value, prefix + key
    return None, None


def parse_state(record: dict) -> StateSample:
    location = record.get("location")
    if not isinstance(location, dict):
        location = {}
    utc_text = (
        _as_text(record.get("utc"))
        or _as_text(location.get("time_utc"))
        or _as_text(record.get("nmea_utc"))
    )
    hacc, hacc_field = _hacc_from(record, location)
    return StateSample(
        utc=parse_utc(utc_text),
        utc_text=utc_text,
        fix=_as_int(record.get("fix")),
        used=_as_int(record.get("used")),
        cn0_max=_as_float(record.get("cn0_max")),
        solution=_as_text(record.get("solution")),
        location_fix=_as_bool(record.get("location_fix")),
        gga_fix=_as_bool(record.get("gga_fix")),
        lat=_as_float(location.get("lat")),
        lon=_as_float(location.get("lon")),
        hacc_m=hacc,
        hacc_field=hacc_field,
    )


def is_3d_fix(sample: StateSample) -> bool:
    """Return True for a state that should start/continue the TTFF fix clock."""
    if sample.fix is not None:
        return sample.fix >= 3
    if sample.solution is not None:
        return sample.solution.lower() == "3d"
    return bool(sample.location_fix) or bool(sample.gga_fix)


def load_session(path: Path) -> SessionCapture:
    capture = SessionCapture(path=path)
    with path.open(encoding="utf-8", errors="replace") as handle:
        for line in handle:
            line = line.strip()
            if not line:
                continue
            try:
                record = json.loads(line)
            except json.JSONDecodeError:
                continue
            if not isinstance(record, dict):
                continue
            kind = record.get("type")
            if kind == "session_start":
                tag = _as_text(record.get("tag"))
                if tag is not None:
                    capture.tag = tag
                if capture.started_utc is None:
                    capture.started_utc = parse_utc(_as_text(record.get("utc")))
            elif kind == "state":
                capture.states.append(parse_state(record))
    return capture


# --------------------------------------------------------------------------
# Metrics
# --------------------------------------------------------------------------


@dataclass
class HaccStats:
    window_s: float = 30.0
    source: str | None = None
    values_m: list[float] = field(default_factory=list)
    reason: str | None = None

    @property
    def samples(self) -> int:
        return len(self.values_m)

    @property
    def p50_m(self) -> float | None:
        return percentile(self.values_m, 0.5)

    @property
    def p90_m(self) -> float | None:
        return percentile(self.values_m, 0.9)

    @property
    def max_m(self) -> float | None:
        return max(self.values_m) if self.values_m else None

    def as_dict(self) -> dict:
        return {
            "source": self.source,
            "samples": self.samples,
            "window_s": _round(self.window_s, 3),
            "p50_m": _round(self.p50_m, 2),
            "p90_m": _round(self.p90_m, 2),
            "max_m": _round(self.max_m, 2),
            "reason": self.reason,
        }


@dataclass
class SessionResult:
    log: str
    tag: str | None
    anchor_source: str
    anchor_utc: datetime | None
    first_fix: StateSample | None
    ttff_s: float | None
    hacc: HaccStats
    status: str
    reason: str | None = None

    def as_dict(self) -> dict:
        first = self.first_fix
        return {
            "log": self.log,
            "tag": self.tag,
            "anchor_source": self.anchor_source,
            "anchor_utc": _iso(self.anchor_utc),
            "first_fix_utc": _iso(first.utc if first is not None else None),
            "ttff_s": _round(self.ttff_s, 3),
            "first_fix": (
                None
                if first is None
                else {
                    "fix": first.fix,
                    "used": first.used,
                    "cn0_max": _round(first.cn0_max, 1),
                    "lat": first.lat,
                    "lon": first.lon,
                }
            ),
            "hacc": self.hacc.as_dict(),
            "status": self.status,
            "reason": self.reason,
        }


def resolve_anchor(
    capture: SessionCapture, start: datetime | None
) -> tuple[datetime | None, str]:
    if start is not None:
        return start, "cli"
    if capture.started_utc is not None:
        return capture.started_utc, "session_start"
    for sample in capture.states:
        if sample.utc is not None:
            return sample.utc, "first_state"
    return None, "none"


def _find_first_fix(states: Sequence[StateSample]) -> int | None:
    for index, sample in enumerate(states):
        if is_3d_fix(sample):
            return index
    return None


def hacc_window(
    states: Sequence[StateSample],
    first_fix_index: int,
    fix_utc: datetime | None,
    stable_s: float,
) -> HaccStats:
    """Collect hAcc samples from 3-D-fix states inside the stable window."""
    stats = HaccStats(window_s=stable_s)
    if fix_utc is None:
        stats.reason = "first fix has no UTC timestamp"
        return stats

    window_end = fix_utc + timedelta(seconds=stable_s)
    fields: set[str] = set()
    skipped_non_fix = 0
    skipped_untimed = 0
    for sample in states[first_fix_index:]:
        if sample.hacc_m is not None and sample.hacc_field is not None:
            fields.add(sample.hacc_field)
        if sample.utc is None:
            skipped_untimed += 1
            continue
        if sample.utc < fix_utc or sample.utc > window_end:
            continue
        if not is_3d_fix(sample):
            skipped_non_fix += 1
            continue
        if sample.hacc_m is not None:
            stats.values_m.append(sample.hacc_m)

    if fields:
        stats.source = "+".join(sorted(fields))
    if not stats.values_m:
        if stats.source is None:
            stats.reason = f"no hAcc field on post-fix states (tried {HACC_FIELD_HINT})"
        elif skipped_non_fix:
            stats.reason = "no 3D-fix state with hAcc inside the stable window"
        elif skipped_untimed:
            stats.reason = "post-fix states have no UTC timestamp"
        else:
            stats.reason = "no post-fix state inside the stable window"
    return stats


def summarize_session(
    capture: SessionCapture, start: datetime | None, stable_s: float
) -> SessionResult:
    anchor, anchor_source = resolve_anchor(capture, start)
    fix_index = _find_first_fix(capture.states)
    first = capture.states[fix_index] if fix_index is not None else None

    result = SessionResult(
        log=capture.path.name,
        tag=capture.tag,
        anchor_source=anchor_source,
        anchor_utc=anchor,
        first_fix=first,
        ttff_s=None,
        hacc=HaccStats(window_s=stable_s),
        status=STATUS_EMPTY,
    )

    if not capture.states:
        result.reason = "no state records"
        return result
    if first is None or fix_index is None:
        result.status = STATUS_NO_FIX
        result.reason = f"no state satisfying the fix rule ({FIX_RULE})"
        return result
    if anchor is None:
        result.status = STATUS_NO_ANCHOR
        result.reason = "no --start, session_start UTC or state UTC to anchor TTFF"
        result.hacc = hacc_window(capture.states, fix_index, first.utc, stable_s)
        return result
    if first.utc is None:
        result.status = STATUS_NO_FIX_TIME
        result.reason = "first fix has no UTC timestamp"
        result.hacc = hacc_window(capture.states, fix_index, None, stable_s)
        return result

    result.status = STATUS_FIXED
    result.ttff_s = (first.utc - anchor).total_seconds()
    result.hacc = hacc_window(capture.states, fix_index, first.utc, stable_s)
    if result.ttff_s < 0.0:
        result.reason = "first fix precedes the anchor (clock skew or wrong --start)"
    return result


def _ttff_stats(values: Sequence[float]) -> dict | None:
    if not values:
        return None
    return {
        "n": len(values),
        "p50": _round(percentile(values, 0.5), 3),
        "p90": _round(percentile(values, 0.9), 3),
        "min": _round(min(values), 3),
        "max": _round(max(values), 3),
    }


def _hacc_stats(values: Sequence[float]) -> dict | None:
    if not values:
        return None
    return {
        "samples": len(values),
        "p50_m": _round(percentile(values, 0.5), 2),
        "p90_m": _round(percentile(values, 0.9), 2),
        "max_m": _round(max(values), 2),
    }


def build_summary(
    results: Sequence[SessionResult],
    tag: str | None,
    start: datetime | None,
    stable_s: float,
) -> dict:
    counts = {
        STATUS_FIXED: 0,
        STATUS_NO_FIX: 0,
        STATUS_NO_ANCHOR: 0,
        STATUS_NO_FIX_TIME: 0,
        STATUS_EMPTY: 0,
    }
    ttff_values: list[float] = []
    hacc_values: list[float] = []
    for result in results:
        counts[result.status] = counts.get(result.status, 0) + 1
        if result.ttff_s is not None:
            ttff_values.append(result.ttff_s)
        hacc_values.extend(result.hacc.values_m)

    total = len(results)
    return {
        "generated_utc": datetime.now(UTC).isoformat(),
        "tag": tag,
        "start": _iso(start),
        "stable_s": _round(stable_s, 3),
        "fix_rule": FIX_RULE,
        "hacc_field": HACC_FIELD_HINT,
        "sessions": [result.as_dict() for result in results],
        "aggregate": {
            "sessions": total,
            "fixed": counts[STATUS_FIXED],
            "no_fix": counts[STATUS_NO_FIX],
            "no_anchor": counts[STATUS_NO_ANCHOR],
            "no_fix_time": counts[STATUS_NO_FIX_TIME],
            "empty": counts[STATUS_EMPTY],
            "success_rate": round(counts[STATUS_FIXED] / total, 3) if total else 0.0,
            "ttff_s": _ttff_stats(ttff_values),
            "hacc_m": _hacc_stats(hacc_values),
        },
    }


# --------------------------------------------------------------------------
# Output
# --------------------------------------------------------------------------


def write_json(summary: dict, path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        json.dumps(summary, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
        newline="\n",
    )


def write_csv(results: Iterable[SessionResult], path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="") as handle:
        writer = csv.writer(handle, lineterminator="\n")
        writer.writerow(CSV_COLUMNS)
        for result in results:
            first = result.first_fix
            writer.writerow(
                [
                    result.tag or "",
                    result.log,
                    result.anchor_source,
                    _iso(result.anchor_utc) or "",
                    _iso(first.utc if first is not None else None) or "",
                    _round(result.ttff_s, 3),
                    first.fix if first is not None else None,
                    first.used if first is not None else None,
                    _round(first.cn0_max, 1) if first is not None else None,
                    first.lat if first is not None else None,
                    first.lon if first is not None else None,
                    result.hacc.source or "",
                    result.hacc.samples,
                    _round(result.hacc.window_s, 3),
                    _round(result.hacc.p50_m, 2),
                    _round(result.hacc.p90_m, 2),
                    _round(result.hacc.max_m, 2),
                    result.status,
                    result.reason or "",
                ]
            )


def _print_result(result: SessionResult) -> None:
    ttff = "-" if result.ttff_s is None else f"{result.ttff_s:.1f}"
    hacc = result.hacc
    if hacc.values_m:
        accuracy = (
            f"P50={hacc.p50_m:.2f} P90={hacc.p90_m:.2f} "
            f"Max={hacc.max_m:.2f} m ({hacc.samples} samples, "
            f"{hacc.source or '?'})"
        )
    else:
        accuracy = f"- ({hacc.reason or 'no samples'})"
    tag = f" tag={result.tag}" if result.tag else ""
    anchor = _iso(result.anchor_utc) or "-"
    print(
        f"session {result.log}{tag}  anchor={result.anchor_source} @ {anchor}  "
        f"TTFF={ttff} s  hAcc {accuracy}  [{result.status}]"
    )
    if result.reason and result.status == STATUS_FIXED:
        print(f"  note: {result.reason}")


# --------------------------------------------------------------------------
# CLI
# --------------------------------------------------------------------------


def _positive_float(text: str) -> float:
    try:
        value = float(text)
    except ValueError:
        raise argparse.ArgumentTypeError(f"not a number: {text}") from None
    if value <= 0.0:
        raise argparse.ArgumentTypeError("must be > 0")
    return value


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--log",
        nargs="+",
        required=True,
        metavar="PATH",
        help="one or more GNSScope *.ndjson files or directories",
    )
    parser.add_argument(
        "--tag", help="only sessions whose session_start tag matches this value"
    )
    parser.add_argument(
        "--start",
        help='TTFF anchor UTC, e.g. "2026-11-28 09:00:00 UTC" or ISO-8601',
    )
    parser.add_argument(
        "--stable-s",
        type=_positive_float,
        default=30.0,
        help="post-fix hAcc averaging window in seconds (default 30)",
    )
    parser.add_argument("--json-out", type=Path, help="write the summary JSON here")
    parser.add_argument("--csv-out", type=Path, help="write one CSV row per session")
    parser.add_argument(
        "--max-ttff-s",
        type=_positive_float,
        help="fail sessions whose TTFF exceeds this many seconds",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    start = None
    if args.start is not None:
        start = parse_utc(args.start)
        if start is None:
            raise SystemExit(f"invalid --start timestamp: {args.start!r}")

    paths = receiver_probe.phone_files(args.log)
    captures = [load_session(path) for path in paths]
    if args.tag is not None:
        seen = sorted({capture.tag for capture in captures if capture.tag})
        captures = [capture for capture in captures if capture.tag == args.tag]
        if not captures:
            raise SystemExit(
                f"no session tagged {args.tag!r}; seen tags: {', '.join(seen) or 'none'}"
            )

    results = [summarize_session(capture, start, args.stable_s) for capture in captures]
    for result in results:
        _print_result(result)

    summary = build_summary(results, args.tag, start, args.stable_s)
    aggregate = summary["aggregate"]
    print(
        f"aggregate: {aggregate['fixed']}/{aggregate['sessions']} fixed  "
        f"success_rate={aggregate['success_rate']:.3f}  "
        f"TTFF={aggregate['ttff_s']}  hAcc={aggregate['hacc_m']}"
    )

    passed = bool(results) and aggregate["fixed"] == aggregate["sessions"]
    if passed and args.max_ttff_s is not None:
        for result in results:
            if result.ttff_s is None or result.ttff_s > args.max_ttff_s:
                passed = False

    print(json.dumps(summary, ensure_ascii=False, separators=(",", ":")))

    if args.json_out is not None:
        write_json(summary, args.json_out)
        print(f"report: {args.json_out}")
    if args.csv_out is not None:
        write_csv(results, args.csv_out)
        print(f"csv: {args.csv_out}")

    print("RESULT:", "PASS" if passed else "FAIL")
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main())
