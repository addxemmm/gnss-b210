#!/usr/bin/env python3
"""Simple GPS L1 C/A acquisition/verification for IQ16 files.

This is our own verifier (not gps-sdr-sim): it generates C/A codes, mixes a
Doppler hypothesis, correlates over 1 ms blocks, and reports the peak z-score.
"""

from __future__ import annotations

import argparse

import numpy as np

DELAY = [
    5, 6, 7, 8, 17, 18, 139, 140, 141, 251, 252, 254, 255, 256, 257, 258,
    469, 470, 471, 472, 473, 474, 509, 512, 513, 514, 515, 516, 859, 860,
    861, 862,
]


def ca_code(prn: int) -> np.ndarray:
    if not 1 <= prn <= 32:
        raise ValueError("PRN must be 1..32")
    r1 = [-1] * 10
    r2 = [-1] * 10
    g1 = np.empty(1023, dtype=np.int8)
    g2 = np.empty(1023, dtype=np.int8)
    for i in range(1023):
        g1[i] = r1[9]
        g2[i] = r2[9]
        c1 = r1[2] * r1[9]
        c2 = r2[1] * r2[2] * r2[5] * r2[7] * r2[8] * r2[9]
        for j in range(9, 0, -1):
            r1[j] = r1[j - 1]
            r2[j] = r2[j - 1]
        r1[0] = c1
        r2[0] = c2
    delay = DELAY[prn - 1]
    code = np.empty(1023, dtype=np.int8)
    for i in range(1023):
        j = (i - delay) % 1023
        code[i] = 1 if g1[i] * g2[j] < 0 else -1
    return code


def load_iq16(path: str, max_samples: int | None = None) -> np.ndarray:
    raw = np.fromfile(path, dtype="<i2")
    if raw.size % 2:
        raw = raw[:-1]
    if max_samples:
        raw = raw[: max_samples * 2]
    return (raw[0::2].astype(np.float32) + 1j * raw[1::2].astype(np.float32)).astype(np.complex64)


def acquire(iq: np.ndarray, fs: float, prn: int, doppler_max: float = 5000.0,
            doppler_step: float = 250.0, blocks: int = 10) -> dict:
    n = int(round(fs / 1000.0))
    if iq.size < n * blocks:
        blocks = iq.size // n
    if blocks < 1:
        raise ValueError("IQ too short")
    code = ca_code(prn)
    idx = ((np.arange(n) * 1.023e6 / fs).astype(np.int64)) % 1023
    code_res = code[idx].astype(np.float32)
    code_fft = np.conj(np.fft.fft(code_res))
    t = np.arange(n) / fs

    best = None
    for dop in np.arange(-doppler_max, doppler_max + 1e-9, doppler_step):
        acc = np.zeros(n, dtype=np.float32)
        for b in range(blocks):
            block = iq[b * n:(b + 1) * n]
            mixed = block * np.exp(-2j * np.pi * dop * t)
            corr = np.fft.ifft(np.fft.fft(mixed) * code_fft)
            acc += np.abs(corr).astype(np.float32)
        peak_idx = int(np.argmax(acc))
        peak = float(acc[peak_idx])
        mean = float(acc.mean())
        std = float(acc.std()) + 1e-12
        z = (peak - mean) / std
        if best is None or z > best["z"]:
            best = {"z": z, "doppler_hz": float(dop), "code_phase_samples": peak_idx,
                    "peak": peak, "mean": mean, "std": std}
    return best


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("file")
    ap.add_argument("--fs", type=float, default=5_000_000)
    ap.add_argument("--prn", type=int, default=1)
    ap.add_argument("--doppler-max", type=float, default=5000)
    ap.add_argument("--doppler-step", type=float, default=250)
    ap.add_argument("--blocks", type=int, default=10)
    args = ap.parse_args()

    iq = load_iq16(args.file, max_samples=int(args.fs * 0.05))
    r = acquire(iq, args.fs, args.prn, args.doppler_max, args.doppler_step, args.blocks)
    print(f"file={args.file} fs={args.fs} prn={args.prn}")
    print(f"doppler={r['doppler_hz']:.1f} Hz code_phase={r['code_phase_samples']} "
          f"z={r['z']:.1f} peak={r['peak']:.2f} mean={r['mean']:.2f} std={r['std']:.2f}")


if __name__ == "__main__":
    main()
