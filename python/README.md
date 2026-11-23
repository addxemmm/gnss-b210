# Python tools

- `verify_l1.py`：对 IQ16 文件做 GPS L1 C/A 捕获验证（自研，不依赖 gps-sdr-sim）。

用法：

```bash
python3 verify_l1.py out/rf.iq --fs 5000000 --prn 1 --doppler-max 5000 --blocks 10
```

判据：z-score > 30 认为捕获到；> 50 较可靠。
