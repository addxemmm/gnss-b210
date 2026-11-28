# 信号验证矩阵与动态验证计划

> 更新：2026-11-27。范围：`gnss-b210` 已实现的 14 个单系统信号（含 QZSS L1 C/A）。
> 配套工具：`python/receiver_probe.py`（UB482 NMEA / GNSScope NDJSON 解析与判定）。
> 相关文档：`docs/TESTING.md`（GNSS-SDR 文件验证）、`docs/STATUS.md`（实现细节）、`docs/SAFETY.md`（发射红线）。

## 1. 状态分级

| 级别 | 含义 | 证据形式 |
|---|---|---|
| L0 实现 | 码/载波/电文进入 `gnss-sim`，CLI 与 Web 可单系统选择 | `cargo test`、生成 IQ |
| L1 自检 | 码相位、电文编码、BCH/LDPC/CRC、交织、相关峰由自研测试覆盖 | `cargo test -p gnss-core ...`、IQ 相关峰 |
| L2 软件接收机 | GNSS-SDR 能捕获、跟踪、解电文并出 PVT | `scripts/validate_iq.sh` PASS |
| L3 硬件接收机 | UB482 或手机真实锁定并出定位 | NMEA / GNSScope 日志 |
| L4 动态/长时 | 路线运动、持续流、长时间保持 | truth 对比、接收机轨迹 |

> `SELF-CHECK ONLY` = 没有可用的商用接收机链路，只能证明“生成侧正确”，不能证明“空口可被现成接收机接收”。

## 2. 两台接收机的实际能力

### 2.1 UB482（192.168.100.237:5001，1 Hz NMEA）

手册能力（NebulasII，双天线定向板）：

- BDS **B1I / B2I**、GPS **L1 / L2**、GLONASS **L1 / L2**、Galileo **E1 / E5b**、QZSS L1/L2、SBAS。
- 不支持：GPS L5 / L1C、Galileo E5a、BDS B1C / B2a / B2b / B3I。
- 注意：**B2I ≠ B2b**。两者都在 1207.14 MHz，但码、电文和调制不同，不能拿 UB482 的 B2I 当 B2b 验收。

本次实测：

- TCP 连接正常，1 Hz 输出 `GNGGA/GPGGA/GPGLL/GPGSA/GPGSV/GPGST/GPHDT/GPTRA/GPVTG/GPRMC/GPZDA`，校验和全部正确。
- 当前 **0 颗卫星、无定位**（GGA quality=0，GSA fix=1，GSV GPS=0）——链路通，但没有射频/天线输入。

### 2.2 手机（Xiaomi Mi 10，Android 13，GNSScope 1.0.0–1.2.0）

从 19 个 GNSScope 会话、7965 条 `state` 记录汇总（2026-11-25 ~ 2026-11-26）：

| 系统 | 频点 | 看到 | 参与定位 | 最大 C/N0 | 结论 |
|---|---|---|---|---|---|
| GPS | 1575.42 (L1) | 13340 | **9498** | 48.4 | 可做端到端 |
| GPS | 1176.45 (L5) | 3152 | 0 | 31.5 | 只能做“可见/频点”验证 |
| Galileo | 1575.42 (E1) | 4620 | **3432** | 41.0 | 可做端到端 |
| Galileo | 1176.45 (E5a) | 2811 | 0 | 30.1 | 只能做“可见/频点”验证 |
| BeiDou | 1561.098 (B1I) | 6104 | **3068** | 49.9 | 可做端到端 |
| BeiDou | 1176.45 (B2a) | 1513 | 0 | 25.4 | 只能做“可见/频点”验证 |
| BeiDou | 1575.42 (B1C) | 3 | 0 | 28.0 | 证据不足，视为不可用 |
| GLONASS | 1598–1605 (G1) | 4370 | **3428** | 33.3 | 可做端到端（真星空已用） |
| SBAS | 1575.42 | 838 | 0 | 34.5 | 不参与定位 |

关键结论：

- Mi 10 的 **GPS L5 / Galileo E5a / BDS B2a 射频前端能看到**，但 Android 定位解不算它们；因此这三类信号只能用 GNSScope 做“星号 + 频点 + C/N0”验证，不能用手机定位验收。
- B1C 在 Mi 10 上基本不可见；B2b/B3I 完全不可见。
- 手机日志里的 `location` 在 cold start 前可能还是上一次缓存位置，验收时要同时看 `fix/used`、`satellites[].used`、`nmea_utc`，并用 `--since` 限定本次测试窗口。
- **2026-11-27（GNSScope 1.2.0）**：室内真实天空 90 min / 5175 条 state，可见 28、无 fix、最大 C/N0 36.4；新解析器把 BDS 拆成 B1I 1561.098 与 B1C 1575.42 两个频点（旧版只显示主频点）。ADB 启停、`tag`、锁屏采集和 `phone_validate.py` 全流程已验证。
- **2026-11-27 GLONASS G1 手机端到端**：B210 10 Msps / 1602 MHz / gain 85 / C/N0 50，Nairobi；Mi 10 在 150 s 内 **GLO 7 used、3D Fix、C/N0 50.6**，位置 -1.2864/36.8172，`--band-only --require GLO:1602 --require-eph GLO` PASS。USB3 下 underflows=0。**动态路线运动也已用 Mi 10 实测正常可用**（用户确认，静态+动态均完成）。
- **2026-11-27 GPS L5 / GAL E5a / BDS B2a 单发手机负结果**：B210 20.46 Msps，USB3 underflows=0，但 Mi 10 均未出现对应 1176.45 MHz 信号（只见 L1/B1I 泄漏）。判断手机副频搜索需要主频辅助（L1/E1/B1I）或当前天线/滤波器不覆盖 L5；信号本身 GNSS-SDR 仍 PASS。

### 2.3 GNSS-SDR（服务器）

`scripts/validate_iq.sh` 支持 9 条链路；L1C/B1C/B2a/B2b 没有接收块，脚本会明确返回 `SELF-CHECK ONLY`（退出码 3），不会伪造 PASS。

## 3. 14 信号适配 / 验证总表

图例：✅ 已完成；🟡 有线/有硬件但未实测，或只能做部分验证；⛔ 该接收机不支持；— 不适用。

| 系统 | 信号 | 频点 MHz | 最小 fs | MCR | 实现 | 自检 | GNSS-SDR | UB482 | Mi 10 | 当前结论 |
|---|---|---|---|---|---|---|---|---|---|---|
| GPS | L1 C/A | 1575.42 | 2.5 | 40 | ✅ | ✅ | ✅ | ✅ 24 m | ✅ 3D Fix | 端到端完成（UB482 本轮复测） |
| GPS | L1C | 1575.42 | 2.046 | 40 | ✅ | ✅ | ⛔ 无链 | ⛔ | ⛔ | 仅自检 |
| GPS | L2C | 1227.60 | 2.046 | 40.92 | ✅ | ✅ | ✅ 26.9 m | ⛔ 单发不锁 | ⛔ | IQ 层 PASS；UB482 需 L1 辅助 |
| GPS | L5 | 1176.45 | 20.46 | 40.92 | ✅ | ✅ | ✅ 80.3 m | ⛔ | 🟡 单发未捕获 | IQ 层 PASS；USB3 20.46 Msps underflows=0；手机需 L1 辅助 |
| Galileo | E1 | 1575.42 | 2.5 | 40 | ✅ | ✅ | ✅ | ⛔ 本轮 0 星 | ✅ 3D Fix | 端到端完成（手机）；UB482 待配置 |
| Galileo | E5a | 1176.45 | 20.46 | 40.92 | ✅ | ✅ | ✅ 12.8 m | ⛔ E5b only | 🟡 单发未捕获 | IQ 层 PASS；USB3 20.46 Msps underflows=0；手机需 E1 辅助/L5 天线 |
| Galileo | E5b | 1207.14 | 20.46 | 40.92 | ✅ | ✅ | ✅ 36.5 m | 🟡 待配置 | ⛔ | IQ 层 PASS；USB3 已恢复，待 UB482 配置 |
| BeiDou | B1I | 1561.098 | 4.092 | 40.92 | ✅ | ✅ | ✅ | 🟡 跟踪 8 星/无 PVT | ✅ 3D Fix | 信号 PASS；UB482 PVT 待查 |
| BeiDou | B1C | 1575.42 | 2.046 | 40.92 | ✅ | ✅ | ⛔ 无链 | ⛔ | ⛔ 证据不足 | 仅自检 |
| BeiDou | B2a | 1176.45 | 20.46 | 40.92 | ✅ | ✅ | ⛔ 无链 | ⛔ | 🟡 单发未捕获 | 仅自检；USB3 underflows=0；手机需 B1I 辅助 |
| BeiDou | B2b | 1207.14 | 20.46 | 40.92 | ✅ | ✅ | ⛔ 无链 | ⛔ B2I≠B2b | ⛔ | 仅自检 |
| BeiDou | B3I | 1268.52 | 20.46 | 40.92 | ✅ | ✅ | ✅ 11.4 m | ⛔ | ⛔ | IQ 层 PASS；USB3 已恢复，待复测 |
| GLONASS | G1 C/A | 1602.0 中心 | 10 | 40 | ✅ | ✅ | ✅ 10.1 m | 🟡 待测 | ✅ 7 used / 3D Fix；动态 ✅ | **2026-11-27 手机静态+动态端到端 PASS**；USB3 10 Msps underflows=0 |
| GLONASS | G2 C/A | 1246.0 中心 | 10 | 40 | ✅ | ✅ | ✅ 25.9 m | 🟡 | — | **2026-11-27 GNSS-SDR PASS**（7 星、7275 PVT） |
| QZSS | L1 C/A | 1575.42 | 2.5 | 40 | ✅ | ✅ | ⛔ 无链 | ⛔ | ✅ GPS+QZSS：3 used / 3D Fix | **2026-11-27 QZSS used>0 PASS**；QZSS-only 手机不支持 |
| BeiDou | B2I | 1207.14 | 4.092 | 40.92 | ✅ | ✅ | ✅ 66.7 m* | 🟡 | ⛔ | **2026-11-27 基带等效 PASS**（B1I 链；同 2046 码 + D1/NH20） |

统计：

- 代码实现：16/16。
- 自研自检：16/16。
- GNSS-SDR：11/16 PASS；5 个无接收链/仅自检（L1C/B1C/B2a/B2b；QZSS 无链路）。
- 真实硬件端到端定位：4/16（GPS L1、GAL E1、BDS B1I、**GLO G1**）；QZSS 已通过 GPS+QZSS 组合达到 **3 used / 3D Fix**。
- 可通过现有两台接收机新增的硬件验证：**GPS L2C、GAL E5b、GLO G1/G2、GPS L1、GAL E1、BDS B1I/B2I**（UB482 + 手机），以及 L5/E5a/B2a 的“主频+副频”可见性验证。

## 4. 验证计划

### P0 环境与链路自检（0.5 天）

1. 部署本次后端修复并重启：
   ```bash
   git push deploy main
   ssh gnss-b210 'cd /home/emba/workspace/gnss/app && ./scripts/gnssctl.sh restart'
   ```
2. B210：`./scripts/doctor.sh`、FPGA MD5、serial 2548123、`GNSS_ALLOW_TX=1`。
3. UB482：确认 5001 有 NMEA、校验和正确；用 UPrecise（工作区有 `UPrecise-V2.0.1121.exe`）确认输出包含 `BDGSV/GLGSV/GAGSV`，而不是只有 `GPGSV`。
4. 手机：`adb devices`；用一键脚本自检（会安装 APK、授权、采集、拉日志）：
   ```powershell
   python python/phone_validate.py --serial e03e3272 \
     --apk ../gnsscope/app/build/outputs/apk/release/app-release.apk \
     --seconds 45 --screen-off --band-only --require GPS:1575.42 --min-cn0 10
   ```

PASS：`receiver_probe.py ub482` 能读到稳定 1 Hz 数据；手机脚本产出
`report_*.json`，`states` 覆盖采集时长，且 `--screen-off` 期间仍每秒写入。

> GNSScope 1.2.0 起支持 ADB Intent（`START/STOP/SNAPSHOT/EXPORT_NMEA`）和
> `tag`；前台服务保证锁屏/切后台继续记录。详见 `gnsscope/README.md`。

### P1 基线回归（GPS L1 C/A，半天）

目的：确认 RF 链路、衰减、手机/UB482 都正常，再动其它信号。

- 生成 90 s GPS L1，Nairobi（-1.2864, 36.8172, 1795）。
- UB482：等 60–120 s 冷启动，跑
  ```bash
  python3 python/receiver_probe.py ub482 --seconds 30 \
    --expect-lat -1.2864 --expect-lon 36.8172 --expect-alt 1795 --tolerance-m 30
  ```
- 手机：飞行模式、清 aiding，然后一键采集并和 truth 对齐：
  ```powershell
  python python/phone_validate.py --serial e03e3272 --seconds 120 \
    --tag gps_l1_p1 --screen-off \
    --truth runs/<run>/truth.csv \
    --expect-lat -1.2864 --expect-lon 36.8172 --expect-alt 1795 \
    --tolerance-m 30 --json-out phone_gps_l1.json
  ```

PASS：`location_fix`/`gga_fix` 为真、used ≥ 4、3D 误差 ≤ 30 m、C/N0 中位数
≥ 35 dB-Hz；`--truth` 的 `matched > 0` 且水平误差 ≤ 50 m、速度误差 ≤ 2 m/s。

### P2 UB482 新增链路（重点，1–2 天）

顺序按“硬件确定支持 + 价值”排：

1. **Galileo E5b**（UB482 明确支持，且 E5a 无硬件）
2. **GPS L2C**（L2 频点支持，确认 L2C 解调）
3. **GLONASS G1 C/A**（FDMA，验证 1602 MHz 中心与 k 偏移）
4. **Galileo E1**
5. **BeiDou B1I**
6. **GPS L1 C/A**（P1 已做，作为对照）

每个信号固定流程：

```bash
# 1) 生成（示例：E5b）
./target/release/gnss-sim --rinex "$RINEX" --start 2026-11-26T04:00:00Z \
  --duration 180 --fs 20460000 --freq 1207140000 \
  --galileo-e5b --no-gps --gal-max-sat 8 --cn0 50 \
  --lat -1.2864 --lon 36.8172 --alt 1795 --retime --out /tmp/val/e5b

# 2) 发射（传导/屏蔽，≥40 dB 衰减）
GNSS_ALLOW_TX=1 ./cpp/build/gnss-tx --file /tmp/val/e5b/rf.iq \
  --rate 20460000 --freq 1207140000 --gain 85 --bandwidth 20460000 \
  --mcr 40920000 --tx

# 3) 接收机判定
python3 python/receiver_probe.py ub482 --seconds 30 \
  --expect-lat -1.2864 --expect-lon 36.8172 --expect-alt 1795 --tolerance-m 30
```

单信号参数速查：

| 信号 | 生成开关 | fs | freq |
|---|---|---|---|
| GPS L1 C/A | 默认 | 2 500 000 | 1575420000 |
| GPS L2C | `--gps-l2c` | 2 046 000 | 1227600000 |
| Galileo E1 | `--galileo --no-gps` | 2 500 000 | 1575420000 |
| Galileo E5b | `--galileo-e5b --no-gps` | 20 460 000 | 1207140000 |
| BeiDou B1I | `--beidou --no-gps` | 4 092 000 | 1561098000 |
| GLONASS G1 | `--glonass --no-gps` | 10 000 000 | 1602000000 |

PASS（每个信号）：UB482 连续 ≥ 30 s 有 2D/3D fix、used ≥ 4、3D 误差 ≤ 30 m；`GST` RMS ≤ 5 m（静态）。

失败时的分流：

- 0 颗星：先查 B210 中心频率/采样率/MCR、衰减是否过大、UB482 天线口是否接到衰减器。
- 有星不定位：看电文是否解出（GNSS-SDR 同时跑同一段 IQ）、看 UB482 是否需要清 almanac/冷启动、看时间是否与当前 UTC 差太多。
- 定位偏：先对照 truth，再查该系统的坐标/时标（BDS BDT、GAL GST、GLO UTC+3 h）。

### P3 手机可见性验证（L5 / E5a / B2a，0.5 天）

这三类手机不参与定位，只看“星号 + 频点 + C/N0”：

```powershell
python python/phone_validate.py --serial e03e3272 --seconds 60 --tag gps_l5_p3 `
  --band-only --require GPS:1176.45 --min-cn0 20
python python/phone_validate.py --serial e03e3272 --seconds 60 --tag gal_e5a_p3 `
  --band-only --require GAL:1176.45 --min-cn0 20
python python/phone_validate.py --serial e03e3272 --seconds 60 --tag bds_b2a_p3 `
  --band-only --require BDS:1176.45 --min-cn0 18
```

PASS：目标频点出现 ≥ 10 个 state、至少 1 颗 PRN、C/N0 达到上表阈值；不要求 fix
（`--band-only`）。注意：1176.45 MHz 上 GPS L5 / GAL E5a / BDS B2a 共用，必须靠
`sys` 字段区分；一次只发一个系统。

### P4 仅自检类硬件缺口（L1C / B1C / B2b，B3I 已过 GNSS-SDR）

现状：GNSS-SDR 无对应接收链，UB482 和 Mi 10 也不支持。

可选路径（按成本排序）：

1. **PocketSDR**：开源 SDR 接收机，支持 L1C/B1C/B2a/B2b 等新信号，最契合当前“自研信号 + 开源验证”的路线；可用现有 B210 或 RTL-SDR 采样。
2. **借/购 UM980 / UM982**：全系统全频点（含 B1C/B2a/B2b/B3I/L5/E5a），一次补齐全部缺口；注意其 NMEA/二进制输出配置。
3. 自研轻量相关器：在 `python/` 增加“单 PRN 码相位 + 电文前导 + CRC”检查，作为最低成本的 IQ 级存在性证明（不能替代定位）。

PASS 判据（PocketSDR/UM98x）：捕获 + 电文 CRC 通过 + PVT；仅相关器：正确码相位峰 z-score、前导/PRN/CRC 通过。

### P5 动态与长时（1–2 天）

前提：P1–P3 静态通过。

- 路线：≥ 600 s，含加速/匀速/减速/停车；`loop=true` 持续流。
- 同时记录：truth.csv、UB482 NMEA（`--save`）、手机 NDJSON。
- 比对：起点/终点坐标、平均速度、最大速度误差；定位连续性（掉点次数）。

PASS：UB482/手机 fix 不中断（允许冷启动前 120 s 空窗）；终点误差 ≤ 50 m；速度误差 ≤ 1 m/s（无 GPSDO，按相对值判定）。

### P6 自动化与留档

每个信号跑完把结果追加到表格（建议 `docs/VALIDATION_RESULTS.csv`）：

```text
date,signal,fs,freq,receiver,fix,used,cn0_max,err_3d_m,result,log
```

`receiver_probe.py` 已统一输出 `RESULT: PASS/FAIL`，可直接作为 CI/脚本门禁。

## 5. 已知风险与注意事项

1. **UB482 当前 0 星**：先确认天线/传导链路，不要直接怀疑信号生成。
2. **NMEA 只有 GP 语句**：若配置为 GPS-only 输出，会看不到 BDS/GAL/GLO；用 UPrecise 打开多系统语句。
3. **手机需冷启动**：飞行模式 + 清 aiding；热启动会优先用缓存星历，掩盖问题。
4. **单系统限制**：CLI 会拒绝组合信号；测试时不要同时开 GPS+Galileo。
5. **无 GPSDO**：绝对时间/速度精度有限，静态位置和相对运动优先。
6. **B2b ≠ B2I**：不要用 UB482 的 B2I 结果给 B2b 背书。
7. **发射安全**：传导/屏蔽、≥40 dB 衰减、假负载/屏蔽箱，禁止空口；FPGA MD5 不匹配拒绝发射。
8. **B210 MCR**：2.5/10 Msps → 40 MHz；2.046/4.092/20.46 Msps → 40.92 MHz。MCR 选错会导致实际采样率不符，接收机必然失败。

## 6. 本轮已确认的事实（2026-11-26）

- `/api/v1/quick/start` 的 400 是 API 白名单过期，已改为从 `SIGNAL_PROFILES` 派生；全部 14 个信号均可进入生成链路。
- UB482 5001 端口可用，NMEA 校验和正常，但当前无卫星（无射频输入）。
- 手机 ADB 可用（Mi 10 / Android 13），GNSScope 正常写 NDJSON。
- 历史日志证据：GPS L1、BDS B1I 有模拟信号 3D Fix；GPS L5、GAL E5a、BDS B2a 可见但未参与定位；B1C/B2b/B3I 无硬件证据。

## 7. 2026-11-26 动态测试记录（本轮）

测试点：`37.678960554, -87.388600711, 1795 m`；B210 → 衰减/传导 → UB482。
所有发射均为单系统、`GNSS_ALLOW_TX=1`、FPGA 校验通过。

| 时间 (UTC) | 信号 | 配置 | UB482 结果 | 结论 |
|---|---|---|---|---|
| 04:44–04:48 | GPS L1 C/A | 2.5 Msps / 40 MHz / gain 85 / C/N0 45 | **10 星 / 3D fix / C/N0 42 / 3D 误差 24 m** | PASS，链路基线正常 |
| 04:41–04:44 | GPS L2C | 2.046 Msps / 40.92 MHz | 0 星，持续 2.5 min | 单独 L2C 无法锁定 |
| 04:48–04:58 | Galileo E1 | 2.5 Msps / 40 MHz | 0 星（`unmask GAL` 后仍 0） | Galileo 未进入跟踪 |
| 04:59–05:10 | BeiDou B1I | 4.092 Msps / 40.92 MHz | **8 星 / C/N0 45–47 / BDGSA 3D**，但 GGA quality=0、`BESTPOSA=INSUFFICIENT_OBS` | 跟踪正常，PVT 不出解 |
| 05:12–05:17 | GPS L1 C/A 复测 | 同 04:44 | 0 星；`ANTENNAA,OFF,OFF,OFF` | 天线/射频输入已断开 |
| 05:17–05:21 | BeiDou B1I 复测 | 同 04:59 | 0 星；天线仍 OFF | 同上，测试无效 |

关键诊断：

1. **B210 当前是 USB 2.0（480 Mbps）**。`uhd_usrp_probe` 输出 `Operating over USB 2.`，
   `/sys/bus/usb/devices/1-1/speed=480`，内核从 2026-11-24 08:57 UTC 起就是
   `new high-speed USB device`。20.46 Msps（L5/E5a/E5b/B3I）实测只有约 10 Msps
   有效速率、`underflows≈25 万`，波形被拉长/丢样，接收机不可能锁定。
2. **UB482 天线状态为 OFF/OFF/OFF**。用命令口 5002 发送 `ANTENNAA` 得到：
   `#ANTENNAA,...,;OFF,OFF,OFF,0`。05:10 之后所有“0 星”结果都是因为没有射频输入，
   不能归因于信号生成。
   > 2026-11-26 晚已恢复 B210 USB3（5000M / `Operating over USB 3`），20.46 Msps
   > 可正常发射；本节的 USB2 记录保留为故障快照。UB482 后续离线，见第 9 节。
3. **B1I 信号本身是好的**。用当前二进制重新生成 120 s B1I IQ 并跑
   `scripts/validate_iq.sh BDS_B1I`：8 颗捕获/跟踪、DNAV 星历保存、3209 个 PVT、
   末次 3D 误差 22.2 m（last-10% 中位数 7.0 m），**PASS**。
4. UB482 对 B1I 的 `BESTPOSA` 返回 `INSUFFICIENT_OBS`、`OBSVMA` 有观测记录，
   说明“有观测、无可用星历/解算”。下一步要在天线恢复后：
   - 拉长 B1I 到 ≥ 10 min，确认 D1 星历是否被 UB482 解出；
   - 用 `BESTPOSA`/`OBSVMA` 对比 L1（L1 应返回 `SOL_COMPUTED`、跟踪状态不同）；
   - 若仍无解，检查 UB482 对 D1 电文/NH20 的解调门限（GNSS-SDR 能解，说明生成侧
     至少符合 ICD）。
5. UB482 固件：`VERSIONA` → `UB482 R3.00Build20655`，授权串
   `B123G12R12E15bS1Z12-...`，包含 BDS B1/B2/B3、GPS L1/L2、GLO L1/L2、
   Galileo E1/E5b。`unmask GAL`、`unmask GPS`、`unmask BDS` 均返回 OK；
   `MODE ROVER` 返回 OK。未执行 `saveconfig`，这些临时改动掉电即恢复。
6. UB482 的 NMEA 输出规则：输入命令用 `GPGSV`，输出按系统自动变为
   `GPGSV/GBGSV/GLGSV/GAGSV`。B1I 测试中已看到 `$BDGSV`/`$BDGSA`，说明 BDS
   输出正常；E1 测试中没有 `$GAGSV`，说明 Galileo 没有进入跟踪（不是 NMEA 没开）。

立即待办（按顺序）：

1. **恢复 ANT1**：接回衰减/传导链路，`python3 python/receiver_probe.py ub482 --seconds 5`
   应先打印 `antenna: ON,...`，再跑一次 GPS L1 基线。
2. **恢复 USB3**：换线/换口/去掉 Hub，确认 `uhd_usrp_probe` 显示
   `Operating over USB 3`，`lsusb -t` 为 `5000M`；否则 E5b/L5/E5a/B3I 不测。
3. **UB482 单频限制**：L2C/E5b 可能要求 L1/E1 同系统辅助；当前 CLI 一次只发一个
   信号。若 UB482 不能在单频模式下锁定，需要：
   - 方案 A：用 PocketSDR/UM980 等能独立捕获 L2C/E5b 的接收机；
   - 方案 B：给模拟器增加“同系统多频”合成（GPS L1+L2C、GAL E1+E5b），
     需要两个 TX 通道或宽带合成，B210 单通道无法同时覆盖 1575/1227 MHz。
4. **B1I PVT**：天线恢复后先复测；若仍 `INSUFFICIENT_OBS`，再决定是否补 D1 UTC/
   健康页或调整电文参数。BDS UTC/系统时差在 UB482 侧显示为内置值
   （`BDSUTCA`），当前不是唯一阻塞点。
5. **Galileo E1**：天线恢复后先确认 `unmask GAL` + `GPGSV 1` 能看到 `$GAGSV`；
   若仍无，检查 UB482 的 signal group / 固件配置（用 UPrecise 查看）。
6. **手机**：ADB 已从 USB 切到无线（`192.168.100.210:33445`）；测试时用
   `receiver_probe.py phone --pull --latest 1 --since <UTC>`，注意 `--since` 用 UTC。

工具更新：

- `receiver_probe.py ub482` 现在会先查 5002 的 `ANTENNAA`，天线 OFF 时直接警告并判 FAIL。
- NMEA 采集会在 TCP 被接收机断开时自动重连，直到采样时长结束（UB482 网络桥会主动
  断连接）。

## 8. QZSS L1 C/A 实现与验证（2026-11-26/27）

实现内容：

- RINEX `J` 记录解析（PRN 1–10），纳入 retime；QZO 轨道偏心率可达 0.075，
  因此 QZSS 记录使用 0.10 的上限（GPS 仍为 0.05）。
- QZSS 专用 C/A 码（PRN 193–202），按 IS-QZSS-PNT Table 3.2.2-2 的 G2 初始状态生成；
  单测 `qzss_first_chips_match_icd` 对 193–202 的前 10 chip 全部通过，且确认不等于 GPS 8 码。
- QZSS LNAV 子帧 4/5（Data ID = 3）：
  - SV ID 1–10：各 QZSS 卫星历书页；
  - SV ID 51：历书 epoch/health 页；
  - SV ID 56/61：广域/日本近邻电离层 + UTC 参数页（与 GPS 页 18 布局相同）；
  - 四帧循环覆盖历书、UTC、电离层页。
- IODC 两个 MSB 固定为 00；**AODO 固定为 `11111`（31，未使用）**，与
  IS-QZSS-PNT Table 4.1.2-16 一致（此前误用 30，会导致手机不解星历）。
- `--qzss-ignore-health`：台架测试时忽略 RINEX 的 L1 C/A health 位并强制健康，
  用于在只有 2 颗健康 QZSS 的星历日也能验证码/电文/PVT 链路。
- `gnss-sim --qzss`、CLI/API/Web 的 `QZSS L1 C/A` 选项、profile、MCR 40 MHz；
  `quick/start` 支持 `qzss_ignore_health`。

服务器生成验证（东京 35.6762N, 139.6503E，`--qzss-ignore-health`）：

```text
PRN 194  az 162.5  el 70.4  C/N0 45
PRN 196  az 202.5  el 53.2
PRN 199  az 201.0  el 46.5
PRN 201  az 120.0  el 27.4
PRN 200  az 243.3  el 24.2
PRN 195  az 178.6  el  5.6
truth: QZSS,L1 C/A,194/195/196/199/200/201
SigMF: gnss:constellation=QZSS, gnss:signal=L1 C/A
```

手机（Mi 10 / GNSScope 1.2.0）验证（2026-11-27，gain 85 / C/N0 50 / 150 s）：

| 阶段 | 手机结果 |
|---|---|
| GPS 码（错误实现，早期） | 识别为 GPS 8，eph=true，不定位 |
| QZSS 专用码 + 历书 | 识别为 QZS，eph=0 |
| 加 QZO 解析、UTC/iono 页、AODO=31 | **QZS 5 颗可见，C/N0 最高 49.4，eph=true（2010 条记录，5 PRN），alm=true** |
| QZSS-only 采集 | `used=0`、无 fix（手机 PVT 不单独使用 QZSS） |
| **GPS+QZSS 同频诊断**（`--with-gps`） | **QZS 3 used、GPS 7 used、3D Fix @ 35.676205/139.650325，QZS eph=351、C/N0 47.4** |

自动判定：

```powershell
python python/phone_validate.py --serial e03e3272 --seconds 120 --tag qzss `
  --band-only --require QZS:1575.42 --require-eph QZS --min-cn0 15
```

PASS：`QZS 1575.420 MHz` 出现 ≥10 个 state、C/N0 达标，且 `eph` 记录 >0。

结论：

- QZSS 码、LNAV 历书、epoch/health、UTC/电离层页、IODC/AODO 已按 ICD 打通；
  手机能够解出 QZSS 星历，这是此前 `eph=0` 的根因修复。
- **GPS+QZSS 同频诊断（`--with-gps`）已让手机把 QZSS 纳入 PVT：QZS 3 used、3D Fix。**
  QZSS-only 仍不出 fix，因为 Mi 10 的 PVT 不单独使用 QZSS；组合诊断只用于验证，不改变默认单系统行为。
- UB482 当前 5001 可连接但 0 星、仅 `GPGSA/GPGSV`，QZSS signal group 仍未生效；
  QZSS 独立接收机验收继续挂在 UB482/其他接收机上。

### 8.1 2026-11-27 追加：单星计划修复 + QZSS-only 复测

现象：

- QZSS-only 路线（`s_075442`）生成日志只有 **1 颗**：PRN 196，仰角 11°；
- 源 RINEX `J` 记录里，只有 J04（→196）的 health bit0=0，其余 5 颗 L1 C/A 被标为不健康；
- `select_qzss` 按 health bit0 过滤后只剩 1 颗，单星无法定位，手机也始终 `eph=0`。

修复（`826637b`）：

- `build_qzss_channels` 在健康记录 < 4 时自动回退到全部记录，并打印
  `warning: only N healthy QZSS L1 C/A record(s); using M for bench simulation`；
- 广播时 health 仍强制为 0，接收机看到一致的星座；
- 东京（35.6762/139.6503）mask 5°：**6 星**
  （194 el 84.2°、195 52.7°、199 46.6°、201 28.9°、200 24.1°、196 7.8°）。

复测（QZSS-only，gain 75 / C/N0 50 与 gain 89.75 / C/N0 55 各 180 s）：

| 配置 | 手机结果 |
|---|---|
| gain 75 | QZS 3 颗（194/195/196），C/N0 48–49.6，`eph=0`，`used=0` |
| gain 89.75 | QZS 3 颗，C/N0 最高 54.5，`eph=0`，`used=0` |

判断：

- 码、载波、捕获、C/N0 都正常，问题不在链路余量；
- QZSS-only 下手机不保存 QZSS 星历，与此前记录一致（QZSS-only 不出 fix）；
- **组合诊断 `--with-gps` 才能让手机 `eph`+`used>0`（历史结果 QZS 3 used / 3D Fix），但它不计入 QZSS 单系统适配**；
- 单系统优先：先完成 GPS/GAL/B1I/GLO 的静态+动态，再考虑组合诊断（低优先级，暂缓）；
- 生成侧可补 300 bit 子帧导出 + 独立解码，排除电文位级问题（可选）。

### 8.2 2026-11-27 手机分地区测试（静态 / 动态）

测试原则：每个系统选在其运营区内；手机（Mi 10，飞行模式 + 清 aiding）逐信号单测。

| 信号 | 地点 | 模式 | 结果 |
|---|---|---|---|
| QZSS 单系统 | 东京 35.6762/139.6503 | 静态 200 s ×2 档增益 | ⛔ 3 颗 QZS 可见、C/N0 48–54.5，仍 `eph=0`、`used=0`、无 fix |
| QZSS + GPS 诊断组合（`with_gps=true`，**不计入单系统**） | 东京 35.6762/139.6503 | 静态 200 s | 参考：QZS 3/3 used、eph=259、GPS 7 used、3D Fix |
| QZSS + GPS 诊断组合（`with_gps=true`，**不计入单系统**） | 东京 35.6762/139.6503 | 动态 300 s 路线 | 参考：QZS 3/3 used、eph=346、GPS 4 used、3D Fix |
| GLONASS G2 C/A | 莫斯科 55.7558/37.6173 | 静态 200 s | ⛔ 1246 MHz 未出现（手机不支持 GLO L2） |
| BeiDou B2I | 北京 39.9042/116.4074 | 静态 200 s | ⛔ 1207.14 MHz 未出现（手机不支持 B2I） |

结论：

- **Mi 10 单系统可用的仿真信号只有 4 个**：GPS L1 C/A、Galileo E1、BeiDou B1I、GLONASS G1。
- **QZSS 单系统未适配**：即使 6 星发射、3 星可见、C/N0 54.5，仍 `eph=0`、`used=0`；
  早期 `eph=true` 记录来自旧构建，当前构建不可复现。
- GPS+QZSS 诊断组合能出 PVT，但它依赖 GPS 提供时间/观测，**不能算 QZSS 单系统适配**；
  组合动态按低优先级暂缓，先完成全部单系统。
- G2 / B2I 的下一步只能靠 UB482 或其他接收机；手机侧判定为不支持。
- L5 / E5a / B2a 需要主频+副频同时发射，一台 B210 共 LO 无法实现，需第二台 SDR。

### 8.3 单系统 600 s 路线（2026-11-27）

方法：非 loop，一次生成完整 600 s IQ（带 `truth.csv`），B210 连续发射，
手机 `phone_validate.py --truth ... --truth-tolerance-m 50 --truth-speed-tolerance-mps 2`。

| 信号 | 地点 | 匹配历元 | 水平 | 3D | 速度误差 |
|---|---|---:|---:|---:|---:|
| GPS L1 C/A | 内罗毕 | 5 | 4.7 m | 32.9 m | −0.02 m/s |
| Galileo E1 | 内罗毕 | 333 | 1.0 m | 25.8 m | +0.02 m/s |
| BeiDou B1I | 北京 | 272 | 9.3 m | 10.8 m | −0.12 m/s |
| GLONASS G1 | 莫斯科 | 196 | 8.4 m | 23.3 m | −0.88 m/s |

关键问题与结论：

1. **B1I 首次失败不是生成问题**：09:42 的 600 s 运行中手机 BDS 11–13 颗、C/N0 49.7，
   但 `eph=0`、`used=0`；同一时段生成的 120 s B1I IQ 用 GNSS-SDR 验证为
   `Ephemeris saved / 2374 PVT / PASS`。**重启手机后重跑同一 B1I 600 s 立即 PASS**
   （272 历元、水平 9.3 m）。说明 Mi 10 从 Galileo 切到 B1I 时 GNSS 引擎会卡在旧状态。
2. GLONASS G1 在莫斯科 600 s 正常：7 个 FDMA 频点全部 used，速度误差 −0.88 m/s。
3. GPS 600 s 只匹配 5 个 fix 历元（cold start + 城市路线，fix 间歇），但误差与速度达标；
   跨分块持续流仍作为 P2 单列。
4. 跨系统测试建议：**每次切换星座前重启手机**，否则可能出现“信号可见但 `eph=0`”的假失败。

## 9. 下一步计划表（2026-11-27）

环境备注：B210 已恢复 **USB 3.0（5000M）**；2.5 Msps QZSS/GPS、10 Msps GLONASS G1/G2、20.46 Msps 均已实测 underflows=0。B210 两路 TX 共 LO，`--channel 0|1` 只选端口；手机走 USB ADB `e03e3272`；UB482 `192.168.100.237` 已在线（5001/5002 可连），但当前 0 星、仅 `GPGSA/GPGSV`。

| 优先级 | 任务 | 验收 | 依赖 |
|---|---|---|---|
| P0 | 交接自检：`doctor.sh`、`build.sh`、`pytest`、`npm build`；确认 `library/ephemeris` | 服务健康、测试全绿、`quick/defaults` 路径正确 | main `4efcd8b` 或更新 |
| ~~P1~~ | ~~QZSS 剩余页：UTC/电离层（SV56/61）~~ | **已完成**：QZO e>0.05、AODO=31、SV56/61、`--qzss-ignore-health`；手机 `eph=true`（5 PRN） | 2026-11-27 |
| ~~P1~~ | ~~QZSS PVT/`used>0`~~ | **已完成**：`--with-gps` 诊断组合，QZS 3 used / 3D Fix | 2026-11-27 |
| P1 | GPS L5 / GAL E5a / BDS B2a：主频+副频诊断组合 | 副频可见且 C/N0 达标 | 需要 `--with-l5` / `--with-e5a` / `--with-b2a` 类似诊断 |
| ~~P2~~ | ~~GLONASS G2~~ | **已完成**：GNSS-SDR PASS，7 星，7275 PVT，3D 25.9 m | 2026-11-27 |
| ~~P2~~ | ~~BeiDou B2I~~ | **基带等效 PASS**：12 星，1929 PVT，3D 66.7 m；RF 待 UB482 | 2026-11-27 |
| P2 | BeiDou B2I 射频验收 | UB482（支持 B2I）跟踪/PVT | UB482 当前天线 OFF/0 星 |
| P2 | SBAS L1：合成 GEO + 250 bps 电文 | 手机/UB482 可见 SBAS | 中等工作量 |
| P3 | L2C/E5b 硬件：同系统主频辅助 | UB482/其他接收机锁定 L2C/E5b | 需同系统双频或第二台 SDR |
| P3 | B1I UB482 PVT：星历/UTC/健康页 | `BESTPOSA` 不再是 `INSUFFICIENT_OBS` | GNSS-SDR 已 PASS |
| ~~P3~~ | ~~GLONASS G1 手机/UB482 星历与 PVT~~ | **已完成**：手机 7 used / 3D Fix | 2026-11-27 |
| P3 | SDR 抽象：HackRF/bladeRF/Pluto 实际驱动 | 至少一个非 UHD 驱动能发射 | 当前仅 uhd 实现 |
| P4 | 动态/长时：≥600 s 路线、持续流 | fix 连续、终点 ≤50 m、速度 ≤1 m/s | 无 GPSDO，按相对值 |
| P4 | 校准：功率/群时延/频偏/相位 | 校准表 + 报告 | 回环/外部参考 |
| P5 | PocketSDR / UM980/UM982 | L1C/B1C/B2a/B2b/QZSS 端到端 | 当前无商用接收链 |

**下一会话按 P0 → P1 → P2 执行；每次改完更新本文件的矩阵和此表。**
