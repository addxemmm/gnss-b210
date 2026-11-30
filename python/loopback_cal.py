#!/usr/bin/env python3
"""Offline-first USRP B210 attenuated TX->RX loopback calibration tool (M4-2a).

Safety policy:
- Runs strictly in DRY-RUN mode by default (plans frequency sweep or analyzes an
  existing ``ci16_le`` IQ recording with ``--input-iq``).
- Any hardware TX/RX execution requires BOTH ``--execute`` AND
  ``--confirm-attenuated-loopback`` (confirming >=40 dB physical attenuation +
  DC Block on ``serial=2548123``) AND verifies the BlackSDR B210 FPGA image
  MD5 (``f8a3511c7a2a5d13ed07a494b49c874e``) before opening the USRP.
"""

from __future__ import annotations

import argparse
import cmath
import hashlib
import json
import math
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

EXPECTED_FPGA_PATH = Path("/usr/share/uhd/images/usrp_b210_fpga.bin")
EXPECTED_FPGA_MD5 = "f8a3511c7a2a5d13ed07a494b49c874e"
B210_DEVICE_ARGS = "serial=2548123,type=b200"

GNSS_BANDS: list[tuple[str, float]] = [
    ("L1 / E1 / B1C", 1_575_420_000.0),
    ("BDS B1I", 1_561_098_000.0),
    ("GLO G1", 1_602_000_000.0),
    ("GPS L2C", 1_227_600_000.0),
    ("GLO G2", 1_246_000_000.0),
    ("B2I / E5b / B2b", 1_207_140_000.0),
    ("BDS B3I", 1_268_520_000.0),
    ("L5 / E5a / B2a", 1_176_450_000.0),
]


def check_fpga_md5(path: Path = EXPECTED_FPGA_PATH) -> tuple[bool, str | None]:
    if not path.is_file():
        return False, None
    digest = hashlib.md5(path.read_bytes()).hexdigest()
    return digest == EXPECTED_FPGA_MD5, digest


def generate_cw_iq(
    path: Path,
    freq_offset_hz: float,
    fs_hz: float = 2_000_000.0,
    duration_s: float = 0.05,
    amplitude_lsb: float = 10_000.0,
) -> int:
    """Write a clean complex CW exponential ``ci16_le`` file for loopback tests."""
    n_samples = max(1, int(round(fs_hz * duration_s)))
    step = 2.0 * math.pi * freq_offset_hz / fs_hz
    amp = max(1.0, min(32767.0, amplitude_lsb))
    buf = bytearray(n_samples * 4)
    for k in range(n_samples):
        ang = step * k
        vi = max(-32768, min(32767, int(round(amp * math.cos(ang)))))
        vq = max(-32768, min(32767, int(round(amp * math.sin(ang)))))
        struct.pack_into("<hh", buf, k * 4, vi, vq)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(bytes(buf))
    return n_samples


def _radix2_fft(samples: list[complex]) -> list[complex]:
    """Pure-Python iterative radix-2 DIT FFT (len(samples) must be power of 2)."""
    n = len(samples)
    out = list(samples)
    j = 0
    for i in range(1, n):
        bit = n >> 1
        while j & bit:
            j ^= bit
            bit >>= 1
        j ^= bit
        if i < j:
            out[i], out[j] = out[j], out[i]
    size = 2
    while size <= n:
        half = size // 2
        w_step = cmath.exp(-2j * math.pi / size)
        for start in range(0, n, size):
            w = 1.0 + 0.0j
            for k in range(half):
                u = out[start + k]
                t = w * out[start + k + half]
                out[start + k] = u + t
                out[start + k + half] = u - t
                w *= w_step
        size <<= 1
    return out


def measure_tone_iq(
    path: Path,
    fs_hz: float,
    rf_freq_hz: float,
    expected_offset_hz: float,
    fft_size: int = 4096,
    skip_samples: int = 0,
) -> dict[str, Any]:
    """Measure CW tone power, frequency error, ppm offset and SNR from ``ci16_le`` IQ."""
    if fft_size < 64 or (fft_size & (fft_size - 1)) != 0:
        raise ValueError("fft_size must be a power of 2 >= 64")
    raw = path.read_bytes()
    total_samples = len(raw) // 4
    if total_samples < skip_samples + fft_size:
        raise ValueError(
            f"IQ file too short ({total_samples} samples; need at least {skip_samples + fft_size})"
        )
    slice_bytes = raw[skip_samples * 4 : (skip_samples + fft_size) * 4]
    iq = [
        complex(vi / 32768.0, vq / 32768.0)
        for vi, vq in struct.iter_unpack("<hh", slice_bytes)
    ]
    mean = sum(iq) / fft_size
    peak_i16 = max(
        max(abs(vi), abs(vq)) for vi, vq in struct.iter_unpack("<hh", slice_bytes)
    )
    # Hann window (coherent gain = 0.5)
    window = [
        0.5 * (1.0 - math.cos(2.0 * math.pi * i / (fft_size - 1))) for i in range(fft_size)
    ]
    win_sum = sum(window)
    windowed = [(z - mean) * w for z, w in zip(iq, window)]
    spec = _radix2_fft(windowed)
    mag2 = [abs(x) ** 2 for x in spec]

    # Exclude exact DC bin (index 0) and locate peak bin.
    peak_bin = max(range(1, fft_size), key=lambda idx: mag2[idx])
    signed_bin = peak_bin - fft_size if peak_bin >= fft_size // 2 else peak_bin

    # Quadratic peak interpolation on log-magnitude for sub-bin accuracy.
    p_l = math.log(max(mag2[(peak_bin - 1) % fft_size], 1e-30))
    p_c = math.log(max(mag2[peak_bin], 1e-30))
    p_r = math.log(max(mag2[(peak_bin + 1) % fft_size], 1e-30))
    denom = p_l - 2.0 * p_c + p_r
    frac = 0.5 * (p_l - p_r) / denom if abs(denom) > 1e-12 else 0.0
    frac = max(-0.5, min(0.5, frac))

    bin_hz = fs_hz / fft_size
    measured_offset_hz = (signed_bin + frac) * bin_hz
    freq_error_hz = measured_offset_hz - expected_offset_hz
    ppm_offset = (freq_error_hz / rf_freq_hz) * 1e6 if rf_freq_hz > 0 else 0.0

    # Sum mainlobe +/- 2 bins around peak using Parseval's theorem (eliminates Hann scalloping loss).
    win_power_sum = sum(w * w for w in window)
    mainlobe_energy = sum(mag2[(peak_bin + d) % fft_size] for d in range(-2, 3))
    amp_fs = math.sqrt(mainlobe_energy / (fft_size * win_power_sum))
    tone_power_dbfs = 20.0 * math.log10(max(amp_fs, 1e-12))

    # Average noise bin outside +/- 4 bins around peak and +/- 2 bins around DC.
    noise_bins = [
        mag2[idx]
        for idx in range(fft_size)
        if min(
            (idx - peak_bin) % fft_size,
            (peak_bin - idx) % fft_size,
        )
        > 4
        and min(idx, fft_size - idx) > 2
    ]
    noise_avg = sum(noise_bins) / max(1, len(noise_bins))
    noise_dbfs_per_bin = 10.0 * math.log10(max(noise_avg / (win_power_sum * fft_size), 1e-24))
    snr_db = 10.0 * math.log10(max(mainlobe_energy, 1e-30) / max(noise_avg, 1e-30))

    return {
        "rf_freq_hz": rf_freq_hz,
        "fs_hz": fs_hz,
        "fft_size": fft_size,
        "expected_offset_hz": expected_offset_hz,
        "measured_offset_hz": round(measured_offset_hz, 3),
        "freq_error_hz": round(freq_error_hz, 3),
        "ppm_offset": round(ppm_offset, 4),
        "tone_power_dbfs": round(tone_power_dbfs, 2),
        "noise_floor_dbfs": round(noise_dbfs_per_bin, 2),
        "snr_db": round(snr_db, 2),
        "peak_i16": int(peak_i16),
    }


def plan_sweep(
    fs_hz: float,
    tone_offset_hz: float,
    tx_gain_db: float,
    rx_gain_db: float,
    tx_atten_db: float,
    bands: list[tuple[str, float]] = GNSS_BANDS,
) -> list[dict[str, Any]]:
    return [
        {
            "band": name,
            "rf_freq_hz": freq_hz,
            "fs_hz": fs_hz,
            "tone_offset_hz": tone_offset_hz,
            "tx_gain_db": tx_gain_db,
            "rx_gain_db": rx_gain_db,
            "tx_atten_db": tx_atten_db,
        }
        for name, freq_hz in bands
    ]


def _run_hardware_band(
    band: str,
    freq_hz: float,
    args: argparse.Namespace,
    work_dir: Path,
) -> dict[str, Any]:
    tx_bin = shutil.which("gnss-tx") or "/home/emba/workspace/gnss/app/build/gnss-tx"
    rx_tool = shutil.which("rx_samples_to_file") or "/usr/lib/uhd/examples/rx_samples_to_file"
    if not Path(tx_bin).exists() or not Path(rx_tool).exists():
        raise FileNotFoundError(f"missing TX/RX tools ({tx_bin}, {rx_tool})")

    tx_iq = work_dir / f"tx_{int(freq_hz)}.iq"
    rx_iq = work_dir / f"rx_{int(freq_hz)}.iq"
    generate_cw_iq(tx_iq, args.tone_offset_hz, args.fs, duration_s=0.5)
    tx_proc = subprocess.Popen(
        [
            str(tx_bin),
            "--args",
            B210_DEVICE_ARGS,
            "--freq",
            str(freq_hz),
            "--fs",
            str(args.fs),
            "--gain",
            str(args.tx_gain),
            "--atten-db",
            str(args.tx_atten),
            "--input",
            str(tx_iq),
            "--duration",
            "1.5",
        ],
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    try:
        subprocess.run(
            [
                str(rx_tool),
                "--args",
                B210_DEVICE_ARGS,
                "--freq",
                str(freq_hz),
                "--rate",
                str(args.fs),
                "--gain",
                str(args.rx_gain),
                "--type",
                "short",
                "--nsamps",
                str(int(args.fs * 0.1)),
                "--file",
                str(rx_iq),
            ],
            check=True,
            capture_output=True,
            text=True,
            timeout=15.0,
        )
    finally:
        tx_proc.terminate()
        tx_proc.wait(timeout=5.0)

    result = measure_tone_iq(
        rx_iq,
        fs_hz=args.fs,
        rf_freq_hz=freq_hz,
        expected_offset_hz=args.tone_offset_hz,
        skip_samples=int(args.fs * 0.02),
    )
    result["band"] = band
    tx_iq.unlink(missing_ok=True)
    rx_iq.unlink(missing_ok=True)
    return result


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(
        description="B210 attenuated TX->RX loopback calibration (dry-run by default)"
    )
    p.add_argument("--fs", type=float, default=2_000_000.0, help="Sample rate in Hz")
    p.add_argument("--tone-offset-hz", type=float, default=125_000.0, help="Baseband CW tone offset")
    p.add_argument("--tx-gain", type=float, default=35.0)
    p.add_argument("--rx-gain", type=float, default=35.0)
    p.add_argument("--tx-atten", type=float, default=20.0)
    p.add_argument("--input-iq", type=Path, default=None, help="Offline ci16_le file to analyze")
    p.add_argument("--rf-freq-hz", type=float, default=1_575_420_000.0, help="RF freq for --input-iq")
    p.add_argument("--band", type=str, default=None, help="Optional filter substring for GNSS band")
    p.add_argument("--execute", action="store_true", help="Enable live B210 TX/RX (unsafe without attenuator)")
    p.add_argument(
        "--confirm-attenuated-loopback",
        action="store_true",
        help="Confirm physical >=40 dB attenuator + DC Block on TX->RX",
    )
    p.add_argument("--out-json", type=Path, default=None)
    return p


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if args.execute and not args.confirm_attenuated_loopback:
        print(
            "REFUSED: --execute requires --confirm-attenuated-loopback (>=40 dB attenuation + DC Block). "
            "Never connect B210 TX directly to RX.",
            file=sys.stderr,
        )
        return 2

    bands = [
        (name, freq)
        for name, freq in GNSS_BANDS
        if not args.band or args.band.lower() in name.lower()
    ]
    if not bands:
        print(f"error: no GNSS band matched --band {args.band!r}", file=sys.stderr)
        return 2

    if args.input_iq is not None:
        measurement = measure_tone_iq(
            args.input_iq,
            fs_hz=args.fs,
            rf_freq_hz=args.rf_freq_hz,
            expected_offset_hz=args.tone_offset_hz,
        )
        report: dict[str, Any] = {
            "mode": "offline_iq",
            "input_iq": str(args.input_iq),
            "measurements": [measurement],
        }
    elif not args.execute:
        report = {
            "mode": "dry_run",
            "device": B210_DEVICE_ARGS,
            "fpga_expected_md5": EXPECTED_FPGA_MD5,
            "planned_sweep": plan_sweep(
                args.fs, args.tone_offset_hz, args.tx_gain, args.rx_gain, args.tx_atten, bands
            ),
        }
    else:
        ok_md5, actual_md5 = check_fpga_md5()
        if not ok_md5:
            print(
                f"REFUSED: B210 FPGA MD5 mismatch ({actual_md5} != {EXPECTED_FPGA_MD5})",
                file=sys.stderr,
            )
            return 2
        with tempfile.TemporaryDirectory(prefix="b210_loopback_") as tmp:
            measurements = [
                _run_hardware_band(name, freq, args, Path(tmp)) for name, freq in bands
            ]
        report = {
            "mode": "executed_attenuated_loopback",
            "device": B210_DEVICE_ARGS,
            "fpga_md5": actual_md5,
            "measurements": measurements,
        }

    text = json.dumps(report, ensure_ascii=False, indent=2) + "\n"
    if args.out_json:
        args.out_json.parent.mkdir(parents=True, exist_ok=True)
        args.out_json.write_text(text, encoding="utf-8")
    print(text, end="")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
