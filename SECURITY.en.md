# Security & Compliance Policy

[简体中文](SECURITY.md) · **English**

## 1. RF Regulatory Compliance & Emission Safety

GNSS navigation bands are strictly protected safety-of-life and timing spectrum worldwide. Anyone operating **GNSS-B210** must follow these mandatory rules:

1. **No Unshielded Over-the-Air Radiation**: Never attach an antenna to radiate simulated GNSS signals into public airspace without explicit written authorization from your national radio regulator.
2. **Shielded / Conducted Setups Only**: Real RF transmission is only permitted inside an **RF shielded enclosure / anechoic chamber**, or over a **conducted path with ≥40 dB fixed attenuation + DC Block** into a receiver or 50 Ω load.
3. **Safe-by-Default Design**:
   - `gnss-tx`, `box_link_cal.py`, `loopback_cal.py`, and `bench_suite.py` all default to `--dry-run` (zero RF emission).
   - Real transmission requires explicit opt-in flags (`--tx` or `--execute --confirm-shielded-bench`), `GNSS_ALLOW_TX=1`, and serial-number whitelisting.
   - The FastAPI control plane explicitly rejects `tx_mode=antenna`.
4. **Hardware Damage Prevention**: SDR TX outputs can reach ~+20 dBm; never loop TX directly into RX without ≥30–40 dB fixed attenuation.
5. **Immediate Teardown**: Always stop transmission via `POST /api/v1/quick/stop` after testing and confirm no lingering `gnss-tx` processes remain (`NO_TX`).

## 2. Hardware & Receiver Protection

- **BlackSDR B210 mini Clone FPGA**: If running a clone board with a custom FPGA image, never run `uhd_images_downloader` or blindly upgrade `uhd-host`. Verify the FPGA checksum before TX (see [`docs/handbook/HARDWARE_AND_SAFETY.en.md`](docs/handbook/HARDWARE_AND_SAFETY.en.md)).
- **Unicore UB482 Configuration**: Never send `freset`, unreviewed `saveconfig`, or `CONFIG SIGNALGROUP` (a Nebulas-IV command that can auto-save/reboot irreversibly).

## 3. Reporting a Vulnerability

If you discover a security issue in the control plane (e.g., command injection, path traversal, or bypassing `GNSS_ALLOW_TX=1` / `session_id` locks), please do not disclose exploit details publicly:

1. Submit a private report via **GitHub Security Advisories** (*Security → Report a vulnerability* on the repository page);
2. Include the affected file or endpoint, reproduction steps, impact, and any suggested remediation;
3. Maintainers will acknowledge and coordinate a fix and advisory promptly.
