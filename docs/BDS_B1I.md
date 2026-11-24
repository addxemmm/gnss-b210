# BeiDou B1I 验证记录

> 目标：用独立接收机验证自研 B1I 信号、D1 导航电文和 PVT，而不是只验证“看起来有相关峰”。

## 已实现

- RINEX 3 `C` 记录解析：BDT 时间、B1I 群时延、MEO/IGSO 星历。
- B1I 主码：2046 chip、2.046 Mchip/s、1 ms 周期。
- D1 导航电文：50 bit/s、20 ms/bit、300 bit 子帧、5 子帧/30 s。
- BCH(15,11) + BCH(30,15) 校验、30 bit 交织。
- NH20 二级码（`0x72B20`）。
- 子帧 1/2/3：时钟、星历参数。
- 子帧 4/5：当前只发帧头与有效校验，数据字为零（不含历书/UTC）。
- 最小采样率 4.092 Msps，载波 1561.098 MHz。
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

## 生成与验证命令

```bash
cd /home/emba/workspace/gnss/app

./target/release/gnss-sim \
  --rinex /home/emba/workspace/gnss/data/eph/eph_3a7775a968/nav.rnx \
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

## 当前限制

- D1 子帧 4/5 无历书/UTC：远端 Nairobi 的手机冷启动可能缺少 BDS 历书，需要后续实现。
- GEO 卫星使用 D2，尚未实现，当前只选 MEO/IGSO。
- 未做 B1I 手机实测；GNSS-SDR PVT 已通过。
- B1C/B2a/B2b/B3I 仍是规划项。
