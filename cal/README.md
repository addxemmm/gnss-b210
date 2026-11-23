# Calibration data

One JSON per device, e.g. `b210_2548123.json`:

```json
{
  "device_id": "2548123",
  "date": "2026-11-23",
  "freq_ppb": 0.0,
  "power_offset_db": {"1575420000": 0.0, "1176450000": 0.0},
  "group_delay_ns": {"1575420000": 0.0, "1176450000": 0.0},
  "cable_loss_db": 40.0,
  "notes": "TX -> 40 dB -> RX loopback",
  "source": "manual"
}
```

Rules:

- keep calibration files out of Git (`.gitignore`);
- record date, temperature, attenuation, cable;
- re-measure after changing cables/attenuators/antenna;
- never use calibration data from another serial number.
