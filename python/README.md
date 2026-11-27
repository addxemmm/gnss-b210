# Python tools

- `verify_l1.py`：对 IQ16 文件做 GPS L1 C/A 捕获验证（自研，不依赖 gps-sdr-sim）。
- `receiver_probe.py`：读取 UB482 NMEA（`192.168.100.237:5001`）或 GNSScope NDJSON，输出定位/卫星/频点/C/N0 摘要与 PASS/FAIL，用于动态验收。手机日志支持 `--tag`、`--truth truth.csv`、`--band-only`、`--require-eph` 和 `--json-out`。
- `phone_validate.py`：一键 ADB 验证。安装 APK → 授权 → 带 tag 开始采集 → 可选锁屏 → 停止 → 拉 NDJSON/logcat → 调 `receiver_probe.py phone` 出 PASS/FAIL。详见 `docs/VALIDATION.md`。

用法：

```bash
python3 verify_l1.py out/rf.iq --fs 5000000 --prn 1 --doppler-max 5000 --blocks 10
python3 receiver_probe.py ub482 --seconds 30 --expect-lat -1.2864 --expect-lon 36.8172
python3 receiver_probe.py phone --pull --latest 1 --require BDS:1176.45 --min-cn0 18
python3 receiver_probe.py phone --pull --tag qzss --band-only \
  --require QZS:1575.42 --require-eph QZS --min-cn0 15
python3 receiver_probe.py phone --pull --tag gps_l1_01 \
  --truth runs/.../truth.csv --truth-tolerance-m 50 --json-out phone.json

# 端到端手机验证（Windows/Linux 均可；手机已开 USB 调试）
python phone_validate.py --serial e03e3272 \
  --apk ../gnsscope/app/build/outputs/apk/release/app-release.apk \
  --seconds 120 --tag gps_l1_01 --screen-off \
  --truth /path/to/runs/.../truth.csv --json-out phone_report.json
```

判据：z-score > 30 认为捕获到；> 50 较可靠。

测试：

```bash
python -m pytest python/tests -q
```
