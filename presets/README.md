# 预设目录 (`presets/`)

本目录按用途分为两类：

- [`gnss-sdr/`](gnss-sdr/)：GNSS-SDR 0.0.19 文件级验证模板（供 [`scripts/validate_iq.sh`](../scripts/validate_iq.sh) 使用）
  - `gnss-sdr_GPS_L1C.conf`（仅占位/自检对照）
  - `gnss-sdr_GPS_L2C.conf`
  - `gnss-sdr_GPS_L5.conf`
  - `gnss-sdr_GAL_E5A.conf`
  - `gnss-sdr_GAL_E5B.conf`
  - `gnss-sdr_GLONASS_L1.conf`
  - `gnss-sdr_GLONASS_G2.conf`
- [`scenes/`](scenes/)：标准测试场景 JSON 模板（WGS84，供 M2/M3/M4 复现与快速脚本加载）
  - `static_nairobi_l1ca.json`：Nairobi 静态基线（GPS L1 C/A）
  - `static_beijing_b1i.json`：Beijing 静态基线（BeiDou B1I，40.92 MHz MCR）
  - `urban_stop_and_go.json`：城市走走停停 + 90° 转弯路线（M2-2）
  - `highway_cruise_900s.json`：≥900 s 跨分块持续流路线模板（M2-1）
