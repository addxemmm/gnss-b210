# Python tools

- `verify_l1.py`：对 IQ16 文件做 GPS L1 C/A 捕获验证（自研，不依赖 gps-sdr-sim）。
- `receiver_probe.py`：读取 UB482 NMEA（`192.168.100.237:5001`）或 GNSScope NDJSON，输出定位/卫星/频点/C/N0 摘要与 PASS/FAIL，用于动态验收。详见 `docs/VALIDATION.md`。

用法：

```bash
python3 verify_l1.py out/rf.iq --fs 5000000 --prn 1 --doppler-max 5000 --blocks 10
python3 receiver_probe.py ub482 --seconds 30 --expect-lat -1.2864 --expect-lon 36.8172
python3 receiver_probe.py phone --pull --latest 1 --require BDS:1176.45 --min-cn0 18
```

判据：z-score > 30 认为捕获到；> 50 较可靠。
