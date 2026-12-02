#!/usr/bin/env python3
"""Render PROGRESS_TABLE.html and PROGRESS_TABLE.md from docs/tracking/status.json.

docs/tracking/status.json is the single source of truth (SSOT) for project
signal readiness, milestones, and chronological validation logs. Never edit the
generated PROGRESS_TABLE.html or PROGRESS_TABLE.md by hand.

Usage:
    python python/render_progress.py          # regenerate both tables
    python python/render_progress.py --check  # exit 0 iff disk matches generated
"""

from __future__ import annotations

import argparse
import html
import json
import sys
from dataclasses import dataclass
from pathlib import Path

VALID_STATUSES = ("pass", "partial", "fail", "na")
VALID_REASONS = ("rx", "tx", "both")
REQUIRED_TOP_KEYS = ("schema", "updated_at", "git_baseline", "devices", "test_counts", "signals", "milestones", "changelog")
REQUIRED_SIGNAL_KEYS = (
    "index",
    "id",
    "name",
    "constellation",
    "freq_mhz",
    "min_fs_msps",
    "mcr_mhz",
    "code",
    "self_check",
    "gnss_sdr",
    "ub482",
    "phone",
    "summary",
    "next_action",
)

BADGE_MAP = {
    "pass": ("ok", "✅"),
    "partial": ("part", "🟡"),
    "fail": ("no", "⛔"),
    "na": ("na-rx", "接收端不支持"),
}

MD_SYMBOL_MAP = {
    "pass": "✅",
    "partial": "🟡",
    "fail": "⛔",
    "na": "—",
}

SYS_CLASS_MAP = {
    "GPS": "sys-gps",
    "Galileo": "sys-gal",
    "BeiDou": "sys-bds",
    "GLONASS": "sys-glo",
    "QZSS": "sys-qzs",
}


@dataclass(frozen=True)
class SummaryMetrics:
    total: int
    code_pass: int
    self_check_pass: int
    gnss_sdr_static_pass: int
    ub482_static_pass: int
    phone_static_pass: int
    phone_dynamic_pass: int


def validate_status(data: dict) -> SummaryMetrics:
    """Validate status.json structure and compute KPI summary metrics."""
    for key in REQUIRED_TOP_KEYS:
        if key not in data:
            raise ValueError(f"status.json missing required top-level key: {key}")

    signals = data["signals"]
    if not isinstance(signals, list) or len(signals) != 16:
        raise ValueError(f"Expected exactly 16 signals, got {len(signals) if isinstance(signals, list) else type(signals)}")

    seen_ids: set[str] = set()
    for sig in signals:
        for key in REQUIRED_SIGNAL_KEYS:
            if key not in sig:
                raise ValueError(f"Signal {sig.get('id', '?')} missing key: {key}")
        if sig["id"] in seen_ids:
            raise ValueError(f"Duplicate signal id: {sig['id']}")
        seen_ids.add(sig["id"])

        for field in ("code", "self_check"):
            if sig[field] not in VALID_STATUSES:
                raise ValueError(f"Signal {sig['id']}.{field} invalid status: {sig[field]}")

        for rx in ("gnss_sdr", "ub482", "phone"):
            block = sig[rx]
            for mode in ("static", "dynamic"):
                val = block.get(mode)
                if val not in VALID_STATUSES:
                    raise ValueError(f"Signal {sig['id']}.{rx}.{mode} invalid status: {val}")
                reason = block.get(f"{mode}_reason")
                if reason is not None and reason not in VALID_REASONS:
                    raise ValueError(f"Signal {sig['id']}.{rx}.{mode}_reason invalid reason: {reason}")

    if not data["milestones"]:
        raise ValueError("milestones must not be empty")
    for m in data["milestones"]:
        if m.get("status") not in VALID_STATUSES:
            raise ValueError(f"Milestone {m.get('id')} invalid status: {m.get('status')}")

    if not data["changelog"]:
        raise ValueError("changelog must not be empty")

    next_up = data.get("next_up", [])
    if not isinstance(next_up, list):
        raise ValueError("next_up must be a list")
    for item in next_up:
        for k in ("id", "priority", "title", "detail"):
            if k not in item:
                raise ValueError(f"next_up item missing key: {k}")

    return SummaryMetrics(
        total=len(signals),
        code_pass=sum(1 for s in signals if s["code"] == "pass"),
        self_check_pass=sum(1 for s in signals if s["self_check"] == "pass"),
        gnss_sdr_static_pass=sum(1 for s in signals if s["gnss_sdr"]["static"] == "pass"),
        ub482_static_pass=sum(1 for s in signals if s["ub482"]["static"] == "pass"),
        phone_static_pass=sum(1 for s in signals if s["phone"]["static"] == "pass"),
        phone_dynamic_pass=sum(1 for s in signals if s["phone"]["dynamic"] == "pass"),
    )


def _esc(val: object) -> str:
    return html.escape(str(val), quote=True)


def _md_cell(block: dict, which: str) -> str:
    """Markdown cell with the same RX/TX limitation labels as the HTML badges."""
    status = block[which]
    reason = block.get(f"{which}_reason")
    parts = [MD_SYMBOL_MAP[status]]
    if status == "na":
        parts.append({"tx": "发送端受限", "both": "收发均受限"}.get(reason or "", "接收端不支持"))
    elif status == "partial" and reason == "tx":
        parts.append("单LO受限")
    note = block.get(f"{which}_note", "")
    if note:
        parts.append(note)
    return " ".join(parts)


def _status_badge_html(status: str, reason: str | None = None) -> str:
    """Render status badge, clearly separating RX-unsupported vs TX-single-LO-limited."""
    if status == "na":
        if reason == "tx":
            return '<span class="tag na-tx" title="接收端硬件支持或可配合主频捕获，受限于当前单台 B210 单 LO 无法并发/协同发射 (TX_LIMITED)">发送端受限</span>'
        if reason == "both":
            return '<span class="tag na-both" title="接收端与当前单 LO 发射端均存在限制 (RX_UNSUPPORTED + TX_LIMITED)">收发均受限</span>'
        return '<span class="tag na-rx" title="接收端硬件、授权或软件接收链不支持该信号 (RX_UNSUPPORTED)">接收端不支持</span>'
    if status == "partial" and reason == "tx":
        return (
            '<span class="tag part">🟡</span>'
            '<span class="micro micro-tx" title="受单台 USRP B210 单本振 (Single LO) 限制：不能同时发射主频+副频，需交接或暂无法并发 (TX_LIMITED)">单LO受限</span>'
        )
    cls, lbl = BADGE_MAP[status]
    return f'<span class="tag {cls}">{lbl}</span>'


def _duo_cell_html(block: dict) -> str:
    s_badge = _status_badge_html(block["static"], block.get("static_reason"))
    d_badge = _status_badge_html(block["dynamic"], block.get("dynamic_reason"))
    s_note = f'<small>{_esc(block.get("static_note", ""))}</small>' if block.get("static_note") else ""
    d_note = f'<small>{_esc(block.get("dynamic_note", ""))}</small>' if block.get("dynamic_note") else ""
    return (
        '<div class="duo">'
        f'<div class="line line-s"><span class="k">静</span>{s_badge}{s_note}</div>'
        f'<div class="line line-d"><span class="k">动</span>{d_badge}{d_note}</div>'
        "</div>"
    )


def _pct(num: int, denom: int) -> int:
    if denom <= 0:
        return 0
    return max(0, min(100, round(num * 100 / denom)))


def render_html(data: dict, metrics: SummaryMetrics) -> str:
    """Render interactive standalone HTML progress dashboard from status.json."""
    devices = data["devices"]
    tests = data["test_counts"]
    signals = data["signals"]
    ub482_pass_names = [s["name"] for s in signals if s["ub482"]["static"] == "pass"]
    ub482_supported = sum(1 for s in signals if s["ub482"]["static"] != "na")
    ub482_tx_limited = sum(
        1 for s in signals
        if s["ub482"]["static"] != "pass" and s["ub482"].get("static_reason") == "tx"
    )
    phone_pass_names = [s["name"] for s in signals if s["phone"]["static"] == "pass"]
    phone_rx_capable = sum(
        1 for s in signals
        if s["phone"]["static"] != "na" or s["phone"].get("static_reason") == "tx"
    )
    phone_tx_limited = sum(
        1 for s in signals
        if s["phone"]["static"] != "pass" and s["phone"].get("static_reason") == "tx"
    )
    ub482_pass_label = " · ".join(ub482_pass_names) if ub482_pass_names else "暂无"
    phone_pass_label = " / ".join(n.replace(" C/A", "") for n in phone_pass_names) if phone_pass_names else "暂无"
    milestones = data["milestones"]
    milestone_span = f"{milestones[0]['id']}–{milestones[-1]['id']}" if len(milestones) > 1 else milestones[0]["id"]

    chips = [
        devices["sdr"],
        devices["gnss_sdr"],
        devices["ub482"],
        devices["phone"],
        f'{metrics.total} 信号 · 基线 {_esc(data["git_baseline"])}',
        f'单测 Rust {tests["rust"]} / BE {tests["backend"]} / Py {tests["python"]} / Web {tests["web"]}',
    ]
    chip_html = "\n      ".join(f'<span class="chip">{_esc(c)}</span>' for c in chips)

    signal_rows = []
    for sig in signals:
        c_cls, c_lbl = BADGE_MAP[sig["code"]]
        sc_cls, sc_lbl = BADGE_MAP[sig["self_check"]]
        phone_st = sig["phone"]["static"]
        phone_dyn = sig["phone"]["dynamic"]
        ub_st = sig["ub482"]["static"]
        ub_dyn = sig["ub482"]["dynamic"]
        sdr_st = sig["gnss_sdr"]["static"]
        has_tx_limit = "1" if any(
            sig[rx].get(rk) == "tx"
            for rx in ("gnss_sdr", "ub482", "phone")
            for rk in ("static_reason", "dynamic_reason")
        ) else "0"
        has_rx_unsup = "1" if any(
            sig[rx].get(rk) == "rx"
            for rx in ("gnss_sdr", "ub482", "phone")
            for rk in ("static_reason", "dynamic_reason")
        ) else "0"
        sys_cls = SYS_CLASS_MAP.get(sig["constellation"], "sys-gps")
        signal_rows.append(
            f"""          <tr class="sig-row" data-sys="{_esc(sig['constellation'])}" data-phone="{_esc(phone_st)}" data-phone-dyn="{_esc(phone_dyn)}" data-ub482="{_esc(ub_st)}" data-ub482-dyn="{_esc(ub_dyn)}" data-sdr="{_esc(sdr_st)}" data-tx-limited="{has_tx_limit}" data-rx-unsupported="{has_rx_unsup}">
            <td class="num">{sig['index']}</td>
            <td class="left"><div class="signal">{_esc(sig['name'])}</div><div class="meta-line"><span class="sys-pill {sys_cls}">{_esc(sig['constellation'])}</span><span class="freq-inline">{_esc(sig['freq_mhz'])} MHz</span></div><div class="sys">min {_esc(sig['min_fs_msps'])} Msps · MCR {_esc(sig['mcr_mhz'])}</div></td>
            <td><span class="tag {c_cls}">{c_lbl}</span></td>
            <td><span class="tag {sc_cls}">{sc_lbl}</span></td>
            <td>{_duo_cell_html(sig['gnss_sdr'])}</td>
            <td>{_duo_cell_html(sig['ub482'])}</td>
            <td>{_duo_cell_html(sig['phone'])}</td>
            <td class="note"><div class="summary-txt">{_esc(sig['summary'])}</div><div class="next-line"><span class="next-k">下一步</span><span class="next">{_esc(sig['next_action'])}</span></div></td>
          </tr>"""
        )

    milestone_rows = []
    for m in data["milestones"]:
        m_cls, m_lbl = BADGE_MAP[m["status"]]
        milestone_rows.append(
            f"""          <tr>
            <td class="num"><b>{_esc(m['id'])}</b> · {_esc(m['priority'])}</td>
            <td class="left"><b>{_esc(m['title'])}</b><br><span class="next">{_esc(m.get('note', ''))}</span></td>
            <td class="note">{_esc(m['acceptance'])}</td>
            <td><span class="tag {m_cls}">{m_lbl}</span></td>
          </tr>"""
        )

    changelog_rows = []
    for entry in data["changelog"]:
        changelog_rows.append(
            f"""          <tr>
            <td class="num">{_esc(entry['date'])}</td>
            <td class="left"><b>{_esc(entry['item'])}</b></td>
            <td>{_esc(entry['mode'])}</td>
            <td class="note">{_esc(entry['result'])}</td>
          </tr>"""
        )

    next_up_cards = []
    for item in data.get("next_up", []):
        next_up_cards.append(
            f"""      <div class="next-item">
        <div class="ntop"><span class="tag part">{_esc(item['id'])} · {_esc(item['priority'])}</span><span>{_esc(item['title'])}</span></div>
        <div class="ndet">{_esc(item['detail'])}</div>
      </div>"""
        )
    next_up_section = (
        f"""
  <section class="card">
    <div class="card-head">
      <h2>当前立即可执行的下一步（Next Up · 任意 Agent 接手入口）</h2>
      <div class="sub">每次完成功能或实测后必须同步 <code>EVIDENCE_LOG.md</code> + <code>BACKLOG.md</code> + <code>status.json</code> → 重跑 <code>render_progress.py --check</code></div>
    </div>
    <div class="next-grid">
{chr(10).join(next_up_cards)}
    </div>
  </section>"""
        if next_up_cards
        else ""
    )

    return f"""<!DOCTYPE html>
<!-- AUTO-GENERATED FROM docs/tracking/status.json BY python/render_progress.py. DO NOT EDIT DIRECTLY. -->
<html lang="zh-CN">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>GNSS-B210 开发 / 适配 / 验证总表</title>
<style>
  :root {{
    --bg: #f4f7fb; --card: #ffffff; --ink: #0f172a; --muted: #64748b;
    --line: #e2e8f0; --head: #0f172a; --accent: #2563eb;
    --ok-bg: #dcfce7; --ok-ink: #166534; --part-bg: #fef3c7; --part-ink: #92400e;
    --no-bg: #fee2e2; --no-ink: #991b1b; --na-bg: #e2e8f0; --na-ink: #475569;
  }}
  * {{ box-sizing: border-box; }}
  html, body {{ overflow-x: clip; }}
  body {{
    margin: 0; background: linear-gradient(180deg, #eef4ff 0, var(--bg) 260px);
    color: var(--ink); font-family: "Segoe UI", "PingFang SC", "Microsoft YaHei", system-ui, sans-serif;
    font-size: 13.5px; line-height: 1.5;
  }}
  .wrap {{ max-width: 1760px; margin: 0 auto; padding: 20px 16px 48px; }}
  header.hero {{
    background: linear-gradient(135deg, #0f172a 0%, #1e3a8a 55%, #0e7490 100%);
    color: #fff; border-radius: 20px; padding: 26px 28px;
    box-shadow: 0 18px 40px rgba(15, 23, 42, .18);
    display: flex; flex-wrap: wrap; gap: 18px; align-items: flex-end; justify-content: space-between;
  }}
  header.hero h1 {{ margin: 0; font-size: 26px; letter-spacing: .02em; }}
  header.hero p {{ margin: 8px 0 0; color: #c7d2fe; font-size: 13px; }}
  .hero-links {{ display: flex; flex-wrap: wrap; gap: 8px; margin-top: 10px; }}
  .hero-links a {{
    color: #fff; text-decoration: none; font-size: 12px; font-weight: 600;
    padding: 4px 10px; border-radius: 999px; background: rgba(255,255,255,.14);
    border: 1px solid rgba(255,255,255,.22);
  }}
  .hero-links a:hover {{ background: rgba(255,255,255,.25); }}
  .hero-meta {{ display: flex; flex-wrap: wrap; gap: 8px; max-width: 780px; }}
  .chip {{
    display: inline-flex; align-items: center; padding: 5px 10px; border-radius: 999px;
    background: rgba(255,255,255,.14); color: #e0e7ff; font-size: 12px;
    border: 1px solid rgba(255,255,255,.18); overflow-wrap: anywhere;
  }}
  .summary {{
    display: grid; grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
    gap: 14px; margin: 20px 0 22px;
  }}
  .stat {{
    background: var(--card); border: 1px solid var(--line); border-radius: 14px;
    padding: 15px 18px; box-shadow: 0 6px 18px rgba(15, 23, 42, .05);
  }}
  .stat .label {{ color: var(--muted); font-size: 12px; }}
  .stat .value {{ font-size: 26px; font-weight: 700; letter-spacing: -.02em; margin-top: 4px; }}
  .stat .hint {{ color: var(--muted); font-size: 12px; margin-top: 2px; }}
  .stat .bar {{
    height: 5px; background: #e2e8f0; border-radius: 999px; overflow: hidden; margin-top: 8px;
  }}
  .stat .bar > span {{ display: block; height: 100%; background: var(--accent); border-radius: 999px; }}
  .stat.accent {{ background: linear-gradient(135deg, #eff6ff, #ffffff); border-color: #bfdbfe; }}
  .next-grid {{
    display: grid; grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
    gap: 12px; padding: 16px 20px; background: #fcfdff;
  }}
  .next-item {{
    border: 1px solid var(--line); border-left: 4px solid var(--accent);
    border-radius: 10px; padding: 11px 14px; background: #fff;
  }}
  .next-item .ntop {{ display: flex; align-items: center; gap: 8px; font-weight: 700; font-size: 13px; }}
  .next-item .ndet {{ color: var(--muted); font-size: 12px; margin-top: 4px; }}
  .search-input {{
    margin-left: auto; border: 1px solid #cbd5e1; background: #fff; color: var(--ink);
    border-radius: 999px; padding: 5px 12px; font-size: 12px; min-width: 210px;
  }}
  .search-input:focus {{ outline: none; border-color: var(--accent); }}
  .card {{
    background: var(--card); border: 1px solid var(--line); border-radius: 16px;
    box-shadow: 0 8px 24px rgba(15, 23, 42, .06); overflow: hidden; margin-top: 22px;
  }}
  .card-head {{
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 12px; padding: 16px 20px; border-bottom: 1px solid var(--line);
    background: linear-gradient(180deg, #ffffff, #f8fafc);
  }}
  .card-head h2 {{ margin: 0; font-size: 17px; }}
  .card-head .sub {{ color: var(--muted); font-size: 12px; }}
  .filters {{
    display: flex; flex-wrap: wrap; gap: 8px; padding: 12px 20px;
    border-bottom: 1px solid var(--line); background: #f8fafc; align-items: center;
  }}
  .filters label {{ color: var(--muted); font-size: 12px; margin-right: 4px; }}
  .fbtn {{
    border: 1px solid #cbd5e1; background: #fff; color: #334155; border-radius: 999px;
    padding: 4px 11px; font-size: 12px; cursor: pointer; font-weight: 600;
  }}
  .fbtn.active {{ background: var(--accent); color: #fff; border-color: var(--accent); }}
  .table-scroll {{ width: 100%; }}
  table {{ width: 100%; border-collapse: separate; border-spacing: 0; table-layout: fixed; min-width: 0; }}
  thead th {{
    position: sticky; top: 0; z-index: 2; background: var(--head); color: #e2e8f0;
    font-size: 12px; font-weight: 600; padding: 9px 6px; text-align: center; line-height: 1.35;
    border-bottom: 1px solid #1e293b; overflow-wrap: anywhere;
  }}
  thead th.left {{ text-align: left; }}
  thead th .dev {{ color: #93c5fd; }}
  tbody td {{
    padding: 7px 6px; border-bottom: 1px solid var(--line);
    text-align: center; vertical-align: middle; background: #fff;
    font-size: 12.5px; overflow-wrap: anywhere; word-break: break-word;
  }}
  tbody td.left {{ text-align: left; }}
  tbody tr:nth-child(even) td {{ background: #f8fafc; }}
  tbody tr:hover td {{ background: #eff6ff; }}
  tbody tr:last-child td {{ border-bottom: 0; }}
  .num {{ color: var(--muted); font-variant-numeric: tabular-nums; }}
  .signal {{ font-weight: 650; line-height: 1.35; }}
  .freq-inline {{ color: var(--muted); font-size: 11px; font-weight: 500; margin-left: 3px; white-space: nowrap; }}
  .sys {{ color: var(--muted); font-size: 11px; line-height: 1.35; margin-top: 3px; }}
  .meta-line {{ display: flex; flex-wrap: wrap; align-items: center; gap: 4px; margin-top: 3px; }}
  .sys-pill {{
    display: inline-flex; align-items: center; padding: 1px 6px; border-radius: 999px;
    font-size: 10.5px; font-weight: 650; line-height: 1.4;
  }}
  .sys-gps {{ background: #dbeafe; color: #1d4ed8; }}
  .sys-gal {{ background: #ccfbf1; color: #0f766e; }}
  .sys-bds {{ background: #fef3c7; color: #b45309; }}
  .sys-glo {{ background: #e0e7ff; color: #4338ca; }}
  .sys-qzs {{ background: #d1fae5; color: #047857; }}
  .freq {{ font-variant-numeric: tabular-nums; }}
  .note {{ text-align: left; color: #334155; font-size: 12px; line-height: 1.48; overflow-wrap: anywhere; word-break: break-word; }}
  .summary-txt {{ font-weight: 600; color: #0f172a; }}
  .next-line {{
    display: flex; align-items: flex-start; gap: 5px; margin-top: 5px; padding-top: 5px;
    border-top: 1px dashed #e2e8f0;
  }}
  .next-k {{
    flex: 0 0 auto; font-size: 10px; font-weight: 700; color: #1d4ed8; background: #eff6ff;
    border: 1px solid #bfdbfe; border-radius: 4px; padding: 0 4px; line-height: 1.55; margin-top: 1px;
  }}
  .next {{ color: #475569; font-size: 11.5px; font-weight: 400; line-height: 1.42; }}
  .tag {{
    display: inline-flex; align-items: center; justify-content: center; min-width: 24px;
    padding: 1px 7px; border-radius: 999px; font-size: 11px; font-weight: 650;
    white-space: nowrap; line-height: 1.45; flex: 0 0 auto; cursor: help;
  }}
  .ok {{ background: var(--ok-bg); color: var(--ok-ink); }}
  .part {{ background: var(--part-bg); color: var(--part-ink); }}
  .no {{ background: var(--no-bg); color: var(--no-ink); }}
  .na {{ background: var(--na-bg); color: var(--na-ink); }}
  .na-rx {{ background: #f1f5f9; color: #475569; border: 1px dashed #cbd5e1; }}
  .na-tx {{ background: #ede9fe; color: #5b21b6; border: 1px solid #c4b5fd; }}
  .na-both {{ background: #fce7f3; color: #9d174d; border: 1px solid #f9a8d4; }}
  .micro {{
    display: inline-flex; align-items: center; padding: 0 5px; border-radius: 999px;
    font-size: 10px; font-weight: 650; line-height: 1.55; white-space: nowrap; flex: 0 0 auto; cursor: help;
  }}
  .micro-tx {{ background: #f3e8ff; color: #6d28d9; border: 1px solid #ddd6fe; }}
  .duo {{ display: flex; flex-direction: column; gap: 5px; align-items: stretch; }}
  .duo .line {{ display: flex; flex-wrap: wrap; align-items: center; gap: 4px; justify-content: flex-start; text-align: left; }}
  .duo .line-d {{ border-top: 1px dashed #e2e8f0; padding-top: 4px; }}
  .duo .k {{
    display: inline-flex; align-items: center; justify-content: center;
    width: 16px; height: 16px; flex: 0 0 16px; border-radius: 4px;
    background: #f1f5f9; color: #475569; font-size: 10px; font-weight: 700;
  }}
  .duo small {{
    flex: 1 1 88px; min-width: 0; color: #475569; font-size: 11px; line-height: 1.38;
    white-space: normal; overflow-wrap: anywhere; word-break: break-word; text-align: left;
  }}
  .legend-top {{
    display: flex; flex-wrap: wrap; gap: 10px 16px; padding: 10px 20px; align-items: center;
    font-size: 12px; color: #334155; background: #fbfdff; border-bottom: 1px solid var(--line);
  }}
  .legend-item {{ display: inline-flex; align-items: center; gap: 5px; }}
  .legend {{
    display: flex; flex-wrap: wrap; gap: 14px; padding: 14px 20px; color: var(--muted);
    font-size: 12px; border-top: 1px solid var(--line); background: #fbfdff;
  }}
  .foot {{ color: var(--muted); font-size: 12px; margin-top: 18px; }}
  .foot code {{ background: #e2e8f0; border-radius: 5px; padding: 1px 5px; }}
</style>
</head>
<body>
<div class="wrap">
  <header class="hero">
    <div>
      <h1>GNSS-B210 开发 / 适配 / 验证总表</h1>
      <p>SSOT 自动生成（<code>docs/tracking/status.json</code> → <code>python/render_progress.py</code>）· 最后更新 {_esc(data['updated_at'])}</p>
      <div class="hero-links">
        <a href="BACKLOG.md">任务卡 BACKLOG</a>
        <a href="../testing/EVIDENCE_LOG.md">实测证据 EVIDENCE_LOG</a>
        <a href="PROGRESS_TABLE.md">Markdown 镜像</a>
        <a href="../INDEX.md">文档总入口</a>
      </div>
    </div>
    <div class="hero-meta">
      {chip_html}
    </div>
  </header>

  <section class="summary">
    <div class="stat"><div class="label">代码实现</div><div class="value">{metrics.code_pass} / {metrics.total}</div><div class="hint">全部单系统信号</div><div class="bar"><span style="width:{_pct(metrics.code_pass, metrics.total)}%"></span></div></div>
    <div class="stat"><div class="label">自研自检</div><div class="value">{metrics.self_check_pass} / {metrics.total}</div><div class="hint">码 / 电文 / 相关峰</div><div class="bar"><span style="width:{_pct(metrics.self_check_pass, metrics.total)}%"></span></div></div>
    <div class="stat accent"><div class="label">GNSS-SDR 静态</div><div class="value">{metrics.gnss_sdr_static_pass} / {metrics.total}</div><div class="hint">文件级 PASS（另 {metrics.total - metrics.gnss_sdr_static_pass} 项无接收链）</div><div class="bar"><span style="width:{_pct(metrics.gnss_sdr_static_pass, metrics.total)}%"></span></div></div>
    <div class="stat"><div class="label">UB482 静态</div><div class="value">{metrics.ub482_static_pass} / {metrics.total}</div><div class="hint">已过：{_esc(ub482_pass_label)}（授权 {ub482_supported} 项，其中 {ub482_tx_limited} 项受单 LO 限制）</div><div class="bar"><span style="width:{_pct(metrics.ub482_static_pass, ub482_supported)}%"></span></div></div>
    <div class="stat"><div class="label">Mi 10 静态</div><div class="value">{metrics.phone_static_pass} / {metrics.total}</div><div class="hint">已过：{_esc(phone_pass_label)}（可收 {phone_rx_capable} 项，其中 {phone_tx_limited} 项受单 LO 限制）</div><div class="bar"><span style="width:{_pct(metrics.phone_static_pass, phone_rx_capable)}%"></span></div></div>
    <div class="stat"><div class="label">Mi 10 动态</div><div class="value">{metrics.phone_dynamic_pass} / {metrics.total}</div><div class="hint">4 信号全场景（600 s / 走停 / 900 s / TTFF）已通过</div><div class="bar"><span style="width:{_pct(metrics.phone_dynamic_pass, 4)}%"></span></div></div>
  </section>
{next_up_section}

  <section class="card">
    <div class="card-head">
      <h2>信号矩阵：代码 → GNSS-SDR / UB482 / Mi 10（静 · 动）</h2>
      <div class="sub">每格：上行 = 静（静态），下行 = 动（动态） · 当前显示 <span id="visible-count">{metrics.total}</span> / {metrics.total}</div>
    </div>
    <div class="filters">
      <label>星座：</label>
      <button class="fbtn active" data-filter-sys="ALL">全部</button>
      <button class="fbtn" data-filter-sys="GPS">GPS</button>
      <button class="fbtn" data-filter-sys="Galileo">Galileo</button>
      <button class="fbtn" data-filter-sys="BeiDou">BeiDou</button>
      <button class="fbtn" data-filter-sys="GLONASS">GLONASS</button>
      <button class="fbtn" data-filter-sys="QZSS">QZSS</button>
      <label style="margin-left:10px;">快速筛选：</label>
      <button class="fbtn active" data-filter-focus="ALL">全部状态</button>
      <button class="fbtn" data-filter-focus="PHONE_PASS">Mi 10 已通过</button>
      <button class="fbtn" data-filter-focus="UB482_PASS">UB482 已通过</button>
      <button class="fbtn" data-filter-focus="UB482_TODO">UB482 待查/待测</button>
      <button class="fbtn" data-filter-focus="DYN_PASS">动态已通过</button>
      <button class="fbtn" data-filter-focus="TX_LIMITED">仅发送端受限 (单LO)</button>
      <button class="fbtn" data-filter-focus="RX_UNSUPPORTED">含接收端不支持</button>
      <button class="fbtn" data-filter-focus="SELF_ONLY">仅自检 (无 SDR 链)</button>
      <input id="sig-search" class="search-input" type="search" placeholder="搜索信号 / 频点 / 结论..." />
    </div>
    <div class="legend-top">
      <span class="legend-item"><span class="tag ok">✅</span> 已通过</span>
      <span class="legend-item"><span class="tag part">🟡</span> 部分通过 / 待测</span>
      <span class="legend-item"><span class="tag na-rx">接收端不支持</span> 接收端硬件、授权或软件接收链不支持</span>
      <span class="legend-item"><span class="tag na-tx">发送端受限</span> / <span class="micro micro-tx">单LO受限</span> 接收端支持或可辅助捕获，受单台 B210 单本振 (LO) 不能双频并发发射限制</span>
    </div>
    <div class="table-scroll">
      <table>
        <colgroup>
          <col style="width: 2.5%" />
          <col style="width: 13%" />
          <col style="width: 3.5%" />
          <col style="width: 3.5%" />
          <col style="width: 15.5%" />
          <col style="width: 20.5%" />
          <col style="width: 17%" />
          <col style="width: 24.5%" />
        </colgroup>
        <thead>
          <tr>
            <th>#</th>
            <th class="left">系统 / 信号（含频点）</th>
            <th>代码</th>
            <th>自检</th>
            <th><span class="dev">GNSS-SDR</span><br>静 / 动</th>
            <th><span class="dev">UB482</span><br>静 / 动</th>
            <th><span class="dev">Mi 10</span><br>静 / 动</th>
            <th class="left">当前结论与下一步</th>
          </tr>
        </thead>
        <tbody>
{chr(10).join(signal_rows)}
        </tbody>
      </table>
    </div>
    <div class="legend">
      <span>✅ 通过</span>
      <span>🟡 部分通过 / 待测</span>
      <span>⛔ 未通过 / 阻塞</span>
      <span><b>接收端不支持</b>（灰虚线框）= 接收机硬件 / 授权 / 软件接收链能力限制</span>
      <span><b>发送端受限 / 单LO受限</b>（紫框）= 接收端可用，单台 USRP B210 双 TX 共享本振限制</span>
    </div>
  </section>

  <section class="card">
    <div class="card-head">
      <h2>分阶段里程碑 ({_esc(milestone_span)})</h2>
      <div class="sub">详细可执行任务卡见 <code>docs/tracking/BACKLOG.md</code></div>
    </div>
    <div class="table-scroll">
      <table>
        <colgroup>
          <col style="width: 9%" />
          <col style="width: 37%" />
          <col style="width: 47%" />
          <col style="width: 7%" />
        </colgroup>
        <thead>
          <tr>
            <th>阶段 / 优先级</th>
            <th class="left">目标</th>
            <th class="left">验收标准</th>
            <th>状态</th>
          </tr>
        </thead>
        <tbody>
{chr(10).join(milestone_rows)}
        </tbody>
      </table>
    </div>
  </section>

  <section class="card">
    <div class="card-head">
      <h2>最近验证与变更日志</h2>
      <div class="sub">完整历史实测证据见 <code>docs/testing/EVIDENCE_LOG.md</code></div>
    </div>
    <div class="table-scroll">
      <table>
        <colgroup>
          <col style="width: 8%" />
          <col style="width: 20%" />
          <col style="width: 14%" />
          <col style="width: 58%" />
        </colgroup>
        <thead>
          <tr>
            <th>日期</th>
            <th class="left">项目</th>
            <th>模式</th>
            <th class="left">结果</th>
          </tr>
        </thead>
        <tbody>
{chr(10).join(changelog_rows)}
        </tbody>
      </table>
    </div>
  </section>

  <p class="foot">提示：修改 <code>docs/tracking/status.json</code> 后运行 <code>python python/render_progress.py</code>，提交前运行 <code>python python/render_progress.py --check</code> 校验一致性。</p>
</div>
<script>
(function() {{
  let sysFilter = 'ALL';
  let focusFilter = 'ALL';
  let searchQuery = '';
  const rows = Array.from(document.querySelectorAll('tr.sig-row'));
  const countEl = document.getElementById('visible-count');
  const searchEl = document.getElementById('sig-search');
  function apply() {{
    let visible = 0;
    const q = searchQuery.trim().toLowerCase();
    for (const r of rows) {{
      const sysOk = (sysFilter === 'ALL') || (r.dataset.sys === sysFilter);
      let focusOk = true;
      if (focusFilter === 'PHONE_PASS') focusOk = (r.dataset.phone === 'pass');
      else if (focusFilter === 'UB482_PASS') focusOk = (r.dataset.ub482 === 'pass');
      else if (focusFilter === 'UB482_TODO') focusOk = (r.dataset.ub482 === 'partial' || r.dataset.ub482 === 'fail');
      else if (focusFilter === 'DYN_PASS') focusOk = (r.dataset.phoneDyn === 'pass' || r.dataset.ub482Dyn === 'pass');
      else if (focusFilter === 'TX_LIMITED') focusOk = (r.dataset.txLimited === '1');
      else if (focusFilter === 'RX_UNSUPPORTED') focusOk = (r.dataset.rxUnsupported === '1');
      else if (focusFilter === 'SELF_ONLY') focusOk = (r.dataset.sdr === 'na');
      const searchOk = (!q) || r.textContent.toLowerCase().includes(q);
      const show = sysOk && focusOk && searchOk;
      r.style.display = show ? '' : 'none';
      if (show) visible += 1;
    }}
    if (countEl) countEl.textContent = String(visible);
  }}
  document.querySelectorAll('[data-filter-sys]').forEach((btn) => {{
    btn.addEventListener('click', () => {{
      document.querySelectorAll('[data-filter-sys]').forEach((b) => b.classList.remove('active'));
      btn.classList.add('active');
      sysFilter = btn.dataset.filterSys;
      apply();
    }});
  }});
  document.querySelectorAll('[data-filter-focus]').forEach((btn) => {{
    btn.addEventListener('click', () => {{
      document.querySelectorAll('[data-filter-focus]').forEach((b) => b.classList.remove('active'));
      btn.classList.add('active');
      focusFilter = btn.dataset.filterFocus;
      apply();
    }});
  }});
  if (searchEl) {{
    searchEl.addEventListener('input', () => {{
      searchQuery = searchEl.value || '';
      apply();
    }});
  }}
}})();
</script>
</body>
</html>
"""


def render_markdown(data: dict, metrics: SummaryMetrics) -> str:
    """Render Markdown mirror table from status.json."""
    ub482_pass_names = [s["name"] for s in data["signals"] if s["ub482"]["static"] == "pass"]
    ub482_pass_label = " · ".join(ub482_pass_names) if ub482_pass_names else "暂无"
    lines = [
        "<!-- AUTO-GENERATED FROM docs/tracking/status.json BY python/render_progress.py. DO NOT EDIT DIRECTLY. -->",
        "",
        "# GNSS-B210 开发 / 适配 / 验证进度总表",
        "",
        f"> 最后更新：`{data['updated_at']}` · 基线提交：`{data['git_baseline']}` · 浏览器总表：[PROGRESS_TABLE.html](PROGRESS_TABLE.html) · 任务卡：[BACKLOG.md](BACKLOG.md)",
        "",
        "## 1. 关键指标汇总",
        "",
        "| 维度 | 已通过 / 总数 | 说明 |",
        "|---|---:|---|",
        f"| 代码实现 | **{metrics.code_pass} / {metrics.total}** | 全部单系统信号接入 CLI/API/Web |",
        f"| 自研自检 | **{metrics.self_check_pass} / {metrics.total}** | 码、电文、BCH/LDPC/CRC、相关峰 |",
        f"| GNSS-SDR 静态 | **{metrics.gnss_sdr_static_pass} / {metrics.total}** | 文件级 PASS（其余 {metrics.total - metrics.gnss_sdr_static_pass} 个无接收链） |",
        f"| UB482 静态 | **{metrics.ub482_static_pass} / {metrics.total}** | 已过：{ub482_pass_label}（COM5 在线排查 M3） |",
        f"| Mi 10 静态 | **{metrics.phone_static_pass} / {metrics.total}** | GPS L1 / Galileo E1 / BeiDou B1I / GLONASS G1 |",
        f"| Mi 10 动态 | **{metrics.phone_dynamic_pass} / {metrics.total}** | 4 信号均已通过 600 s 路线验证 |",
        "",
        "## 2. 当前下一步优先事项（Next Up）",
        "",
    ]
    for item in data.get("next_up", []):
        lines.append(f"- **[{item['id']} · {item['priority']}] {item['title']}**：{item['detail']}")
    if not data.get("next_up"):
        lines.append("- 见 [BACKLOG.md](BACKLOG.md)")
    lines.extend(
        [
            "",
            "## 3. 16 信号三维验证矩阵（静 / 动）",
        "",
        "图例：`✅` 通过 · `🟡` 部分通过/待测 · `🟡 单LO受限` 单台 B210 单 LO 发射限制 · `⛔` 阻塞/未通过 · `— 接收端不支持` 接收机硬件/授权/接收链不支持 · `— 发送端受限` 单 LO 无法协同发射",
        "",
        "| # | 信号（频点） | 代码 | 自检 | GNSS-SDR (静/动) | UB482 (静/动) | Mi 10 (静/动) | 当前结论 / 下一步 |",
        "|---:|---|---:|:---:|:---:|---|---|---|---|",
        ]
    )
    for sig in data["signals"]:
        c_sym = MD_SYMBOL_MAP[sig["code"]]
        sc_sym = MD_SYMBOL_MAP[sig["self_check"]]
        gs = f"{_md_cell(sig['gnss_sdr'], 'static')} / {_md_cell(sig['gnss_sdr'], 'dynamic')}"
        ub = f"{_md_cell(sig['ub482'], 'static')} / {_md_cell(sig['ub482'], 'dynamic')}"
        ph = f"{_md_cell(sig['phone'], 'static')} / {_md_cell(sig['phone'], 'dynamic')}"
        lines.append(
            f"| {sig['index']} | **{sig['name']}**<br>{sig['freq_mhz']} MHz | {c_sym} | {sc_sym} | {gs} | {ub} | {ph} | {sig['summary']}；下一步：{sig['next_action']} |"
        )

    milestones = data["milestones"]
    milestone_span = f"{milestones[0]['id']}–{milestones[-1]['id']}" if len(milestones) > 1 else milestones[0]["id"]
    lines.extend(
        [
            "",
            f"## 4. 分阶段里程碑 ({milestone_span})",
            "",
            "| 里程碑 | 优先级 | 目标 | 验收标准 | 状态 |",
            "|---|---|---|---|---|",
        ]
    )
    for m in data["milestones"]:
        lines.append(
            f"| **{m['id']}** | {m['priority']} | {m['title']} | {m['acceptance']} | {MD_SYMBOL_MAP[m['status']]} |"
        )

    lines.extend(
        [
            "",
            "## 5. 验证与变更日志",
            "",
            "| 日期 | 项目 | 模式 | 结果 |",
            "|---|---|---|---|",
        ]
    )
    for entry in data["changelog"]:
        lines.append(f"| {entry['date']} | {entry['item']} | {entry['mode']} | {entry['result']} |")

    lines.append("")
    return "\n".join(lines)


def _write_lf(path: Path, content: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(content.replace("\r\n", "\n").encode("utf-8"))


def run(input_path: Path, out_dir: Path, check: bool = False) -> int:
    data = json.loads(input_path.read_text(encoding="utf-8"))
    metrics = validate_status(data)
    html_text = render_html(data, metrics).replace("\r\n", "\n")
    md_text = render_markdown(data, metrics).replace("\r\n", "\n")

    html_path = out_dir / "PROGRESS_TABLE.html"
    md_path = out_dir / "PROGRESS_TABLE.md"

    if check:
        stale: list[str] = []
        for path, expected in ((html_path, html_text), (md_path, md_text)):
            if not path.exists():
                stale.append(f"{path} (missing)")
            else:
                actual = path.read_bytes().decode("utf-8").replace("\r\n", "\n")
                if actual != expected:
                    stale.append(f"{path} (out of sync with status.json)")
        if stale:
            print("STALE:", ", ".join(stale), file=sys.stderr)
            return 1
        print(
            f"OK: {html_path.name} & {md_path.name} match status.json "
            f"(code={metrics.code_pass}/{metrics.total}, gnss-sdr={metrics.gnss_sdr_static_pass}, "
            f"ub482={metrics.ub482_static_pass}, phone={metrics.phone_static_pass}/{metrics.phone_dynamic_pass})"
        )
        return 0

    _write_lf(html_path, html_text)
    _write_lf(md_path, md_text)
    print(f"Rendered {html_path} and {md_path}")
    return 0


def main(argv: list[str] | None = None) -> int:
    repo_root = Path(__file__).resolve().parents[1]
    default_in = repo_root / "docs" / "tracking" / "status.json"
    default_out = repo_root / "docs" / "tracking"

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input", type=Path, default=default_in, help="Path to status.json")
    parser.add_argument("--out-dir", type=Path, default=default_out, help="Output directory for HTML & MD")
    parser.add_argument("--check", action="store_true", help="Verify generated files are up to date")
    args = parser.parse_args(argv)
    return run(args.input, args.out_dir, check=args.check)


if __name__ == "__main__":
    raise SystemExit(main())
