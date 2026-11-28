# BeiDou B1I 验证记录

> 目标：用独立接收机验证自研 B1I 信号、D1 导航电文和 PVT，而不是只验证“看起来有相关峰”。

## 已实现

- RINEX 3 `C` 记录解析：BDT 时间、B1I 群时延、MEO/IGSO 星历。
- B1I 主码：2046 chip、2.046 Mchip/s、1 ms 周期。
- D1 导航电文：50 bit/s、20 ms/bit、300 bit 子帧、5 子帧/30 s。
- BCH(15,11) + BCH(30,15) 校验、30 bit 交织。
- NH20 二级码（`0x72B20`）。
- 子帧 1/2/3：时钟、星历参数。
- 子帧 4/5：72 页历书周期（36 分钟，每 30 s 一页），覆盖全部 SV 1–63：
  子帧 4 的 1–24 页为 SV 1–24，子帧 5 的 1–6 页为 SV 25–30，
  11–23 页按 AmID 1/2/3 扩展为 SV 31–43 / 44–56 / 57–63，
  第 8 页为 WNa，第 24 页为扩展健康页。
- 最小采样率 4.092 Msps，载波 1561.098 MHz。
- B210 发射使用 **40.92 MHz MCR**（40.92 / 10 = 4.092 Msps）；40 MHz 只能得到 4.0 Msps，`gnss-tx` 会拒绝。
- CLI / 后端 / Web 已接入单系统 `BeiDou B1I` 选项。

## 关键修复

### 1. D1 `toe` 字段拆分

BDS D1 的 `toe` 是 **17 位、LSB = 8 s**，不是 20 位：

- 子帧 2 的最高 2 位；
- 子帧 3 的低 15 位（10 位 + 5 位）。

旧实现按 20 位拆分，导致接收机解出的 `toe` 只有真实值的 1/8。例如 RINEX `toe=172800 s` 被解成 `21600 s`，卫星位置误差可达数千公里，PVT 完全失败。

### 2. BDS 轨道 Ω 节点参考时刻

BeiDou 的升交点赤经公式使用 **BDT toe**，而 BDT 比 GPS 时间慢 14 s：

```text
Ωk = Ω0 + (Ωdot - ωe) * tk - ωe * toe_BDT
```

如果使用 GPS 时间 toe，会产生固定约 **6.5 km 的东向偏移**。现在 `Ephemeris` 增加 `omega_ref_tow`，BDS 设为 BDT toe，GPS/Galileo 保持自身 toe。

### 3. D1 历书页（子帧 4/5）

手机在远端 Nairobi 冷启动时，如果只有本地 BDS 历书，会只搜索本地可见 PRN。
现在每个 30 s 帧按页号广播一个历书页，完整周期 72 页（36 分钟）：

- 子帧 4 的 1–24 页：SV 1–24；
- 子帧 5 的 1–6 页：SV 25–30；
- 子帧 5 的 11–23 页：扩展历书，AmID=1/2/3 分别对应 SV 31–43 / 44–56 /
  57–63（第三组只用 11–17 页）；
- 子帧 5 第 8 页：WNa 与 toa；
- 子帧 5 第 24 页：扩展健康页（AmID 选择 31–43 / 44–56 / 57–63 组）；
- 每个历书页含 `toa, sqrtA, e, ω, M0, Ω0, Ωdot, δi, a0, a1`，
  按 ICD 的 24/17/24/16/11 位字段和 2 的幂 LSB 编码。

基础页（1–30）的 `AmEpID` 由 0 改为 ICD 值 `11b`：GNSS-SDR 0.0.19 的 DNAV
解码器只有在收到 `AmEpID == 3` 的基础页后才解析扩展页（`i_AmEpID` 门限），
否则 SV 31–63 的历书会被直接丢弃。接收机解出的 1–30 页信息位与旧实现逐位
一致，只有该 2 bit 字段不同（golden 测试在解码后比对）。

接收机要收齐 SV 31–63 的历书需要完整的 36 分钟周期。

### 4. 子帧 4/5 的信息字编码（本次修复）

子帧 1–3 的每个信息字按「前 11 bit 为 A 码字、后 11 bit 为 B 码字」生成
BCH(15,11) 再交织；旧的子帧 4/5 编码却按「奇/偶位」拆分 A/B，接收机解交织
后历书字段会落到错误位置。GNSS-SDR 0.0.19 从不发布/保存历书记录
（`beidou_b1i_telemetry_decoder_gs.cc` 中发布语句被注释掉），所以这个错误
一直没被发现。现在子帧 4/5 与 1–3 使用相同的拆分，历书字段在接收机侧与
ICD/GNSS-SDR 的位置一致（`decoded()` 测试与 GNSS-SDR 遥测 dump 交叉验证）。

## 生成与验证命令

```bash
cd /home/emba/workspace/gnss/app

./target/release/gnss-sim \
  --rinex /home/emba/workspace/gnss/library/ephemeris/eph_3a7775a968/nav.rnx \
  --start 2026-11-24T04:25:00Z \
  --duration 180 \
  --fs 4092000 \
  --beidou --no-gps \
  --lat -1.2864 --lon 36.8172 --alt 1795 \
  --cn0 45 \
  --out /dev/shm/b1i

./scripts/test-b1i.sh /dev/shm/b1i/rf.iq /dev/shm/b1i/gnss-sdr
```

`test-b1i.sh` 会：

1. 从 `truth.csv` 读取可见 BeiDou PRN；
2. 生成 GNSS-SDR 配置；
3. 以 4.092 Msps、int16 IQ、B1I-only 模式运行；
4. 输出 `pvt.nmea`、`pvt.dat`、GPX/KML。

## 结果

### 静态 Nairobi

```text
位置：-1.2864, 36.8172, 1795 m
GNSS-SDR 末次 fix：-1.28649, 36.81737, 1810 m
参与解算：7 颗
平均误差：北向约 -6 m，东向约 +16 m
高度：约 1750–1850 m
```

### 运动轨迹

```bash
# 前 60 s 原地，60–120 s 向东 600 m（10 m/s），之后原地
python3 - <<'PY'
import math
lat=-1.2864; lon0=36.8172; alt=1795.0
mlon=111320.0*math.cos(math.radians(lat))
with open("/dev/shm/b1i_route.csv","w") as f:
    f.write("t,lat,lon,alt\n")
    for k in range(0,1801):
        t=k*0.1
        d=0.0 if t<60 else min((t-60)*10.0,600.0)
        f.write(f"{t:.3f},{lat:.9f},{lon0+d/mlon:.9f},{alt:.3f}\n")
PY
```

GNSS-SDR 在运动段给出：

```text
t=67 s ：约 93 m（truth 70 m）
t=105 s：约 477 m（truth 450 m）
t=168 s：36.82254（终点 36.82261）
```

B1I 只有 5–7 颗参与时定位噪声比 GPS 大，但位置持续跟随轨迹，终点正确。

## 手机实测（2026-11-24）

配置：

```text
4.092 Msps，MCR 40.92 MHz，gain 89.75 dB，CN0 50，
bds_max_sat=10，飞行模式，清 aiding 后重启手机
```

结果：

```text
可见：10
可用：10
状态：3D 定位
位置：-1.286392, 36.817244
高度：1760 m
精度：hAcc 9.9 m
C/N0：约 45–50
```

连续 3 分钟位置稳定。注意事项：

- 清 aiding data 后，手机 GNSS 引擎可能停止扫描；**重启手机**后恢复。
- CN0 55 会造成前端饱和，反而 0 颗可见；保持 50。
- B1I 需要比 GPS 更高的增益（89.75 对 85）。
- 完整历书需要 36 分钟（72 页周期），冷启动测试要留足时间。

## 当前限制

- 扩展历书 31–63 已广播（AmID 1/2/3，36 分钟周期）；子帧 5 第 7/8 页中
  SV 1–30 的健康字仍保持旧行为（全 0），UTC/系统时差未实现。
- GEO 卫星使用 D2，尚未实现，当前只选 MEO/IGSO。
- B1C/B2a 已实现信号链（仅自检）；B2b 仍是规划项。
