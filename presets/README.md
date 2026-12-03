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
  - `ub482_dynamic_urban.json`：UB482 主频动态 3/3 验收路线（GPS L1 / B1I / GLO G1，`loop=true`）
  - `ub482_dynamic_tunnel.json`：UB482 动态隧道遮挡 20 s + 热重捕评分模板（`--expect-outage 210:230`）
  - `multiband_wideband.json`：单 B210 宽带 `B1I + GPS L1 + GAL E1`（1568.259 MHz / 20.46 Msps / MCR 40.92 MHz / gain 89.75 dB 已闭环 `uf=0`；25 Msps 保留为可选高采样率档）
