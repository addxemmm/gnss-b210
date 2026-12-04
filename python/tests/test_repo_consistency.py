"""Repository-wide consistency gates (M13-4, pure stdlib + pytest).

These tests intentionally avoid importing the backend application (no
``fastapi`` / ``pydantic`` / ``backend.*`` imports) so the same file runs both on
the Linux dev box and on a bare Windows system Python.  Backend defaults are
read with :mod:`ast` instead of being imported.
"""

from __future__ import annotations

import ast
import json
import re
from pathlib import Path

import pytest

import render_progress

REPO_ROOT = Path(__file__).resolve().parents[2]
DOCS_DIR = REPO_ROOT / "docs"
STATUS_PATH = DOCS_DIR / "tracking" / "status.json"
PROGRESS_HTML = DOCS_DIR / "tracking" / "PROGRESS_TABLE.html"
PROGRESS_MD = DOCS_DIR / "tracking" / "PROGRESS_TABLE.md"
DEFAULTS_PY = REPO_ROOT / "backend" / "app" / "services" / "defaults.py"
SCENES_DIR = REPO_ROOT / "presets" / "scenes"
WEB_PRESETS_TS = REPO_ROOT / "web" / "src" / "lib" / "presets.ts"
INDEX_MD = DOCS_DIR / "INDEX.md"

REQUIRED_TOP_KEYS = (
    "schema",
    "updated_at",
    "git_baseline",
    "devices",
    "test_counts",
    "signals",
    "milestones",
    "changelog",
    "next_up",
)

WIDEBAND_PROFILE = "Multi Wideband (BDS+GPS+GAL)"
WIDEBAND_FS_HZ = 20_460_000
WIDEBAND_MCR_HZ = 40_920_000
WIDEBAND_GAIN_DB = 89.75


# --------------------------------------------------------------------------- #
# Helpers
# --------------------------------------------------------------------------- #
def _load_status() -> dict:
    return json.loads(STATUS_PATH.read_text(encoding="utf-8"))


def _literal_dict(source: str, name: str) -> dict:
    """Return the literal dict assigned to ``name`` without importing the module."""
    tree = ast.parse(source)
    for node in tree.body:
        if isinstance(node, ast.AnnAssign):
            targets = [node.target]
            value = node.value
        elif isinstance(node, ast.Assign):
            targets = node.targets
            value = node.value
        else:
            continue
        if not any(isinstance(t, ast.Name) and t.id == name for t in targets):
            continue
        if not isinstance(value, ast.Dict):
            raise AssertionError(f"{name} is not a dict literal")
        return ast.literal_eval(value)
    raise AssertionError(f"{name} not found as a dict literal")


def _signal_profiles() -> dict:
    return _literal_dict(DEFAULTS_PY.read_text(encoding="utf-8"), "SIGNAL_PROFILES")


def _signal_carriers() -> dict:
    return _literal_dict(DEFAULTS_PY.read_text(encoding="utf-8"), "_SIGNAL_CARRIER")


def _scene_paths() -> list[Path]:
    return sorted(SCENES_DIR.glob("*.json"))


# --------------------------------------------------------------------------- #
# 1. status.json SSOT structure and generated-table consistency
# --------------------------------------------------------------------------- #
def test_status_json_required_top_level_keys_are_non_empty() -> None:
    data = _load_status()
    for key in REQUIRED_TOP_KEYS:
        assert key in data, f"status.json missing required key: {key}"
        assert data[key] not in (None, "", [], {}), f"status.json key is empty: {key}"
    assert isinstance(data["schema"], int)
    assert isinstance(data["updated_at"], str) and data["updated_at"].strip()


def test_status_signals_form_a_contiguous_16_signal_matrix() -> None:
    signals = _load_status()["signals"]
    assert len(signals) == 16
    assert [sig["index"] for sig in signals] == list(range(1, 17))

    ids = [sig["id"] for sig in signals]
    assert len(set(ids)) == len(ids), f"duplicate signal ids: {ids}"
    assert all(isinstance(sig_id, str) and sig_id.strip() for sig_id in ids)


def test_status_signal_statuses_use_renderer_vocabulary() -> None:
    signals = _load_status()["signals"]
    for sig in signals:
        for field in ("code", "self_check"):
            assert sig[field] in render_progress.VALID_STATUSES, (
                f"{sig['id']}.{field}={sig[field]!r} would render an unknown badge"
            )
        for receiver in ("gnss_sdr", "ub482", "phone"):
            block = sig[receiver]
            for mode in ("static", "dynamic"):
                assert block[mode] in render_progress.VALID_STATUSES, (
                    f"{sig['id']}.{receiver}.{mode}={block[mode]!r} is not a valid status"
                )
                reason = block.get(f"{mode}_reason")
                if reason is not None:
                    assert reason in render_progress.VALID_REASONS, (
                        f"{sig['id']}.{receiver}.{mode}_reason={reason!r} is not a valid reason"
                    )


def test_milestones_and_next_up_have_unique_ids_and_descriptions() -> None:
    data = _load_status()

    milestone_ids = [m["id"] for m in data["milestones"]]
    assert len(set(milestone_ids)) == len(milestone_ids), f"duplicate milestone ids: {milestone_ids}"
    for milestone in data["milestones"]:
        assert milestone["status"] in render_progress.VALID_STATUSES
        assert milestone.get("title", "").strip(), f"milestone {milestone['id']} has no title"
        assert any(
            str(milestone.get(key, "")).strip() for key in ("detail", "acceptance", "note")
        ), f"milestone {milestone['id']} has no detail/acceptance/note"

    next_ids = [item["id"] for item in data["next_up"]]
    assert len(set(next_ids)) == len(next_ids), f"duplicate next_up ids: {next_ids}"
    for item in data["next_up"]:
        assert str(item.get("title", "")).strip(), f"next_up {item['id']} has no title"
        assert str(item.get("detail", "")).strip(), f"next_up {item['id']} has no detail"


def test_generated_progress_tables_match_status_json() -> None:
    # render_progress.run(check=True) is exactly the repo's SSOT gate.
    assert render_progress.run(STATUS_PATH, DOCS_DIR / "tracking", check=True) == 0
    for path in (PROGRESS_HTML, PROGRESS_MD):
        assert path.is_file(), f"missing generated table: {path}"


# --------------------------------------------------------------------------- #
# 2. Scene presets
# --------------------------------------------------------------------------- #
def test_scene_presets_are_valid_and_use_known_signal_profiles() -> None:
    paths = _scene_paths()
    assert paths, f"no scene presets found under {SCENES_DIR}"

    profiles = _signal_profiles()
    carriers = _signal_carriers()

    for path in paths:
        scene = json.loads(path.read_text(encoding="utf-8"))
        assert scene["id"] == path.stem, f"{path.name}: id must equal file stem"
        assert scene["signal"] in profiles, f"{path.name}: unknown signal {scene['signal']!r}"

        fs_hz = scene["fs_hz"]
        assert isinstance(fs_hz, (int, float)) and not isinstance(fs_hz, bool)
        assert fs_hz > 0, f"{path.name}: fs_hz must be positive"

        gain_db = scene["gain_db"]
        assert isinstance(gain_db, (int, float)) and not isinstance(gain_db, bool)
        assert 0.0 <= gain_db <= 89.75, f"{path.name}: gain_db out of safe range: {gain_db}"

        # Only the wideband scene pins an explicit centre frequency; the other
        # scenes inherit the constellation carrier from defaults.py.
        center = scene.get("center_freq_hz")
        if center is None:
            center = carriers.get(scene["signal"])
            assert center is not None, f"{path.name}: no carrier for {scene['signal']!r}"
        assert isinstance(center, (int, float)) and center > 0, (
            f"{path.name}: effective center frequency must be positive"
        )


def test_wideband_defaults_are_aligned_across_backend_scene_and_web() -> None:
    profiles = _signal_profiles()
    assert "Multi Wideband (BDS+GPS+GAL)" in profiles
    profile = profiles[WIDEBAND_PROFILE]
    assert profile["fs"] == WIDEBAND_FS_HZ, "backend wideband fs drifted from 20.46 Msps"
    assert profile["mcr_hz"] == WIDEBAND_MCR_HZ, "backend wideband MCR drifted from 40.92 MHz"
    assert profile["gain"] == WIDEBAND_GAIN_DB, "backend wideband gain drifted from 89.75 dB"

    scene = json.loads((SCENES_DIR / "multiband_wideband.json").read_text(encoding="utf-8"))
    assert scene["fs_hz"] == WIDEBAND_FS_HZ, "scene wideband fs drifted from 20.46 Msps"
    assert scene["mcr_hz"] == WIDEBAND_MCR_HZ, "scene wideband MCR drifted from 40.92 MHz"
    assert scene["gain_db"] == WIDEBAND_GAIN_DB, "scene wideband gain drifted from 89.75 dB"

    text = WEB_PRESETS_TS.read_text(encoding="utf-8")
    marker = "id: 'wideband_b1i_l1_e1'"
    start = text.index(marker)
    end = text.index("\n  },", start)
    block = text[start:end]

    fs_match = re.search(r"\bfs:\s*([0-9_]+)", block)
    gain_match = re.search(r"\bgain:\s*([0-9.]+)", block)
    assert fs_match, "web wideband preset lost its fs field"
    assert gain_match, "web wideband preset lost its gain field"
    assert int(fs_match.group(1).replace("_", "")) == WIDEBAND_FS_HZ, (
        "web wideband fs drifted from 20.46 Msps"
    )
    assert float(gain_match.group(1)) == WIDEBAND_GAIN_DB, "web wideband gain drifted from 89.75 dB"

    mcr_match = re.search(r"\bmcr(?:_hz)?:\s*([0-9_]+)", block)
    if mcr_match:
        assert int(mcr_match.group(1).replace("_", "")) == WIDEBAND_MCR_HZ
    else:
        # The web preset has no typed MCR field; its hint carries the same value.
        assert "40.92" in block, "web wideband hint drifted from 40.92 MHz MCR"


# --------------------------------------------------------------------------- #
# 3. docs/INDEX.md relative links
# --------------------------------------------------------------------------- #
def test_docs_index_relative_links_resolve() -> None:
    text = INDEX_MD.read_text(encoding="utf-8")
    checked = 0
    missing: list[str] = []
    for line in text.splitlines():
        # INDEX.md deliberately points at local-only files (e.g. ../AGENTS.md)
        # and marks them "若存在" (if present); those are not repo content.
        if "若存在" in line:
            continue
        for raw in re.findall(r"\[[^\]]*\]\(([^)]+)\)", line):
            target = raw.strip().split()[0].strip("<>")
            if not target or target.startswith(("#", "http://", "https://", "mailto:")):
                continue
            path_part = target.split("#", 1)[0].split("?", 1)[0]
            if not path_part:
                continue
            resolved = (DOCS_DIR / path_part).resolve()
            try:
                resolved.relative_to(REPO_ROOT)
            except ValueError:
                missing.append(f"{raw} -> escapes repository")
                continue
            checked += 1
            if not resolved.exists():
                missing.append(f"{raw} -> {resolved}")

    assert checked > 0, "docs/INDEX.md has no repository-relative links to validate"
    assert not missing, "broken docs/INDEX.md links:\n" + "\n".join(missing)
