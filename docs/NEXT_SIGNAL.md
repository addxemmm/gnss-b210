# 信号扩展记录：Galileo E5b/E5a、GPS L5/L2C/L1C、GLONASS G1（已完成并验证）、BeiDou B2a/B1C/B2b（信号链完成、仅自检）

> **状态（2026-11-25 增补）**
> - **GPS L1C：信号链已完成、仅有自检**（commit 见 `feat/gps-l1c`）。Weil 码、
>   1800 chip 导频二级码、CNAV-2（BCH(51,8) + LDPC(1200,600)/(548,274) +
>   CRC-24Q + 46×38 交织）、L1C-D BOC(1,1) + L1C-P TMBOC(6,1,4/33) 正交、
>   1575.42 MHz、最小 2.046 Msps。GNSS-SDR 无 L1C 接收链，`validate_iq.sh
>   GPS_L1C` 只报告 SELF-CHECK ONLY；接收机验收待后续。
> - **BeiDou B2a：信号链已完成、仅有自检**。B2a-D/B2a-P + B-CNAV2（CRC-24Q +
>   GF(64) LDPC(96,48)），`validate_iq.sh BDS_B2A` 只报告 SELF-CHECK ONLY；
>   接收机验收待后续。
> - **BeiDou B1C：信号链已完成、仅有自检**（`feat/bds-b1c`）。Weil 码（10243
>   Legendre + 截断，63 PRN，数据/导频各 10230 chip/10 ms/1.023 Mchip/s）、
>   1800 chip 导频二级码（100 sps、18 s）、B-CNAV1 1800 symbol/18 s（BCH(21,6)
>   + BCH(51,8)、SF2 600 bit LDPC(200,100)、SF3 264 bit LDPC(88,44)、CRC-24Q、
>   36×48 交织）、B1C-D BOC(1,1) + B1C-P QMBOC(6,1,4/33) 正交、1:3 功率；
>   1575.42 MHz、最小 2.046 Msps。自带 B-CNAV1 自检解码（BCH/LDPC/CRC/星历/UTC
>   回环）。GNSS-SDR 0.0.19 无 B1C 接收链，`validate_iq.sh BDS_B1C` 只报告
>   SELF-CHECK ONLY；接收机验收待后续。
> - **BeiDou B2b：信号链已完成、仅有自检**（branch `feat/bds-b2b`）。B2b_I 单数据支路
>   （ICD 只定义 I 支路；无导频、无二级码）、53 个码（PRN 6–58，逐项核对 ICD 表 5-1）、
>   B-CNAV3 1000 sps / 1 s / 1000 symbol（16 bit 前导 0xEB90 + PRN 6 + 保留 6 +
>   GF(64) LDPC(162,81) 972 bit）、CRC-24Q、MT10/30/40；1207.14 MHz、20.46 Msps、
>   BPSK(10)。`validate_iq.sh BDS_B2B` 只报告 SELF-CHECK ONLY（退出码 3）；GNSS-SDR
>   无 B2b 接收链，接收机验收待后续。

> **2026-11-25 追加：为什么下一步是 GLONASS L1 C/A（G1）**
>
> 安装的 GNSS-SDR 0.0.19 只支持 GPS L1/L2C/L5、Galileo E1/E5a/E5b、
> BeiDou B1I/B3I、GLONASS L1/L2。B2a、B1C、L1C、E6 都无法用现成接收链验证；
> 而 GLONASS L1 C/A **有完整的 GNSS-SDR 1G 接收链，手机也实际接收 G1**，
> 因此它是剩余信号中“可端到端验证 + 手机可观测”价值最高的一个。
> 本轮实现选择：
> - **FDMA 中心 1602.0 MHz**，`fs = 10 Msps`。GNSS-SDR 的 `Acquisition_1G` /
>   `Tracking_1G` 内部按 `k*0.5625 MHz` 加频点偏移，所以 IQ 必须以 1602 MHz
>   为中心；`--freq` 只接受 1602 MHz（±1 Hz）。
> - 每颗星一个 `Channel`，载波 `1602 MHz + k*562.5 kHz`；码为所有星共用的
>   511 chip m 序列（511 kchip/s、1 ms），`k` 取 RINEX `R` 记录的频率字段
>   （与 GNSS-SDR 的 `GLONASS_PRN` 表一致）。
> - 轨道用 PZ-90 状态矢量 + RK4（与 RTKLIB `geph2pos` 相同的 60 s 步长、
>   J2 与旋转坐标系方程），时钟 `-tau_n + gamma*dt`；GLONASS 时间 = UTC+3 h。
> - 电文实现 GNAV 字 1–5（星历 + 时钟/UTC/日号），字 6–15 为合法但空的历书
>   （已知缺口；显式 `--prns` 的 GNSS-SDR PVT 不需要历书）。
>
> **验证结果（2026-11-25，文件源）**：120 s / 10 Msps / 1602 MHz，GNSS-SDR 0.0.19
> `1G` 链捕获/跟踪 6 颗（R22/R07/R06/R21/R23/R13），C/N0 42–52.5 dB-Hz，
> GNAV CRC 正确并解出星历/UTC，4155 个 PVT；最后历元 2D 2.0 m、3D 10.1 m。
> 垂直 −10 m 主要来自“PZ-90 坐标按 WGS84 解释”（GNSS-SDR/RTKLIB 同样不做
> Helmert 变换，保持两端一致）以及未建模的电离层/对流层。当前缺口：
> 历书字 6–15 为零填充；RINEX 2 GLONASS 记录未解析（服务器文件为 RINEX 3.05）；
> 跨 GLOT 午夜的场景需要 N_T/日号重新选择星历（验证时选在同一 GLOT 日）。
>
> 下文保留最初的 E5b/L5/L2C 选型分析作为设计记录。

> **状态（2026-11-25）**
> - **Galileo E5b：已完成并验证**（commit `ea8ecc9`）。`validate_iq.sh GAL_E5B` PASS：
>   6 颗捕获/跟踪、586 个 PVT、3D 误差 36.5 m。
> - **B3I 40 km 偏差已定位**：不是信号问题，是 GNSS-SDR B3I 跟踪块
>   `extend_correlation_symbols` 默认 1 ms（D1 为 20 ms）。验证脚本已注入 20，
>   B3I 240 s 文件 PASS（3D 11.4 m）。
> - **GPS L5：已完成并验证**（commit `d97c162`，合并 `b443054`）。`validate_iq.sh GPS_L5` PASS：
>   5 颗捕获/跟踪、1495 个 PVT、3D 误差 80.3 m。
> - **Galileo E5a：已完成并验证**（commit `421cb32`，合并 `9baea1b`）。`validate_iq.sh GAL_E5A` PASS：
>   8 颗捕获/跟踪、30 个 F/NAV 页 CRC 正确、900 个 PVT、3D 误差 12.8 m；手机可验证。
> - **GPS L2C：已完成并验证**（`validate_iq.sh GPS_L2C` PASS：6 颗、C/N0 42.6 dB-Hz、
>   3904 个 PVT、3D 26.9 m @120 s）。CM/CL 码表已用 IS-GPS-200M + GNSS-SDR + GNSS-matlab
>   三方核对；GNSS-SDR 只相关 CM（CL 时隙零化，约 3 dB 损失），采集多普勒步长需 10 Hz。
> - **BeiDou B2a：已实现（自检），待真实接收机**（branch `feat/bds-b2a`）。G1/G2 码表与
>   二级码已对 ICD 表 5-2/5-3/5-4 的首/末 24 chip 逐项核对；B-CNAV2 的 GF(64) LDPC(96,48)
>   与 CRC-24Q 已用 `bcnav2_decode` 往返验证 MT10/11/30–34/40。GNSS-SDR 0.0.19 无 B2a，
>   `validate_iq.sh BDS_B2A` 只报告“self-check only”并以退出码 3 结束，不会伪造 PASS。
> - 后续顺序：B2a 接收机（PocketSDR 或商用 B2a 设备）；GLONASS G1。
>
> 下文保留最初的选型分析作为设计记录；第 6.3 节和“待确认”里的 B3I 问题已结案。

> 结论先行：**先做 Galileo E5b（E5b-I + E5b-Q，BPSK(10)，1207.14 MHz）**。
> 它的导航电文就是已经跑通的 I/NAV，`InavMessage` / CRC-24Q / 卷积码 / 交织 / 历书字
> 可以 100% 原样复用；调制复用 B3I 已经跑通的 20.46 Msps / BPSK(10) / MCR 40.92 MHz 链路。
> 新增代码量最小（码表 + 接线），GNSS-SDR 0.0.19 有完整 E5b 接收链（`Channels_7X`）。
> 代价是 IQ 大（81.84 MB/s），而且手机不支持 E5b，只能用 GNSS-SDR / 专业接收机验证。

如果“必须手机可验证”是硬指标，则改做 **GPS L5**：手机（L1+L5）和 GNSS-SDR 都支持，
但要新写 CNAV 电文，工作量比 E5b 大。B2a 暂时不建议做（无 GNSS-SDR 支持 + 需要 GF(64) LDPC
+ 与 B3I 同属 10.23 Mcps/BDT 体系，40 km 偏差未查清前风险叠加）。

---

## 1. 候选对比

| 项 | Galileo E5b | GPS L5 | GPS L2C | BeiDou B2a |
|---|---|---|---|---|
| 载波 | 1207.14 MHz | 1176.45 MHz | 1227.60 MHz | 1176.45 MHz |
| 主码 / 码率 | 10230 / 10.23 Mcps | 10230 / 10.23 Mcps | 10230(CM/CL) / 1.023 Mcps | 10230 / 10.23 Mcps |
| 调制 | BPSK(10) | BPSK(10) | BPSK(1) | BPSK(10) |
| 最小采样率 | 20.46 Msps | 20.46 Msps | 2.046 Msps | 20.46 Msps |
| IQ（4 B/sample） | 81.84 MB/s | 81.84 MB/s | 8.18–10 MB/s | 81.84 MB/s |
| 300 s IQ | 24.6 GB | 24.6 GB | 2.45 GB @2.046 | 24.6 GB |
| 电文 | **I/NAV（已有）** | CNAV（新写） | CNAV（新写，与 L5 共用） | B-CNAV2（新写） |
| FEC / CRC | 卷积 1/2 K=7 + CRC-24Q（已有） | 同左（已有） | 同左（已有） | GF(64) LDPC(96,48) + CRC-24Q（LDPC 新写） |
| 新增核心代码 | ~250 行 + 表 | ~600 行 | ~550 行 | ~1000 行 + 表 |
| GNSS-SDR 0.0.19 | **完整**（7X） | **完整**（L5） | **完整**（2S/L2C） | **无**（只有 B1I/B3I） |
| 手机 | **不支持**（只有 E5a） | 支持（L1+L5） | 基本不支持 | 新机型部分支持 |
| 风险 | 低 | 中 | 中 | 高 |
| 估计工作量 | 2–3 人日 | 5–7 人日 | 5–7 人日 | 8–12 人日 |

**选择 E5b 的四个理由**

1. **电文零改动**：E5b-I 就是 I/NAV（128 bit 字、10 bit 同步、CRC-24Q、30×8 交织、
   SSP、历书字 7–10），与 E1-B 完全相同；`bgd_e5b_e1` 已经在 word 5 中编码。
2. **调制路径已被 B3I 验证**：10.23 Mcps、20.46 Msps、MCR 40.92 MHz、BPSK(10) 全部现成，
   不需要新的采样率/前端支持。
3. **验证链完整**：GNSS-SDR 0.0.19 自带 `Galileo_E5b_PCPS_Acquisition` /
   `Galileo_E5b_DLL_PLL_Tracking` / `Galileo_E5b_Telemetry_Decoder`，能解 I/NAV 并出 PVT。
4. **顺便定位 B3I 的 40 km 偏差**：E5b 与 B3I 同为 10.23 Mchip/s、20.46 Msps、BPSK(10)，
   但星座、时标、电文完全不同。如果 E5b PVT 正常、B3I 仍偏 40 km，就可以把问题锁定在
   BDT/D1/TOW/接收机配置，而不是共享的码相位/采样/调制路径。

**已知代价**

- 300 s 连续流要 24.6 GB，`/dev/shm` 分块会降到 ~30 s/块（`_live_chunk_seconds` 已能自动算）。
- 手机芯片（BCM47755/47765 一类）只收 Galileo E5a，不收 E5b；最终只能用 GNSS-SDR、
  PocketSDR 或 u-blox F9P/F9T 一类接收机验收。
- E5b 的码表在两个参考工程里没有像 B1I/B3I 那样被逐位交叉验证过，必须先做码表自检
  （见 §6.4 第 6 条）。

---

## 2. ICD 常量

### 2.1 Galileo E5b（主选）

| 项 | 值 |
|---|---|
| 载波 | 1207.140 MHz |
| 码片速率 | 10.23 Mchip/s |
| 主码长度 / 周期 | 10230 chip / 1 ms |
| 调制 | BPSK(10)；E5b-I（数据）+ E5b-Q（导频），正交等功率 |
| 数据符号率 | 250 sps（4 ms/symbol，一个符号跨 4 个码周期，符号内恒定） |
| 二级码 | E5b-I：无；E5b-Q：CS100，100 chip、1 kchip/s、100 ms，按 SVID 区分 |
| 电文 | I/NAV：128 bit 字 + 10 bit 同步；奇数秒起始；500 symbol/2 s 页（even/odd 各 250）；15 页/30 s；子帧 720 s |
| FEC | 码率 1/2、K=7 卷积（G1=171₈，G2=133₈）；30 列 × 8 行块交织 |
| 校验 | CRC-24Q（poly 0x864CFB，初值 0） |
| 最小采样率 | 20.46 Msps（2×10.23，刚好 2 sample/chip） |
| B210 MCR | 40.92 MHz（÷2） |
| IQ 速率 | 81.84 MB/s；60 s=4.91 GB，90 s=7.37 GB，300 s=24.6 GB |

### 2.2 其他候选（比较用）

| 项 | GPS L5 | GPS L2C | BeiDou B2a |
|---|---|---|---|
| 载波 | 1176.45 MHz | 1227.60 MHz | 1176.45 MHz |
| 码 | 10230 chip / 1 ms，10.23 Mcps | CM 10230/20 ms、CL 767250/1.5 s，各 511.5 kchip/s，chip 级交替复用成 1.023 Mcps | 10230 chip / 1 ms，10.23 Mcps |
| 调制 | BPSK(10)，I5 数据 + Q5 导频 | BPSK(1)，CM 数据 + CL 导频（同一载波） | BPSK(10)，数据 + 导频正交 |
| 二级码 | I5: NH10=0x2B0；Q5: NH20=0x72B20（1 kchip/s） | 无 | 数据：固定 5 chip `00010`（5 ms 周期）；导频：每星 100 chip Weil 截断（1 kchip/s，100 ms） |
| 电文 | CNAV 300 bit / 6 s，100 sps（600 symbol） | CNAV 300 bit / 12 s，50 sps（600 symbol） | B-CNAV2 600 symbol / 3 s，200 sps |
| 帧头 | 8 bit 0x8B + 6 bit PRN + 6 bit type + 17 bit TOW | 同左 | 24 bit 0xE24DE8 |
| 校验/FEC | CRC-24Q over 276 bit + 6 tail + 卷积 1/2 | 同左 | CRC-24Q over 288 bit + LDPC(96,48)/GF(64) |
| 消息类型 | MT10/11 星历，MT30 钟差/群时延，MT33 UTC，MT34 电离层 | 同左 | 10/11 星历、30 钟差、31/32/33/34/40 历书/UTC/EOP/BGTO |
| 最小采样率 | 20.46 Msps | 2.046 Msps | 20.46 Msps |

> L2C 细节：20 ms 导航符号内 10230 个 CM chip 与 10230 个 CL chip 按 chip 交替
> （偶数 slot=CM，奇数 slot=CL），CM 每 20 ms 短周期复位，CL 75 个 20 ms 后（1.5 s）复位。
> 实现上需要一个“双码 + chip 奇偶选择”的通道，不能在现有单码 `Channel` 上直接套。

---

## 3. 扩频码生成

### 3.1 Galileo E5b（精确算法）

E5b 主码是 14 级 Gold 码，每个 chip 由 G1、G2 两个 14 bit LFSR 输出异或得到；
G1 初值按 SVID 查表，G2 用固定初值，10230 chip 内不复位（`reset` 位置=10230，即不复位）：

```text
E5B_G1_POLY_I = 0x2992    # E5b-I 数据支路
E5B_G1_POLY_Q = 0x2331    # E5b-Q 导频支路（注意与 I 不同）
E5B_G2_INIT   = 0x3FFF
E5B_G2_POLY   = 0x3408
depth = 14, length = 10230, 输出取寄存器最高位（MSB first）
code[i] = G1(i) XOR G2(i)，逻辑 1 -> -1，逻辑 0 -> +1（与现有 ca/b1i 约定一致）
```

E5b-I 初值（SVID 1..50，14 bit）：

```text
0x0e90 0x2c27 0x00aa 0x1e76 0x1871 0x0560 0x035f 0x2c13 0x03d5 0x219f
0x04f4 0x2fd9 0x31a0 0x387c 0x0d34 0x0fbe 0x3499 0x10eb 0x01ed 0x2c3f
0x13a4 0x135f 0x3a4d 0x212a 0x39a5 0x2bb4 0x2303 0x34ab 0x04df 0x31ff
0x2e52 0x24ff 0x3c7d 0x363d 0x3669 0x165c 0x0f1b 0x108e 0x3b36 0x055b
0x0ae9 0x3051 0x1808 0x357e 0x30d6 0x3f1b 0x2c12 0x3bf8 0x0db8 0x140f
```

E5b-Q 初值：

```text
0x06d9 0x0c63 0x2ad2 0x26f9 0x010b 0x3c9d 0x1fe8 0x09e5 0x1605 0x3e60
0x306d 0x209f 0x0731 0x33b2 0x2e66 0x0b67 0x052e 0x300b 0x00d2 0x11f1
0x2df7 0x3c04 0x31cb 0x0fb2 0x2388 0x205c 0x12b2 0x11c6 0x3863 0x1229
0x2b30 0x1fb5 0x34ec 0x2298 0x2066 0x12f2 0x3ea6 0x1ce4 0x1a1c 0x2b39
0x2ba6 0x246f 0x08de 0x1cee 0x083d 0x0596 0x13c6 0x3e09 0x2e21 0x3214
```

> 初值表来源：`signalsim-ref/src/PrnGenerate.cpp:78-89`（`E5bIPrnInit` / `E5bQPrnInit`），
> 与 `gnss-rs-ref/src/prngenerate.rs` 的同名表一致；实现前逐项对一遍十六进制。

E5b-Q 二级码：CS100，每星 100 chip，存成 4×u32（实际用高 100 bit，96+4）。
表在 `signalsim-ref/src/PilotBit.cpp:1219` 的 `SecondaryCodeCS100`，E5b 段从
`+200` 个 u32 开始（E5a 占前 200 个），即 `SecondaryCodeCS100 + 200 + 4*(svid-1)`。
现有实现只收 SVID 1..36，可只取前 36 条。

### 3.2 复用 / 重构建议

`beidou_codes.rs` 里的 `Lfsr` 目前是 `u16`，可以直接生成 14 级 E5b 码；建议提取成
`gnss-core/src/lfsr.rs`（`state/poly/depth: u32`），供 B1I/B3I/E5b 共用，后续 L5/B2a
（13 级、G2 在 8190 复位）和 L2C（27 级，必须 u32）也能继续用。

- **B3I / B2a / L5 / B2b** 都是 13 级 Gold + 固定 G2 + 在 8190 复位，只是
  (G1 poly, G2 poly, G1 init 表) 不同：`b3i_code` 可以泛化成
  `gold13(init: &[u16], g1_poly, g2_poly, reset_at)`。
- **GPS L2C** 是 27 位单寄存器递归：反馈多项式 `0x0494953C`（抽头 2,3,4,5,8,10,12,15,
  18,21,23,26，MSB 先出），按 PRN 取 CM/CL 初值，CM 在 10230 chip 处短周期复位。
  注意：`signalsim-ref` 的 L2C 初值表是 G2 固定为 0 的“单寄存器”形式，
  `gnss-sdr-sim-ref/GPS/L2c/PRN_Code.h` 只有 10 个 PRN 且数值不同。
  **两组参考不一致，L2C 码表必须先与 MATLAB `gpsL2CCodes` 或 GNSS-SDR 捕获结果对齐再使用。**
- **B2a**：数据 `G1_POLY=0x1d14, G2_POLY=0x1411`；导频 `0x18d1 / 0x1064`；
  `G2_INIT=0x1fff`，8190 复位，63 个 PRN。

---

## 4. 电文与编码器复用

### 4.1 E5b：100% 复用 I/NAV

| 需要的东西 | 现有实现 | E5b |
|---|---|---|
| 128 bit 字 / 页组装 | `galileo::InavMessage::page_symbols/build_word` | 直接复用（只传 E5b 的 SVID/eph） |
| CRC-24Q | `galileo::crc24` | 直接复用 |
| 卷积码 | `galileo::conv_encode` | 直接复用 |
| 30×8 交织 | `galileo::interleave` | 直接复用 |
| 页 part / SSP | `galileo::build_page_parts` | 直接复用 |
| 历书字 7–10 | `galileo::galileo_almanac_block` | 直接复用 |
| 星历 | `GalileoEph::as_ephemeris`（RINEX `E` 记录） | 直接复用 |
| 群时延 | word 5 的 `bgd_e5b_e1` | 直接复用（`as_ephemeris` 已把它放进 `tgd`） |
| 符号采样 | `NavSource::GalileoData`（4 ms 一个符号） | 直接复用（1 ms 码周期，4 个码周期/符号） |

**不需要改任何电文代码。** 唯一要新增的是：E5b 常量、E5b 码/二级码、以及通道计划。

> 注意：E5b-I **没有**二级码（不像 E1-C 的 CS25）。SignalSim 给 E5b 数据通道配了
> `nh_code=0x7 / nh_length=4`，与 ICD“符号在 4 ms 内恒定”矛盾，不要照抄；以 ICD 为准，
> 用 GNSS-SDR 的 CRC 结果验证极性。

### 4.2 GPS L5 / L2C：CNAV（可共用一套打包器）

- 300 bit 消息 = 8 bit 前导 0x8B + 6 bit PRN + 6 bit type + 17 bit TOW + 数据
  + 24 bit CRC-24Q（覆盖前 276 bit）+ 6 bit 零尾。
- FEC 直接复用 `galileo::conv_encode`，CRC 直接复用 `galileo::crc24`（同为 0x864CFB）。
- **L5**：6 s/帧，100 sps，600 symbol，全部在 I5；Q5 只发导频（NH20）。
- **L2C**：12 s/帧，50 sps；600 symbol 与 CM/CL chip 复用绑定（20 ms/symbol）。
- TOW 单位不同（L5 为 6 s LSB，L2C 为 6 s LSB 的 2 倍计数），调度表也不同；
  建议先写一个 `cnav.rs`（300 bit 布局 + FEC + CRC），L2C/L5 共用。

### 4.3 B2a：B-CNAV2（不复用）

600 symbol/3 s、200 sps；24 bit 前导 0xE24DE8；288 bit 信息 + CRC-24Q +
LDPC(96,48)/GF(64)（48 个信息 6 bit 符号 → 96 个编码符号）；消息类型按
`10,11,30,40,10,11,31,40,...` 的 60 s 周期轮播。除 CRC-24Q 外没有可复用的编码器，
还要新增 GF(64) 乘法表和 48×48 生成矩阵（~2304 个 6 bit 元素）。

数据源也要注意：服务器上的 `nav.rnx` 是 RINEX 3.05（G 136 / E 1629 / C 259 / J 42 条），
`C` 记录只有 D1/D2 星历，**没有 B-CNAV1/B-CNAV2 记录**。B2a 需要把 D1 参数换算成
B-CNAV2 的 ΔA/Adot/ΔNdot（缺省置 0）并补 SISAI/BGTO/EOP 字段；L2C/L5 直接用 `G` 记录，
E5b 直接用 `E` 记录，都不需要新解析。

---

## 5. 文件级实施计划（E5b）

> 约定：所有新增代码保持 clean-room，只参考 ICD 常量/表/位布局。

### 5.1 gnss-core

1. `crates/gnss-core/src/lfsr.rs`（新）
   - `pub(crate) struct Lfsr { state: u32, poly: u32, depth: u32 }`，`next_bit/reset`。
   - `beidou_codes.rs` 改为使用它（行为不变，测试不动）。
2. `crates/gnss-core/src/galileo_codes.rs`
   - `E5B_I_INIT: [u16; 50]`、`E5B_Q_INIT: [u16; 50]`、四个常量
     （G1 poly I/Q、G2 init、G2 poly，见 §3.1；**I/Q 的 G1 多项式不同**）。
     `E5B_CHIPS` 放在 `galileo.rs`（与 `E1_CHIPS` 一致），这里 `use` 进来。
   - `pub fn e5b_code(svid: u8, pilot: bool) -> Option<Vec<i8>>`
   - `pub fn e5b_pilot_secondary(svid: u8) -> Option<[i8; 100]>`（CS100 表，36 条即可）。
   - 测试：长度/平衡/互异/互相关、I≠Q、二级码长度与逐星互异。
3. `crates/gnss-core/src/galileo.rs`
   - `E5B_CARRIER = 1_207_140_000.0`、`E5B_CHIP_RATE = 10_230_000.0`、
     `E5B_CODE_PERIOD = 1e-3`、`E5B_CHIPS = 10230`。
   - 电文代码 **不改**。
4. `crates/gnss-core/src/lib.rs`：re-export E5b 常量/函数。

### 5.2 gnss-synth

5. `crates/gnss-synth/src/plan.rs`
   - `Channel` 增加两个通用字段（E5b 和以后的 L5/B2a 都要）：
     `carrier_phase_offset: f64`（数据/导频正交：0 或 ±π/2）、`is_pilot: bool`。
   - `NavSource` 增加 `GalileoPilotSecondary { code: Vec<i8>, chip_ms: f64 }`
     （或 `GalileoPilotE5b(Vec<i8>)`），替代现在写死 `e1c_secondary()` 的分支；
     E1-C 继续走同一分支（code=CS25，chip_ms=4.0；E5b-Q：code=CS100，chip_ms=1.0）。
   - `plan_channel` 里 `phase0 += channel.carrier_phase_offset`。
   - 新增 `build_galileo_e5b_channels(...)`：每星 2 个 `Channel`
     （`E5b-I` 数据 + `E5b-Q` 导频），code 10230、chip 10.23e6、carrier 1207.14e6、
     `Subcarrier::None`、每个分量幅度 `sqrt(CN0/fs)`（与 E1 的 B/C 功率分配一致）。
     数据放 I，导频放 Q（ICD 约定），数据符号可整体加 π 修正极性（用 CRC 验证）。
   - `select_galileo` 目前用 `E1_CARRIER` 算 `setup.doppler`；E5b 需要把载波参数化，
     或选星后覆盖 `setup.doppler`（truth 里会按 `channel.carrier_hz` 重算，别让 manifest
     里留下 E1 的多普勒）。
   - `truth_rows`：把 `if ch.signal == "E1-C"` 改成 `if ch.is_pilot`。
   - 所有 `Channel` 构造点（GPS / Galileo B/C / BeiDou / 单元测试）都要补新字段。
   - 测试：2×N 通道、code_len/chip_rate/carrier、码相位跨度、导频二级码每 ms 翻转、
     truth 只保留数据分量。
6. `crates/gnss-synth/src/lib.rs`
   - `SimConfig` 增加 `galileo_e5b: bool`（与 `galileo` / `beidou` 互斥）；
     注意 `SimConfig` 的测试构造点（`rejects_bad_sample_rate` 等）要同步补字段。
   - `run()`：每个信号单独检查最小采样率（E5b ≥ 20.46 Msps；现在只有全局 2.046 Msps）。
   - progress/manifest 增加 `galileo_e5b`，`models.data_message` 更新。
   - E5b 空星时给出与 B1I 一样的明确报错。
7. `crates/gnss-synth/src/synth.rs`：**不改**（BPSK 路径；相位偏移已在 plan 中折进 `phase0`）。

### 5.3 gnss-cli

8. `crates/gnss-cli/src/main.rs`
   - 新增 `--galileo-e5b`；与 `--galileo` / `--beidou` 互斥（沿用现有单系统检查）。
   - `primary_freq` = `E5B_CARRIER`；`--freq` 不匹配时像 B1I/B3I 一样直接报错。
   - `--retime` 的 Galileo 分支（60 s LSB）对 E5b 同样生效。
   - 汇总行显示 `E5b`、1207.14 MHz、20.46 Msps。

### 5.4 backend

9. `backend/app/api/gnss.py`
   - `Galileo E5b` 状态改 `implemented`，note 写明“复用 I/NAV；GNSS-SDR 7X 验证”。
10. `backend/app/services/quick.py`
   - `SIGNAL_RF["Galileo E5b"] = (1_207_140_000.0, 20_460_000.0)`。
   - `_signal_defaults` 现在返回 `(galileo, beidou, b3i, carrier, min_fs)`，需要扩展出
     `e5b` 标志（返回值变成 dict/命名元组，避免第 6 个位置参数），否则 E5b 会被
     当成 E1 同时生成 E1 通道。
   - 两处命令拼装（live 生成 ~624 行、任务 ~360 行附近）加 `--galileo-e5b`。
   - `no_gps` 仍按 `signal.startswith(("Galileo","BeiDou"))`，无需改。
   - `_live_chunk_seconds(20.46e6)` 自动得到 ~30 s/块，`_mcr_for_rate` 自动给 40.92 MHz。
11. `backend/app/services/jobs.py`：`_build_cmd` 加 `--galileo-e5b` 分支。
12. `backend/app/services/defaults.py`：新增 `SIGNAL_PROFILES["Galileo E5b"]`
    （fs 20.46e6、cn0 50、gain 89.75、mcr 40.92e6、modulation BPSK(10)、
    note “I/NAV 复用；MCR 40.92 MHz；GNSS-SDR 7X”）。
13. `backend/tests/`：信号映射、命令参数、单系统互斥、chunk/MCR 选择各加一条测试。

### 5.5 web

14. `web/src/pages/Console.tsx`
    - 采样率下拉加 `20.46 Msps（Galileo E5b）`（现在只有 B3I 的 20.46 标签）。
    - 已实现列表/脚注（~1303 行）加上 E5b；时间说明（~1377 行）不用改。
    - 信号卡片由 `/capabilities` 自动生成，不用写死。
15. `web/src/pages/Settings.tsx`：采样率选项与“Galileo 最多卫星数”标签更新。
16. `web/src/lib/api.ts`：只是字符串/数字字段，预期不用改（构建时确认）。

### 5.6 scripts / docs

17. `scripts/validate_iq.sh`
    - `normalize_signal` 增加 `GAL_E5B`（`E5B|GALILEOE5B`）。
    - **没有 stock E5b conf**：在 `presets/gnss-sdr_GAL_E5B.conf` 放一份仓库内模板，
      脚本优先用它（或直接内联生成 `Channels_7X` 配置）。
    - truth.csv 的 PRN 提取目前只认 BeiDou，需要支持 `system=Galileo`；
      E5b 也建议强制 `--prns`（36 颗顺序扫描太慢）。
18. `docs/STATUS.md` / `docs/ROADMAP.md` / `docs/ARCHITECTURE.md` /
    `docs/TESTING.md` / `AGENTS.md` §7：把 E5b 从 planned 改 implemented，补验证记录。
19. 本文件 `docs/NEXT_SIGNAL.md`。

### 5.7 测试清单

- `galileo_codes.rs`：I/Q 各 10230 chip；0/1 平衡；36 颗互异；零延迟自相关=10230；
  I 与 Q 不同；CS100 长度 100、逐星互异、周期 100 ms。
- `galileo.rs`：E5b 复用 I/NAV 的回归（E1 现有 golden 向量不变）；E5b 用同一 eph
  生成的 500 symbol 页含正确同步字/CRC。
- `plan.rs`：每星 2 通道、`code_len=10230`、`chip_rate=10.23e6`、`carrier=1207.14e6`、
  `code_span≈10230`（1 ms）、导频二级码每 ms 变化、`truth_rows` 不含导频。
- `synth` 集成：2 ms E5b-I IQ，用本地码做相关，峰 > 0.4×期望、错码 < 0.25×（照搬现有
  `generates_nonzero_iq_and_has_a_correlation_peak`）。
- CLI：`--galileo-e5b` 与 `--galileo`/`--beidou` 互斥；`--freq` 不匹配报错；`--retime`
  用 60 s LSB。
- backend：信号→flag/carrier/min_fs 映射、命令含 `--galileo-e5b`、chunk/MCR 计算。
- `scripts/validate_iq.sh`：`GAL_E5B` 冒烟（10 s 文件，能生成 conf 并启动 gnss-sdr）。

---

## 6. 验证计划

### 6.1 生成

```bash
cd /home/emba/workspace/gnss/app
RINEX=/home/emba/workspace/gnss/library/ephemeris/eph_eb590a9d9e/nav.rnx
./target/release/gnss-sim --rinex "$RINEX" --start 2026-11-25T09:00:00Z \
  --duration 60 --fs 20460000 --galileo-e5b --no-gps --gal-max-sat 8 \
  --lat 39.3357178 --lon -98.9008041 --alt 1795 \
  --out /tmp/val/e5b
```

`truth.csv` 里应出现 `system=Galileo, signal=E5b-I`（导频 E5b-Q 不写 truth）。

### 6.2 GNSS-SDR 配置（无 stock E5b conf，按下面写）

```ini
[GNSS-SDR]
GNSS-SDR.internal_fs_sps=20460000

SignalSource.implementation=File_Signal_Source
SignalSource.filename=/tmp/val/e5b/rf.iq
SignalSource.item_type=ishort
SignalSource.sampling_frequency=20460000
SignalSource.samples=0

SignalConditioner.implementation=Signal_Conditioner
DataTypeAdapter.implementation=Ishort_To_Complex
InputFilter.implementation=Pass_Through
Resampler.implementation=Pass_Through

Channels_7X.count=6
Channels.in_acquisition=1
Channel.signal=7X
Channel0.satellite=...
; Channel1.satellite=... 等

Acquisition_7X.implementation=Galileo_E5b_PCPS_Acquisition
Acquisition_7X.coherent_integration_time_ms=1
Acquisition_7X.pfa=0.001
Acquisition_7X.doppler_max=10000
Acquisition_7X.doppler_step=100

Tracking_7X.implementation=Galileo_E5b_DLL_PLL_Tracking
Tracking_7X.pll_bw_hz=20
Tracking_7X.dll_bw_hz=2
Tracking_7X.extend_correlation_symbols=1

TelemetryDecoder_7X.implementation=Galileo_E5b_Telemetry_Decoder

Observables.implementation=Hybrid_Observables
PVT.implementation=RTKLIB_PVT
PVT.positioning_mode=Single
PVT.iono_model=Broadcast
PVT.trop_model=Saastamoinen
PVT.output_rate_ms=500
```

通过标准：

- ≥ 4 颗捕获/跟踪，C/N0 中位数 40–50 dB-Hz；
- 日志出现 `New Galileo E5b I/NAV message received`，解出星历/历书，
  且 `BGD_E1E5b` 非零（word 5 正确）；
- 60 s 静态 PVT 末次 3D 误差 < 50 m（相对 truth）；
- 再跑 150 s 路线，速度/终点与 E1 同点位一致（同一静态点的 E5b 与 E1 定位结果应在米级）。

### 6.3 与 B3I 40 km 偏差的对照实验（已结案）

**结论（2026-11-25）**：E5b 正常、B3I 也正常，问题不在共享的 20.46 Msps 调制/码相位/采样路径，
而在 GNSS-SDR B3I 跟踪块默认只做 1 ms 相干积分（D1 符号是 20 ms）。设
`Tracking_B3.extend_correlation_symbols=20` 后 B3I 全部解正常。下面是当初用于定位的实验设计，
保留作记录：

同一 `--fs 20460000`、同一静态点、同一 GNSS-SDR 版本，分别生成 E5b 与 B3I：

- E5b 正常、B3I 偏 40 km ⇒ 共享的 20.46 Msps 调制/码相位/采样路径没问题，
  问题在 BDT/D1/TOW/接收机 B3I 配置（重点查 D1 `toe`/`tgd2`、B3I 频点与 IF、
  GNSS-SDR `B3I` 的 `GNSS-SDR.internal_fs_sps`/`SignalSource.freq`）。
- 两者都偏 ⇒ 先查 20.46 Msps 的 `samples_per_ms`=20460、码相位插值/码周期、
  以及 B210 实际采样率（`uhd` 报告的 rate 是否 20.46e6）。
- 同时看 per-satellite 残差：全部同向 ⇒ 时钟/时标；随几何变化 ⇒ 卫星位置/时间标签。

### 6.4 预期坑

1. **没有 stock E5b conf**：`Channels_7X` / `Channel.signal=7X` / `Acquisition_7X` /
   `Tracking_7X` / `TelemetryDecoder_7X` 必须全部一致；先确认 0.0.19 的 signal token
   是 `7X`（二进制字符串里有 `1B 7X`、`5X 7X`），不行再试 `E5B`。
2. **建议 I/Q 都发**：GNSS-SDR 的 E5b 跟踪通常锁导频（Q）通道；只发 I 可能捕不到，
   或者 C/N0 低 3 dB。导频必须带正确的 CS100；CS100 错则导频跟踪失败。
3. **正交/极性**：I/Q 必须正交（数据 I、导频 Q）；数据整体反相不会影响捕获，但会让
   I/NAV 前导/CRC 失败——用 CRC 结果判定，必要时给数据通道加 π。
4. **采样率**：< 20.46 Msps 会把 BPSK(10) 主瓣混叠；CLI 要拒绝，后端 `min_fs` 要挡住。
5. **MCR**：B210 必须 40.92 MHz（÷2 = 20.46），40 MHz 只能得到 20.0 Msps。
6. **码表自检**：E5b I/Q 初值来自 SignalSim 表，参考工程没有像 B1I/B3I 那样逐位验证。
   先做：长度 10230、平衡、36 颗互异、零延迟自相关峰=10230、与 PocketSDR/MATLAB
   对 1–2 颗星逐 chip 比对；再上 B210。
7. **码周期**：E5b 码周期 1 ms，符号 4 ms；`plan_channel` 的 `code_period_s` 分支要
   走“1 ms 不加重置项”，与 E1（4 ms）不同，别把 E1 的 elapsed 逻辑套过来。
8. **二级码周期**：E1-C 是 25×4 ms=100 ms；E5b-Q 是 100×1 ms=100 ms。两者都是 100 ms，
   但 chip 宽度不同，`NavSource` 要带 `chip_ms`，不能共用 E1 的 `0.004` 常数。
9. **IQ 分块**：20.46 Msps 下 `_live_chunk_seconds` 会降到 ~30 s；`tmpfs` 预留、
   `gnss-tx` 的异步删除逻辑要确认（B3I 已验证，但 E5b 默认 90 s 任务会一次写 7.4 GB）。
10. **手机**：不要用手机验收 E5b（芯片只收 E5a）；用 GNSS-SDR 或 F9P。
11. **单系统约束**：E5b 与 GPS/E1/B1I/B3I 互斥；CLI、backend、web 三处都要挡。

---

## 7. 工作量、风险与顺序

| 信号 | 核心新增 | 复用 | 工作量 | 主要风险 |
|---|---|---|---|---|
| **Galileo E5b** | 2×50 码初值 + CS100 + 正交/二级码框架 + 接线 | I/NAV、CRC、FEC、交织、历书、轨道、20.46 Msps 调制 | **2–3 人日** | 码表未逐位验证；无 stock GNSS-SDR conf；手机不可测 |
| GPS L5 | CNAV 打包器 + I5/Q5 码 + NH10/20 + 接线 | CRC/卷积、GPS 星历、13 级码生成器、20.46 Msps | 5–7 人日 | CNAV 位布局；150 s 长跑 IQ 大；手机 L5 需确认机型 |
| GPS L2C | CNAV 打包器 + 27 位码 + CM/CL chip 复用 + 接线 | CRC/卷积、GPS 星历、2.046 Msps 低 IQ | 5–7 人日 | 27 位码表参考不一致；CM/CL 复用是新调制结构；手机不支持 |
| BeiDou B2a | B-CNAV2 + GF(64) LDPC + 63×2 码 + overlay + 接线 | CRC-24Q、BDT/星历、20.46 Msps | 8–12 人日 | 无 GNSS-SDR B2a；LDPC/矩阵易错；与 B3I 偏差风险叠加 |

**建议顺序（2026-11-25 更新）**

1. ~~Galileo E5b~~ —— **已完成并验证**（3D 36.5 m）。
2. ~~GPS L5~~ —— **已完成并验证**（3D 80.3 m）。
3. ~~Galileo E5a~~ —— **已完成并验证**（3D 12.8 m，F/NAV）。
4. ~~**GPS L2C**~~ —— **已完成并验证**（3D 26.9 m，2.046 Msps）。复用 L5 的 CNAV；新增 CM/CL 复用与 27 位码。
5. ~~**BeiDou B2a**~~ —— **已实现（自检），待真实接收机**。B-CNAV2 + GF(64) LDPC 已往返验证；
   无 GNSS-SDR B2a，`validate_iq.sh BDS_B2A` 明确标记 self-check only。

如果用户明确要求“下一个必须手机能看到”，把顺序改成 **L5 → E5b → L2C → B2a**。

---

## 8. 待确认

- ~~B3I 40 km 的根因未定位前，不建议同时改 B3I 与新增 B2a~~ —— **已结案**：根因是
  GNSS-SDR `extend_correlation_symbols` 默认 1 ms，与信号生成无关。
- E5b 码表与 CS100 已用 GNSS-SDR 实测（6 颗、CRC 正确、PVT 36.5 m）间接确认；
  如需逐位复核，优先用 ICD 附表。
- GNSS-SDR 0.0.19 的 E5b signal token 已确认是 `7X`（`Channels_7X` / `Channel.signal=7X`）。
- 手机/接收机验收范围：E5b 只能靠 GNSS-SDR / F9P；L5 可手机验证。
- GPS L5 的 CNAV 位布局与 NH10/NH20 是下一步的主要风险点。
