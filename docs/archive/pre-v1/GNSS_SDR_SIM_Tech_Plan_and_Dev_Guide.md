# GNSS SDR 信号模拟平台 —— 技术调研、总体设计与开发指导手册

- 版本：v0.1（调研稿）
- 日期：2026-11-20
- 范围：GPS / Galileo / BeiDou / GLONASS /（后续 QZSS、NavIC、SBAS）
- 目标硬件：HackRF One、ADALM-Pluto、USRP B210、LimeSDR、USRP X310/N310
- 参考仓库：
  - `osqzss/gps-sdr-sim`（L1 C/A 基线）
  - `lzs920924/GNSS-sdr-sim`（Python + C++ + FPGA 原型）
  - `danusha2345/gnss-signal-simulator-rs`（Rust 多星座 IF 生成器）

---

## 0. 结论摘要（先看这一页）

### 0.1 五条核心结论

1. **不要在 `gps-sdr-sim` 上继续叠加功能。** 它是单文件、单频点、单星座、无滤波、无时间戳的"最小可用"实现，架构上无法承载 L5/多星座/多频。它适合作为 **L1 C/A 的黄金参考与播放器基线**，不适合作为平台底座。
2. **`lzs920924/GNSS-sdr-sim` 的架构值得学，代码不要直接用于生产。** 它提出了正确的"10 Hz 场景帧 → 流式合成 → TCP/SigMF/Pluto"两段式结构，但 L5 是空壳、存在 UTC/闰秒与比特索引错误、无构建系统、Windows 硬编码，属于概念验证级。
3. **`danusha2345/gnss-signal-simulator-rs` 是 SignalSim（`globsky/SignalSim`）的 Rust 移植**，功能上覆盖 GPS L1CA/L1C/L2C/L5、Galileo E1/E5a/E5b/E6、BDS B1I/B1C/B2a（代码里还有 B2b/B3I）、GLONASS G1，带电文编码、LDPC/CRC、TMBOC/CBOC、RINEX 3.04、测试与接收机证据。**它只输出 IQ4/IQ8 文件，不接 SDR、不支持多频同时、没有时间戳元数据；且核心文件版权为 "Jun Mo, All rights reserved"，属于 source-available 而非开源。**
4. **正确路线是"三层解耦"**：场景/轨道/电文层（离线、可复现） + 采样级信号合成层（实时、相位连续） + 发射/时间层（SDR、PPS、多设备同步）。用 Rust/自研核心做第二层，用 SigMF/PPS 做第三层，用 Python 做第一层与自动化。
5. **单台 SDR 不可能同时发 L1 和 L5**（相差 398.97 MHz）。双频必须"两个通道 + 两个独立本振 + 共 10 MHz/PPS"：要么两台设备（2×B200/2×HackRF Pro），要么单机多通道独立 LO（X310 双子板 / N310 / X410）。注意 B210、Pluto、LimeSDR USB 的双通道都共享 LO，不能一 L1 一 L5。HackRF 只能覆盖单频段；L5 的 20.46 MHz 主瓣已超过 HackRF 的 20 Msps 上限，属于临界/不可用。

### 0.2 推荐决策（TL;DR）

| 时间 | 目标 | 做法 | 产出 |
|---|---|---|---|
| 0–2 周 | 路线决策（关键） | **优先评估 SignalSim 商业授权**（Rust 版即其移植）；同时用法务确认可行性 | 采购 or 自研的明确结论 |
| 0–1 个月 | 快速形成可用测试能力 | 用 SignalSim/其 Rust 移植离线出 IQ8/IQ16，HackRF/Pluto 回放；补 SigMF 时间戳 | L1 C/A、L5、E5a、B1C、B1I、G1 单频场景 |
| 1–3 个月 | 平台化 v1 | 封装核心为库/服务；增加 IQ16、SoC 流式输出、PPS 对齐、JSON 场景 | 单频多星座、可自动化回归 |
| 3–6 个月 | 双频与多设备 | 两路 SDR + 共时钟/PPS；双频相位/时延标定；时间欺骗/闰秒场景 | L1+L5、L1+E5b 双频测试 |
| 6–12 个月 | 完整覆盖 | 补 B2b/B3I/E6/AltBOC/SBAS/QZSS/NavIC、多径/噪声、载波相位 RTK | 对标商用模拟器的基础能力 |

> 如果 SignalSim 商业授权价格可接受，**它能直接省掉 6–9 个月的信号核心开发**（已支持多星座多频、IQ16、USRP、JSON 场景）；我们只需补实时流、时间戳、多设备同步与自动化。建议把它作为首选评估项，而不是把"自研核心"当默认答案。

### 0.3 许可证红线（必须先处理）

**关键发现：`danusha2345/gnss-signal-simulator-rs` 基本可以确认是 `globsky/SignalSim` 的 Rust 移植。**

证据：

- `config.json`、`presets/`、`src/ifdatagen.rs` 的 JSON 字段、模块划分与 SignalSim 完全同构；
- 每个核心文件头均为 `Copyright (C) 2020-2029 by Jun Mo, All rights reserved.`；
- SignalSim 的 README 明确写有 "commercial licensing available for advanced features"，且免费版**不包含** L1P/L2P、E5 AltBOC、TMBOC、ACEBOC、QMBOC、LEX CSK，以及多线程版本。

这意味着 Rust 仓库**不是开源软件，而是 source-available 的商业代码移植**：

- 默认不可复制、不可商用、不可二次分发；
- 只能作为**算法参考、测试向量生成器、对照基准**；
- 若要商用，必须向 SignalSim 作者取得书面许可（这反而是最快的路径，见 0.2），或 clean-room 重写（只参考 ICD 与公开论文）。

`lzs920924/GNSS-sdr-sim` 声明 MIT，但其中若包含从别处移植的代码，仍需逐文件核查。

**建议**：Phase 0 直接联系 SignalSim 作者询价，明确"是否允许二次开发/是否含源码/是否含多线程/TMBOC/QMBOC/AltBOC/是否可商用分发"。同时让法务给出"采购 vs 自研"的对比结论。

---

## 1. 需求定义与项目边界

### 1.1 目标能力矩阵

| 能力 | v1（必须） | v2（应有） | v3（可选） |
|---|---|---|---|
| GPS | L1 C/A、L5 | L1C、L2C | L2P、M-code |
| Galileo | E1、E5a | E5b、E6 | E5 AltBOC |
| BeiDou | B1I、B1C、B2a | B2b、B3I | B2I |
| GLONASS | G1 FDMA | G2 FDMA、G3 CDMA | L1/L2 CDMA |
| 其他 | — | QZSS L1/L5、SBAS L1/L5 | NavIC L5/S |
| 频段组合 | 单频段 | 双频（L1+L5） | 三频 |
| 时间 | GPS/UTC、闰秒、周翻转、TOW | 多系统时基、钟漂注入 | 时间欺骗/跳变自动化 |
| 输出 | IQ8/IQ16 文件、SigMF | 实时流（SoC/UHD） | 多设备相参 |
| 场景 | 静态、匀速、圆周 | NMEA/CSV 轨迹、加速 | 多径、干扰、欺骗 |

### 1.2 典型使用场景

1. **接收机研发回归**：固定坐标 + 固定星历，重复生成同一比特流，做 A/B 对比。
2. **多频/多系统捕获跟踪**：L1+L5、E1+E5a、B1I+B1C，验证接收机频间一致性。
3. **TTFF/灵敏度/动态应力**：不同功率、加速度、卫星升降。
4. **时间与授时测试**：闰秒、周翻转、UTC 参数、钟偏/钟漂、时间跳变。
5. **抗欺骗/抗干扰**：伪造 TOW、异常功率、多径、单星欺骗。
6. **产线/教学**：脚本化批量生成、可重复、有 manifest 与哈希。

### 1.3 非目标（v1 明确不做）

- 不追求毫米级载波相位真值（RTK 需要额外的相位连续性设计，放到 v3）。
- 不做空口辐射发射（法规禁止），只做传导注入或屏蔽箱。
- 不做完整的 NeQuick G / BDGIM 电离层物理模型（先用 Klobuchar + 明确标注）。
- 不做 P(Y)/M-code 等加密信号。
- 不做实时闭环（接收机反馈控制场景），只做开环播放。

### 1.4 合规

GPS/Galileo/BeiDou/GLONASS 频段均属受保护无线电业务。**只能通过同轴电缆 + 衰减器（建议 40–60 dB）+ 屏蔽箱注入被测设备**。空口发射在绝大多数司法辖区违法，且可能干扰航空/授时服务。项目文档与代码中应默认禁用"天线发射"路径。

---

## 2. 三个参考项目的深度评估

### 2.1 `osqzss/gps-sdr-sim`

**定位**：GPS L1 C/A 最小可用信号发生器，2,486 行 C，单文件。

| 维度 | 评价 |
|---|---|
| 正确性 | 广播星历、光行时、地球自转、Klobuchar、LNAV 位打包均正确，实测可被 u-blox 接收 |
| 实时性 | 约 16× 实时（单核，2.6 Msps） |
| 可扩展性 | 差：全局数组、16 通道固定、单载波、无滤波器、无时间戳 |
| 可复用点 | `codegen()`、`eph2sbf()`、`computeRange()`、`computeCodePhase()` 可作交叉验证基准 |
| 关键缺陷 | 无对流层/噪声/多径；载波相位初值固定 0；`-t` 输入未加闰秒（差 18 s）；`-L` 校验条件写错（`&&` 应为 `||`）；码片按整数索引，存在 ≤1 采样点抖动 |
| 结论 | **保留为 L1 C/A 黄金参考与播放器基线，不作为平台核心** |

### 2.2 `lzs920924/GNSS-sdr-sim`（Python + C++ + FPGA）

**定位**：多星座原型，3 次提交（2025-10），MIT，10 MB。

**架构（值得学习）**：

```
Python 场景引擎（10 Hz）
  ├─ RINEX 解析（GPS/GAL/GLONASS/BDS/IRNSS）
  ├─ 轨道/钟差/电离层/可见性
  ├─ 导航电文比特流
  └─ 输出文本帧: "data G01:<hex>_<delay_ms>_<doppler>_<power>_<dx>_<dy>_<dz>,..."
        │  TCP :21978 / 文件
        ▼
C++ 合成引擎
  ├─ FileSource / NetworkSource（同一协议）
  ├─ DataHandler：10 Hz 帧 → 逐比特插值（二次 delay、线性 Doppler/power）
  ├─ Resample：码相位/载波 NCO，30 bit 相位累加器
  ├─ Modulation：GPS C/A、Galileo CBOC、GLONASS 511 码、BDS B1I
  └─ FileSink / NetworkSink（SigMF IQ8）
        │
        ▼
Pluto TX（pyadi-iio）/ GNU Radio / FPGA（VHDL，未完成）
```

**可复用价值**：

- 10 Hz 场景帧 + 流式合成的**分层思想**；
- `delay/Doppler/power/nav-bits` 四元组作为场景契约；
- SigMF 元数据、TCP 实时流、Pluto 发射脚本；
- 逐比特对 delay 做二次插值，避免 0.1 s 边界跳变（虽然实现粗糙）。

**不可直接使用的原因**：

| 问题 | 证据 |
|---|---|
| L5 是空壳 | `GPS/L5/Sat.h` 只有 `getModulationRate()=10230000`，复用 L1 C/A 调制，没有 I5/Q5 码、NH20、CNAV |
| 载波/码相位不严谨 | Resample 用整数 `n` 累加 + 相位查表，长时间会有漂移；`delay -= 60/1000` 是硬编码 |
| 时间错误 | `utcToConstelationTime()` 直接把 UTC 当 GPS 时间，未加闰秒；BDS/GAL 时基也只是简单偏移 |
| 比特索引存疑 | `DataHandler::nextBit()` 先自增再取位，首帧对齐存在 off-by-one 风险 |
| 工程化差 | VS2019 工程、`../../data/` 硬编码、`startServer()` 为唯一入口、`std::execution::par` 依赖 MSVC、无 CMake/CI |
| 精度声明不可复现 | README 称 "0–10 m"，但 BeiDou 自认 5 km 误差，没有可复现实验脚本 |
| BOC 处理 | Galileo 仅在 `USE_CBOC` 宏下启用，默认 BOC(1,1)；B1C 未实现 |
| 无带限滤波 | 矩形码片 + 矩形副载波，频谱旁瓣大；低采样率下 BOC(6,1) 混叠 |

**结论**：**架构参考价值高，代码复用价值低（<5%）**。适合作为"我们要做成什么样"的示意图，不适合作为底座。

### 2.3 `danusha2345/gnss-signal-simulator-rs`（Rust）

**定位**：多星座 IF 离线生成器，239 次提交，36 stars，11 forks，约 5.5 万行 Rust。

> **溯源**：本仓库高度疑似是 `globsky/SignalSim` 的 Rust 移植（JSON 字段、模块名、`ifdatagen`、预设完全同构），文件头为 "Copyright (C) 2020-2029 by Jun Mo, All rights reserved."。SignalSim 免费版已包含大部分信号，但 TMBOC/QMBOC/AltBOC/L1P/L2P/LEX 与多线程需商业授权。因此本仓库应被视为 **SignalSim 的 source-available 移植**，不是独立开源项目。

**能力（README + 代码核对）**：

| 系统 | 信号 | 调制 | 码长 | 采样率预设 | 验证状态（作者自述） |
|---|---|---|---|---|---|
| GPS | L1CA | BPSK(1) | 1023 | 5 MHz | 捕获 z=58–88 |
| GPS | L5 | BPSK(10) | 10230 | 21 MHz | z=44–59 |
| GPS | L2C | BPSK(1) | 10230 | — | 仅单元/未闭环 |
| GPS | L1C | TMBOC/BOC(1,1) | 10230 | — | 单元/未 IQ 验证 |
| Galileo | E1 | CBOC(6,1,1/11) | 4092 | 5 MHz | z=63–103；GNSS-SDR 558/5 CRC |
| Galileo | E5a | BPSK(10) | 10230 | 21 MHz | 62/0 CRC，PVT 3.75/4.79 m |
| Galileo | E5b | BPSK(10) | 10230 | 21 MHz | 未 IQ 验证 |
| Galileo | E6 | BPSK(5) | 5115 | 11 MHz | 仅 PRN/相关 |
| BeiDou | B1C | BOC(1,1)+QMBOC | 10230 | 5 MHz | 42 帧/0 错，RTKLIB 0.46 m |
| BeiDou | B1I | BPSK(2) | 2046 | 5 MHz | 1393/0 CRC，PVT 3.41 m |
| BeiDou | B2a | BPSK(10) | 10230 | 21 MHz | 仅单元 |
| BeiDou | B2b/B3I | BPSK(10) | 10230 | — | 代码存在，未 IQ 验证 |
| GLONASS | G1 | BPSK(0.5) FDMA | 511 | 10 MHz | 306/0 CRC，PVT 9.44 m |
| GLONASS | G2/G3 | — | — | — | 仅单元，G3 nav 未实现 |

**优点**：

- 电文编码覆盖 LNAV/CNAV/CNAV2/INAV/FNAV/GNAV/B-CNAV1/2/3，含 CRC/卷积/LDPC；
- PRN 码与 PocketSDR/gnss-sdr 做了逐比特交叉验证；
- 有 200+ 测试、ICD 对照、接收机矩阵、SHA-256 manifest、原子写文件；
- 每 1 ms 更新几何/多普勒，载波/码 NCO 连续，避免重新锚定导致的相位跳变；
- 功率模型含 AGC、噪声底、仰角调整、CN0 配置；
- JSON 场景 + 46 个预设，工程化程度远高于另两个项目。

**关键缺口**：

1. **只输出文件**（IQ4/IQ8），没有 SDR 流式接口，也没有时间戳/SigMF；
2. **单频段**：一个文件一个中心频率，不能同时 L1+L5；
3. **多频/双频相位不相关**：不同文件独立生成，载波相位无公共参考；
4. **8 bit 量化**：对 12/16 bit SDR 与高动态场景不够；
5. **部分信号未闭环验证**：L2C、L1C、E5b、E6、B2a/B2b/B3I、G2/G3 仅有单元或捕获级证据；
6. **无 SBAS/QZSS/NavIC**；
7. **无多径/干扰/欺骗模型**；
8. **许可证不明（All rights reserved）**；
9. 作者自述存在硬件回归问题（2026-10-18：新 IQ 在无人机上不能稳定捕获）。

**结论**：**信号核心价值极高（约 60–70% 可复用），但必须先取得 SignalSim 商业授权；否则只能作为参考/测试基准。** 实时发射、时间戳、多频、IQ16 需要我们自己补。

### 2.4 横向对比

| 维度 | gps-sdr-sim | lzs GNSS-sdr-sim | Rust 生成器 |
|---|---|---|---|
| 语言/规模 | C / 2.5k 行 | Python+C++ / ~20k 行 | Rust / ~55k 行 |
| 星座 | GPS | GPS/GAL/GLO/BDS（名义） | GPS/GAL/BDS/GLO |
| 频段 | L1 | L1/E1/G1/B1I（L5 空壳） | L1/L2/L5/E1/E5a/E5b/E6/B1I/B1C/B2a |
| 实时流 | 文件（可 stdout） | TCP → Pluto | 仅文件 |
| 时间戳 | 无 | 无（SigMF 仅频率/采样率） | 无 |
| 工程化 | 低 | 很低 | 高（测试/CI 风格/manifest） |
| 许可证 | MIT | MIT（需核查） | SignalSim 商业授权（All rights reserved） |
| 复用建议 | 基准/播放器 | 架构参考 | 取得授权后作核心；否则仅作对照基准 |

### 2.5 其他开源/商业方案（生态调研）

除了上面三个仓库，GitHub 上还有一批可用/半可用项目。按"能否直接用于生产"排序：

| 项目 | 许可 | 覆盖 | 输出/硬件 | 评价 |
|---|---|---|---|---|
| [globsky/SignalSim](https://github.com/globsky/SignalSim) | 无 LICENSE，商业授权 | GPS L1CA/L1C/L2C/L5；BDS B1I/B1C/B2I/B2a/B2b/B3I；GAL E1/E5a/E5b/E6；GLO G1/G2 | RINEX 2/3/4；IQ2/4/8/16；USRP IQ16；JSON 场景 | **功能最全、维护活跃（227★）**；免费版缺 TMBOC/QMBOC/AltBOC/L1P/L2P/LEX、多线程需商业授权；Rust 版即其移植 |
| [EEddeenn/Pharos](https://github.com/EEddeenn/Pharos) | 无 LICENSE | 16 信号（GPS/GAL/BDS/GLO） | IQ2/4/8/16，单 IF | 101★，单人项目，未社区验证；法律风险 |
| [Mictronics/multi-sdr-gps-sim](https://github.com/Mictronics/multi-sdr-gps-sim) | MIT | GPS L1 | 实时 IQ，HackRF/Pluto/Lime/文件 | 273★，实时发射成熟；仅 GPS L1 |
| [shad0w82/gnss-sdr-sim](https://github.com/shad0w82/gnss-sdr-sim) | MIT | GPS L1 + Galileo E1-B/C | 5/15 Msps，1/8/16-bit | 很新，未社区验证；有 GNSS-SDR 说明 |
| [okiedocus/gui_sdr_gps_sim](https://github.com/okiedocus/gui_sdr_gps_sim) | GPL-3.0 | GPS L1 + BDS B1C + GAL E1-B | HackRF 实时 | 49★，WIP；GPL 传染性需注意 |
| [galileoz/gal-osnma-sim](https://github.com/galileoz/gal-osnma-sim) | MIT | Galileo E1 + OSNMA | 2.6 Msps，HackRF | 31★，适合 OSNMA/测试向量 |
| [JuliaGNSS/GNSSSignals.jl](https://github.com/JuliaGNSS/GNSSSignals.jl) | MIT | 码/副载波 PHY | 无电文/轨道 | 12★，适合做自研 PHY 的参考 |
| Spirent GSS7000 | 商业 | 全星座全频 | HIL/多径/干扰 | $200k–500k 级 |
| Safran Skydel GSG-8 | 商业 | 全星座全频 | GPU+SDR、1000 Hz、HIL | $80k–200k 级 |
| R&S SMBV100B | 商业 | 多星座多频 | 6/12 通道、HIL | €50k–100k 级 |
| IFEN NCS NOVA | 商业 | 全星座多频 | 1/2/4 RF、256 通道 | €100k+ |
| LabSat 4 | 商业 | 全频点 | 记录回放 + SatGen | 入门约 $6k（LabSat 3）起 |

**生态结论**：

1. **只做 GPS L1**：`gps-sdr-sim` 或 `multi-sdr-gps-sim` 足够，后者适合实时发射。
2. **L1 多星座 PoC**：`gui_sdr_gps_sim`（GPL）或 `shad0w82`（MIT）；Galileo/OSNMA 用 `gal-osnma-sim`。
3. **L1+L5+北斗+Galileo+GLONASS 相干多频**：**没有可直接生产使用的开源方案**。SignalSim 最全但需商业授权；其余项目要么无 LICENSE，要么只覆盖单频。
4. **自研**：如果采购不可行，用 `GNSSSignals.jl` 或自研 PHY，补轨道/电文/多频；不建议在 `gps-sdr-sim` 上硬加。

### 2.6 选型结论

| 目标 | 推荐 | 理由 |
|---|---|---|
| 最快形成能力 | **SignalSim 商业授权 + 我们补 SDR/时间层** | 信号最全，省 6–9 个月；需谈许可 |
| 完全自主可控 | 自研 PHY + 参考 ICD/GNSSSignals.jl | 周期长、风险高，但无授权约束 |
| 仅 L1 验证 | `gps-sdr-sim` / `multi-sdr-gps-sim` | 成熟、MIT、够用 |
| L1 多星座 PoC | `gui_sdr_gps_sim` / `shad0w82` | 快，但 GPL/未验证 |
| 预算充足 | Skydel/Spirent/IFEN | 省事，但贵且不可定制 |

---

## 3. 信号体制与带宽需求（决定硬件）

### 3.1 关键参数表

> 以下为设计输入，最终以 ICD 为准；"最小 fs"按主瓣零点带宽 ×1.0–1.2 估算，"推荐 fs"留 20–50% 余量。

| 系统 | 信号 | 频点 (MHz) | 调制 | 码率 (Mcps) | 主码/周期 | 主瓣/零点带宽 (MHz) | 最小 fs (Msps) | 推荐 fs |
|---|---|---|---|---|---|---|---|---|
| GPS | L1 C/A | 1575.42 | BPSK(1) | 1.023 | 1023 / 1 ms | 2.046 | 2.5 | 4–5 |
| GPS | L1C | 1575.42 | TMBOC(6,1,4/33) | 1.023 | 10230 / 10 ms | 14.32（全 BOC(6,1)） | 14.5 | 16–20 |
| GPS | L2C | 1227.60 | BPSK(1) TDM | 1.023（CM/CL 各 511.5 kcps） | CM 10230/20 ms；CL 767250/1.5 s | 2.046 | 2.5 | 4–5 |
| GPS | L5 | 1176.45 | BPSK(10) | 10.23 | 10230 / 1 ms | 20.46 | 20.5 | 25 |
| Galileo | E1 | 1575.42 | CBOC(6,1,1/11) | 1.023 | 4092 / 4 ms | 14.32 | 14.5 | 16–20 |
| Galileo | E5a | 1176.45 | BPSK(10) | 10.23 | 10230 / 1 ms | 20.46 | 20.5 | 25 |
| Galileo | E5b | 1207.14 | BPSK(10) | 10.23 | 10230 / 1 ms | 20.46 | 20.5 | 25 |
| Galileo | E5 AltBOC | 1191.795 | AltBOC(15,10) | 10.23 | 10230 / 1 ms | ~51 | 51.2 | 56 |
| Galileo | E6 | 1278.75 | BPSK(5) | 5.115 | 5115 / 1 ms | 10.23 | 10.5 | 12 |
| BeiDou | B1I | 1561.098 | BPSK(2) | 2.046 | 2046 / 1 ms | 4.092 | 4.2 | 5–6 |
| BeiDou | B1C | 1575.42 | BOC(1,1)+QMBOC(6,1,4/33) | 1.023 | 10230 / 10 ms | 14.32 | 14.5 | 16–20 |
| BeiDou | B2a | 1176.45 | BPSK(10) | 10.23 | 10230 / 1 ms | 20.46 | 20.5 | 25 |
| BeiDou | B2b | 1207.14 | BPSK(10) | 10.23 | 10230 / 1 ms | 20.46 | 20.5 | 25 |
| BeiDou | B3I | 1268.52 | BPSK(10) | 10.23 | 10230 / 1 ms | 20.46 | 20.5 | 25 |
| GLONASS | G1 FDMA | 1598.06–1605.38 | BPSK(0.5) | 0.511 | 511 / 1 ms | 1.022 | 1.2 | 2–4 |
| GLONASS | G2 FDMA | 1242.94–1249.31 | BPSK(0.5) | 0.511 | 511 / 1 ms | 1.022 | 1.2 | 2–4 |
| GLONASS | G3 CDMA | 1202.025 | BPSK(10) | 10.23 | 10230 / 1 ms | 20.46 | 20.5 | 25 |
| SBAS | L1/L5 | 1575.42/1176.45 | BPSK(1) | 1.023 | 1023 / 1 ms | 2.046 | 2.5 | 4 |
| QZSS | L1/L2/L5 | 同 GPS | 同 GPS | 1.023/10.23 | — | — | — | — |
| QZSS | L6 | 1278.75 | BPSK(5) | 5.115 | 5115 / 1 ms | 10.23 | 10.5 | 12 |
| NavIC | L5/S | 1176.45/2492.028 | BPSK(1)/BPSK(5) | 1.023/5.115 | 1023/5115 | 2.046/10.23 | — | 4/12 |

### 3.1.1 次级码/NH 与电文速率（实现时必须对齐）

| 信号 | 次级码/NH | 符号率/信息率 | FEC |
|---|---|---|---|
| GPS L1 C/A | 无 | 50 bps | 6 bit 奇偶 |
| GPS L1C | L1CO 1800（18 s） | 100 sps / 50 bps | LDPC 1/2 + CRC-24Q |
| GPS L2C | 无 | 50 sps / 25 bps | 1/2 卷积 + CRC-24Q |
| GPS L5 | I5: NH10；Q5: NH20 | 50 sps / 25 bps | 1/2 卷积 + CRC-24Q |
| Galileo E1 | E1-C: 25（100 ms） | 250 sps / 125 bps | 1/2 卷积 + CRC + 交织 |
| Galileo E5a | I: 20；Q: 100 | 50 sps / 25 bps | 1/2 卷积 + CRC-24Q + 8×61 交织 |
| Galileo E5b | I: 4；Q: 100 | 250 sps / 125 bps | 1/2 卷积 + CRC |
| Galileo E6 | C: 100 | 1000 sps / 500 bps | 卷积/CRC |
| BeiDou B1I | D1: NH20 | 50 / 500 bps | BCH(15,11) + 交织 |
| BeiDou B1C | 数据 1；导频 1800 | 100 sps | 64 元 LDPC + CRC-24Q |
| BeiDou B2a | 数据 5；导频 100 | 200 sps | 64 元 LDPC + CRC-24Q |
| BeiDou B2b | 无（1 sps/码） | 1000 sps | LDPC + CRC-24Q |
| BeiDou B3I | D1: NH20 | 50 / 500 bps | BCH + 交织 |
| GLONASS | 100 Hz 时标 | 50 bps | 汉明(85,77) + 相对码 + Manchester |
| SBAS | 无 | 250 bps | 1/2 卷积 |

> 速率以 ICD 为准；L5/L2C 的 CNAV 为 25 bps 信息率、1/2 编码后 50 sps，部分资料写成 100 sps 是把 L1C CNAV-2（100 sps）混入，务必按信号分别实现。

### 3.2 频段分组：一台 SDR 能装下什么

| 频段组 | 覆盖范围（含主瓣） | 总跨度 | 可容纳 | 单通道可行性 |
|---|---|---|---|---|
| L1 低段（B1I） | 1559.05–1563.14 | 4.1 MHz | B1I | 任何 5 Msps SDR |
| L1 核心（GPS/GAL/B1C） | 1568.26–1582.58 | 14.3 MHz | L1 C/A、L1C、E1、B1C | ≥16 Msps（BOC 全带宽），5–8 Msps 仅 BOC(1,1) |
| G1 | 1597.55–1605.89 | 8.3 MHz | GLONASS G1 | 10 Msps |
| **整个 L1 带** | **1559.05–1605.89** | **≈47 MHz** | B1I + L1/E1/B1C + G1 | **≥50 Msps（B210 56 MHz 可）** |
| L5 组 | 1166.22–1186.68 | 20.5 MHz | GPS L5、E5a、B2a、NavIC L5 | ≥21 Msps（25 推荐） |
| E5b/B2b | 1196.91–1217.37 | 20.5 MHz | E5b、B2b | ≥21 Msps |
| E5 全带（AltBOC） | 1164–1215 | 51 MHz | E5a+E5b 合成 | ≥51 Msps（56 推荐） |
| E6 | 1273.6–1283.9 | 10.3 MHz | E6/QZSS L6 | 12 Msps |

**双频隔离**：

| 组合 | 频率间隔 | 单通道能否同时 |
|---|---|---|
| L1 ↔ L5 | 398.97 MHz | 否 |
| L1 ↔ L2 | 347.82 MHz | 否 |
| L1 ↔ E5b | 368.28 MHz | 否 |
| L1 ↔ E6 | 296.67 MHz | 否 |
| L5 ↔ E5b | 30.69 MHz | 理论上 51 MHz 带宽可，但两信号主瓣相邻，需 ≥51 Msps |
| E5a ↔ E5b | 30.69 MHz | 仅 AltBOC 或 51 Msps 双通道 |

**结论**：

- 单频多星座：L1 带需要 **≥50 Msps**；如果只做 GPS/Galileo/B1C（1575.42 同频点），**8–16 Msps 足够**。
- L5/E5a/B2a：**≥21 Msps，推荐 25 Msps**。
- 双频：**必须两路**，没有单通道捷径。

### 3.3 调制实现要点

| 调制 | 实现方式 | 常见坑 |
|---|---|---|
| BPSK(n) | 码片 × 数据/导频 × 载波 | 码率与采样率非整数比导致码相位抖动；需用 NCO + 分数延迟 |
| BOC(1,1) | 码片 × 方波副载波（1.023 MHz） | 副载波与码片对齐；采样率 < 4 MHz 时混叠 |
| CBOC(6,1,1/11) | α·BOC(1,1) ± β·BOC(6,1)，α=√(10/11)，β=√(1/11) | 需要 ≥14.32 Msps 才能保留 BOC(6,1) 主瓣；否则退化 BOC(1,1) 并明确标注 |
| TMBOC(6,1,4/33) | 33 码片组内 4 个位置用 BOC(6,1)，其余 BOC(1,1) | 时间复用按**码片**而非毫秒；实现错误会导致 L1C 无法解码 |
| QMBOC(6,1,4/33) | 数据/导频分量正交组合 | 相位关系错会导致 B1C 导频相关峰下降 |
| AltBOC(15,10) | 4 分量合成，副载波 15.345 MHz | 需要 ≥51 Msps；实现复杂度最高，v3 再做 |
| FDMA | 每颗 GLONASS 星不同频点（0.5625 MHz 间隔） | 单文件内多频点相加；中心频率要覆盖 1598–1605 MHz |

### 3.4 电文与 FEC

| 系统 | 电文 | 速率/结构 | 编码 | 关键校验 |
|---|---|---|---|---|
| GPS L1 C/A | LNAV | 50 bps，300 bit/子帧，5 子帧/帧，25 页 | 无卷积 | 6 bit 奇偶（含前一词 2 LSB） |
| GPS L2C/L5 | CNAV | 25 bps → 50 sps | 1/2 卷积 | CRC-24Q |
| GPS L1C | CNAV-2 | 25 bps → 100 sps（LDPC 1/2） | LDPC(1200,600) | CRC-24Q + BCH 子帧 |
| Galileo E1 | I/NAV | 页 2 s，含 1/2 卷积 | 卷积 | CRC + 交织 |
| Galileo E5a | F/NAV | 页 10 s，500 符号 | 1/2 卷积 | CRC-24Q + 8×61 交织 |
| BeiDou B1I | D1/D2 | 50 bps，D1 6 s/子帧，D2 0.6 s | 无 | BCH(15,11) + 交织 |
| BeiDou B1C | B-CNAV1 | 100 sps | LDPC(200,100) | CRC-24Q |
| BeiDou B2a | B-CNAV2 | 200 sps | LDPC(200,100) | CRC-24Q |
| BeiDou B2b | B-CNAV3 | 1000 sps | LDPC | CRC-24Q |
| GLONASS G1 | GNAV | 50 bps，2 s 字符串 | 汉明(85,77) | 相对码 + Manchester |

**实现建议**：电文层单独做成"编码器库"，每个信号一个 encoder + 一个独立 decoder（用于自检）。所有 encoder 必须通过"编码 → 解码 → 与 RINEX 原值比对"的往返测试，再由真实接收机做最终确认。

### 3.5 常见实现陷阱（按踩坑概率排序）

1. **BOC 家族带宽被低估**：BOC(6,1) 需要 14.32 MHz，AltBOC(15,10) 需要 51.15 MHz。用 20 Msps 生成 E1/L1C 会削掉高频副载波瓣，相关峰畸变，多径性能失真。副载波必须与码片边界严格对齐。
2. **AltBOC 不能写成两路 BPSK 相加**：E5 是 8-PSK 恒包络复合，需要 15.345 MHz 乘积副载波 + 相位查表；只发 E5a 不是真实 AltBOC。
3. **CBOC 系数写反**：E1 的 α=√(10/11)、β=√(1/11)，B/C 分量副载波符号相反；写反会使功率谱偏差 1/11。
4. **NH/次级码起点错位**：L5 I5 NH10、Q5 NH20；B1I/B3I D1 NH20；B1C 导频 1800；B2a 5/100；E1-C 25。NH 必须与码周期同起点，否则 20 ms 数据翻转、捕获失败。
5. **L2C 当成 1.023 Mcps 并行**：L2C 是 CM/CL 各 511.5 kcps 的 TDM，CL 无数据。
6. **FEC 省略或类型错误**：L2C/L5、I/NAV、F/NAV、B1I/B3I 用卷积码 + 交织；L1C CNAV-2 与 B1C/B2a/B2b 用 LDPC，且 B1C/B2a 是 **64 元 LDPC**，按二进制 LDPC 实现将无法解调。
7. **FDMA 邻道混叠**：GLONASS L1 频道间隔仅 562.5 kHz（L2 为 437.5 kHz），必须逐频道滤波后合成；每颗星多普勒独立。
8. **零中频 LO 泄漏**：DC/LO 泄漏落在带中心，不要把信号放在 0 Hz；建议 LO 偏置 5–10 MHz，外加带通；HackRF One 的 DC 尖峰最差。
9. **量化位宽不足**：8 bit SQNR ≈ 50 dB，12 bit ≈ 74 dB；8 bit 会让 C/N0 降 1–2 dB、相关峰降 1–3 dB，并容易出假峰。计量级测试建议 ≥12 bit。
10. **采样率与码率非整数比**：会产生周期性码相位抖动；用 NCO + 分数延迟，不要用整数索引取码片。

---

## 4. SDR 硬件评估

### 4.1 评估维度

1. **TX 采样率/带宽**：决定能装下哪个频段组；
2. **DAC 位宽**：8/12/14/16 bit，影响动态范围与杂散；
3. **通道数与 LO 独立性**：双频/多频的关键；
4. **时钟与触发**：10 MHz/PPS、GPSDO、定时发射；
5. **吞吐**：USB2/USB3/以太网能否持续无 underrun；
6. **信号质量**：EVM、镜像、LO 泄漏、谐波；
7. **成本与供货**。

### 4.2 平台对比（设计输入）

| 平台 | 频率范围 | 最大 TX 采样率 | DAC 位宽 | TX 通道 | LO 独立性 | 参考时钟/PPS | 主机接口 | 参考价 |
|---|---|---|---|---|---|---|---|---|
| HackRF One | 1 MHz–6 GHz | 20 Msps | 8 | 1 | — | 10 MHz CLKIN/CLKOUT；无 PPS | USB 2.0 | ~$340 / ¥2.4k |
| HackRF Pro | 100 kHz–6 GHz | 20 Msps（8 bit） | 8（低速可 16） | 1 | — | TCXO；CLKIN/OUT；Trigger IN/OUT | USB 2.0 | ~$400 / ¥2.9k |
| ADALM-Pluto | 325 MHz–3.8 GHz（改版可到 6 GHz） | 61.44 Msps | 12 | 2 | 共享 LO | 40 MHz TCXO；10 MHz 需改板；无 PPS | USB 2.0 | ~$300 / ¥2.2k |
| USRP B200 | 70 MHz–6 GHz | 61.44 Msps | 12 | 1 | — | 10 MHz + PPS；GPSDO 选配 | USB 3.0 | ~$1,462 / ¥10.5k |
| USRP B210 | 70 MHz–6 GHz | 61.44 Msps（单）/ 30.72 Msps（双） | 12 | 2 | **共享 LO**（单 AD9361） | 10 MHz + PPS；GPSDO 选配 | USB 3.0 | ~$2,387 / ¥17.2k |
| LimeSDR USB | 100 kHz–3.8 GHz | 61.44 Msps | 12 | 2 | **共享 LO**（单 LMS7002M） | 30.72 MHz VCTCXO ±1 ppm；无 PPS | USB 3.0 | ~$700–900 / ¥5–6.5k |
| LimeSDR Mini 2.0 | 10 MHz–3.5 GHz | 30.72 Msps | 12 | 1 | — | 40 MHz VCTCXO；REF IN/OUT；无 PPS | USB 3.0 | ~$400 / ¥2.9k |
| USRP X310 + 2×UBX-160 | 10 MHz–6 GHz | 200 Msps / 160 MHz 带宽每通道 | 14 | 2（4T/2LO） | **独立 LO（双子板）** | GPSDO + PPS | 10 GbE / PCIe | ~$16,800 / ¥121k |
| USRP N310 | 10 MHz–6 GHz | 153.6 Msps / 100 MHz 带宽每通道 | 14（DAC） | 4（2LO） | 独立 | GPSDO + PPS / White Rabbit | SFP+ | ~$20,800 / ¥150k |
| USRP N320 | 3 MHz–6 GHz | 250 Msps / 200 MHz 带宽每通道 | 16（DAC） | 2 | 共享 | GPSDO + PPS | SFP+ | ~$23,700 / ¥171k |
| USRP X410 | 1 MHz–7.2 GHz | 500 Msps / 400 MHz 带宽 | 14（DAC） | 4（4LO） | 独立 | GPSDO + PPS + Trigger | 100 GbE / PCIe | ~$33,000 / ¥238k |

> **关键修正**：LimeSDR USB 只有一颗 LMS7002M，两路 TX **共享 LO**，不能同时输出 L1+L5；要实现双独立 LO 需两台设备（2×LimeSDR Mini 2.0 或 2×LimeSDR USB）。
>
> **双频总带宽**：L1 与 L5 中心间隔 398.97 MHz，加上两侧主瓣约 410 MHz。B210 的 56 MHz 只有所需带宽的 ~1/7；X410 的 400 MHz 仍装不下完整边带。**只有"单机多通道、每通道独立 LO"的 X310/N310/X410 方案可行**，否则必须两台设备。
>
> **B210 双通道**：两路同时使用时每路最大 30.72 Msps（30.72 MHz 复带宽），仍可覆盖 L5 的 20.46 MHz 主瓣；但两路共享 LO，所以只能在同一频段内做双通道，不能一 L1 一 L5。
>
> **Pluto 吞吐**：61.44 Msps 受 USB2 限制，实际可持续约 10–20 Msps；L5 建议 B210 或 Lime Mini 2.0。
>
> **HackRF Pro**：比 One 改善了 DC 尖峰/前端，但仍为 8 bit、20 Msps；4 bit 模式可到 40 Msps，但量化太差，不适合 GNSS。

### 4.3 场景选型矩阵

| 场景 | 带宽需求 | 推荐硬件 | 说明 |
|---|---|---|---|
| GPS L1 C/A 单频 | 4–5 Msps | HackRF One/Pro、Pluto、B200/B210 | 最便宜可用；HackRF 需带通 |
| GPS+Galileo+B1C（1575.42 同点） | 14.3–20 Msps（全 BOC）；8–10 Msps（BOC(1,1)） | B210、HackRF Pro（8–10 Msps） | 5 Msps 会削掉 BOC(6,1)，只能做 BOC(1,1) |
| 整个 L1 带（含 B1I/G1） | ≥50 Msps | **B210 56 Msps（单通道）**、X310 | HackRF 20 Msps 不可能 |
| GPS L5 / E5a / B2a | 21–25 Msps | **B210、LimeSDR Mini 2.0、Pluto（10–20 Msps 勉强）** | HackRF 20 Msps 截掉主瓣边缘，不推荐 |
| E5b / B2b | 21–25 Msps | B210、Lime Mini 2.0 | 同上 |
| L1+L5 双频 | 2×（8–25）Msps | **2×B200 + GPSDO**（样本级）、2×HackRF Pro（功能级）、X310/N310 | 必须两路独立 LO + 共时钟/PPS |
| L1+L5+E5b 三频 | 3 路 | X310 双子板 + 第三台 | 成本高，v3 |
| 多星座全频段 | 4 路以上 | X310/N310/X410 | 商用模拟器级别 |

### 4.4 双频同步方案（从便宜到贵）

**方案 A：2×HackRF Pro + 共 10 MHz + Trigger（功能级，约 ¥7k）**
- 成本最低；Pro 有 Trigger IN/OUT，One 无 PPS/Trigger，需改造；
- 限制：8 bit、20 Msps；L5 端只有 20 Msps，主瓣边缘被截；两台设备的采样时钟相位/LO 相位仍任意，需校准；
- 适用：L1 + L5 的捕获/跟踪功能验证，不追求载波相位。

**方案 B：2×B200 + GPSDO/10 MHz/PPS（样本级，约 ¥33k）**
- 12 bit、61.44 Msps（单通道）；UHD timed commands 可定时起流；
- 共 10 MHz 保证频率相参，PPS 定义 epoch，样本对齐 <1 样本；
- 适用：L1+L5、L1+E5b；推荐作为"可重复测试"的基线。

**方案 C：2×LimeSDR Mini 2.0（约 ¥7k）**
- 12 bit、30.72 Msps；有 REF IN/OUT，但无 PPS；
- 同步逻辑需自己实现（GPIO 触发/时间戳），实测风险较高；
- 适用：预算有限、愿意做同步开发的双频原型。

**方案 D：USRP X310 + 2×UBX-160 + GPSDO（专业级，约 ¥121k）**
- 双子板独立 LO、160 MHz/通道、14 bit、10 GbE；
- UHD timed + GPSDO + PPS，时间/相位一致性最好；
- 适用：专业级双频/三频、载波相位 RTK。

> **不推荐**：B210 + Pluto 组合（Pluto 无 PPS/定时发射，只能锁频，样本对齐差）；单台 LimeSDR USB 做双频（单 LMS7002M，共享 LO）。

### 4.5 射频链路

```
SDR TX ── DC Block ── 固定衰减 40–60 dB ── 屏蔽箱 ── 被测接收机
   │                                              │
   └── 10 MHz / PPS（多设备共参考） ───────────────┘
```

- **衰减**：先测 SDR 输出功率（HackRF 约 -10~0 dBm，Pluto 约 -10 dBm），再按接收机灵敏度（-130 dBm 左右）计算衰减量；建议可调衰减器 + 固定衰减器组合。
- **滤波**：HackRF 谐波/镜像较多，建议加 1575/1176 MHz 带通；B210/Pluto 较好，但仍建议。
- **屏蔽**：金属屏蔽箱 + 馈通，避免泄漏干扰周边。
- **时钟**：1 ppm 在 1575.42 MHz 对应 1575.42 Hz，在 1176.45 MHz 对应 1176.45 Hz；换算成距离率约 **299.8 m/s**，1 秒码相位漂移约 **1.02 chip（约 300 m）**。0.1 ppm 对应 157.5/117.6 Hz，0.01 ppm 对应 15.75/11.76 Hz。场景级仿真建议 OCXO/GPSDO，稳定度 ≤0.01–0.05 ppm；TCXO 的 0.5–1 ppm 只适合功能测试。
- **LO 偏置**：零中频的 LO 泄漏落在带中心，建议把 LO 偏置 5–10 MHz（数字上变频），并外加带通；HackRF One 的 DC 尖峰最差。

### 4.6 成本估算（单套，人民币，参考）

| 配置 | 设备 | 估算 |
|---|---|---|
| 入门单频（L1） | HackRF One + 衰减器 + 屏蔽箱 | 3,000–5,000 |
| L5 单频 | B210 或 Lime Mini 2.0 + 衰减器 + 屏蔽箱 | 10,000–20,000 |
| L1 全带 | B210 + GPSDO + 衰减/滤波 | 20,000–30,000 |
| 双频（功能级） | 2×HackRF Pro + 10 MHz 分配 + Trigger | 6,000–10,000 |
| 双频（样本级） | 2×B200 + GPSDO + 10 MHz/PPS 分配 | 30,000–40,000 |
| 专业双频/三频 | X310 + 2×UBX-160 + GPSDO | 110,000–130,000 |

> 价格为 2026-11 官网/公开渠道参考，汇率按 7.2 估算；二手/国产替代会有较大差异。

### 4.7 首套采购清单（建议）

| 项 | 型号/规格 | 数量 | 用途 |
|---|---|---|---|
| SDR | USRP B210（含 GPSDO 选件） | 1 | 单台覆盖 L1 全带 56 MHz 与 L5 21–25 Msps |
| 参考时钟 | GPSDO 10 MHz + PPS（若 B210 未内置） | 1 | 频率/时间基准 |
| 衰减 | 30 dB + 20 dB + 10 dB 固定衰减，SMA | 各 2 | 粗调/细调 |
| 衰减 | 0–30 dB 可调衰减器 | 1 | 灵敏度扫描 |
| 隔直 | DC Block，SMA | 2 | 保护接收机 |
| 滤波 | 1575.42 / 1176.45 MHz 带通 | 各 1 | 抑制谐波/镜像 |
| 屏蔽 | 小型屏蔽箱 + SMA 馈通 | 1 | 合规/隔离 |
| 线缆 | 低损耗 SMA 电缆（等长） | 4 | 双设备时相位一致 |
| 功分 | 10 MHz/PPS 分配器 | 1 | 后续双频扩展 |

> 如果预算只够一台设备且只做 L1，HackRF One + 外置 TCXO 也能起步；但要做 L5/多星座，B210 是性价比最高的"一台通吃"选择。

---

## 5. 总体架构设计

### 5.1 分层架构

```
┌─────────────────────────────────────────────────────────────┐
│ L3 场景与编排层（Python / CLI / Web）                        │
│  - 场景 JSON / YAML                                          │
│  - RINEX 下载与缓存                                          │
│  - 轨道/钟差/电离层/可见性                                    │
│  - 电文编码（LNAV/CNAV/INAV/FNAV/BCNAV/GNAV）                │
│  - 时间服务（UTC/GPS/BDT/GST/GLO、闰秒、周翻转）              │
└───────────────────────┬─────────────────────────────────────┘
                        │ 场景帧（二进制，10 Hz 或 1 kHz）
┌───────────────────────▼─────────────────────────────────────┐
│ L2 信号合成层（Rust/C++，实时）                              │
│  - 每卫星：码 NCO、载波 NCO、副载波、数据/导频              │
│  - 分数延迟 + 多普勒 + 功率                                  │
│  - 多径/噪声/干扰（可选）                                    │
│  - AGC + 量化（IQ8/IQ16/IQ4）                                │
└───────────────────────┬─────────────────────────────────────┘
                        │ 复数样本流（共享内存 / TCP / UDP）
┌───────────────────────▼─────────────────────────────────────┐
│ L1 发射与时间层（SoapySDR / UHD / 文件）                     │
│  - 单/多 SDR 通道                                            │
│  - 10 MHz + PPS + 定时触发                                   │
│  - SigMF 元数据、SHA-256、样本级时间戳                       │
└─────────────────────────────────────────────────────────────┘
```

### 5.2 为什么这样分层

- **场景层慢、合成层快**：轨道/电文计算 10 Hz 足够，采样合成必须 MHz 级；分离后可以用 Python 快速迭代场景，用 Rust/C++ 保证实时。
- **可复现**：场景层输出确定性的二进制帧 + 哈希；合成层只依赖帧和配置，便于回归。
- **可替换**：合成层可以换实现（Rust/C++/GPU），发射层可以换 SDR，不影响上层。
- **多频天然支持**：每个频段一个合成进程 + 一个 SDR 通道，通过 PPS 对齐。

### 5.3 场景描述（建议 JSON Schema 草案）

```json
{
  "version": 1,
  "scenario": {
    "name": "gps_l1_l5_static",
    "start_time": { "system": "UTC", "value": "2026-11-20T00:00:00Z" },
    "duration_s": 300,
    "leap_seconds": { "mode": "table", "value": 18 },
    "week_rollover": "auto"
  },
  "receiver": {
    "trajectory": {
      "type": "static",
      "lla": [31.2304, 121.4737, 10.0]
    }
  },
  "ephemeris": {
    "source": "rinex3",
    "path": "data/BRDC00IGS_R_20263240000_01D_MN.rnx",
    "selection": "nearest"
  },
  "bands": [
    {
      "name": "L1",
      "center_freq_hz": 1575.42e6,
      "sample_rate_hz": 16e6,
      "signals": [
        { "system": "GPS", "signal": "L1CA", "enabled": true },
        { "system": "GPS", "signal": "L1C", "enabled": true },
        { "system": "Galileo", "signal": "E1", "enabled": true },
        { "system": "BDS", "signal": "B1C", "enabled": true }
      ],
      "boc_mode": "auto"
    },
    {
      "name": "L5",
      "center_freq_hz": 1176.45e6,
      "sample_rate_hz": 25e6,
      "signals": [
        { "system": "GPS", "signal": "L5", "enabled": true },
        { "system": "Galileo", "signal": "E5a", "enabled": true },
        { "system": "BDS", "signal": "B2a", "enabled": true }
      ]
    }
  ],
  "power": {
    "noise_floor_dbhz": -174,
    "cn0_dbhz": 45,
    "elevation_adjust": true
  },
  "impairments": {
    "multipath": [],
    "interference": [],
    "clock_bias": { "af0": 0, "af1": 0, "af2": 0 }
  },
  "output": {
    "format": "iq16",
    "sink": "file",
    "path": "out/gps_l1_l5.iq",
    "metadata": "sigmf"
  }
}
```

### 5.4 时间基准与采样域

- **T0**：场景起始时刻，用 `GPS week + TOW` 表示（内部一律用 GPS 时，避免闰秒污染采样域）。
- **样本索引**：`n = 0..N-1`，`t_n = T0 + n/fs`，**不跳秒**；UTC 只在电文/显示层换算。
- **PPS 对齐**：`n=0` 对齐外部 PPS 上升沿；多设备共用同一 PPS，样本 0 同一时刻。
- **电文时间**：TOW 按 6 s 量化（LNAV），CNAV 按 12 s，Galileo 按页；在编码层处理。
- **闰秒**：只影响 UTC 参数（`dtLS/WNlsf/DN/dtLSF`）与接收机 UTC 输出，不改变采样时钟。

### 5.5 模块划分

| 模块 | 语言 | 职责 | 复用来源 |
|---|---|---|---|
| `scenario` | Python | JSON 解析、轨迹、RINEX 缓存 | 自研 |
| `orbit` | Rust/Python | 广播星历、GLONASS RK4、钟差、电离层 | Rust 参考/自研 |
| `navenc` | Rust | LNAV/CNAV/CNAV2/INAV/FNAV/BCNAV/GNAV | Rust 参考/自研 |
| `synth` | Rust | 码/载波/副载波 NCO、延迟、功率、AGC | Rust 核心改造 |
| `sink` | Rust/C++ | 文件/SigMF/共享内存/Soapy/UHD | 自研 |
| `timesvc` | Rust/Python | 时基、闰秒、PPS、场景时间 | 自研 |
| `cli` | Rust/Python | 命令行、批量、验证 | 自研 |
| `verify` | Python | 相关峰、PSD、电文解码、PVT 对比 | Rust 的 verify 脚本改造 |
| `gui` | Python/Qt/Web | 场景编辑、状态监控 | v2 |

### 5.6 建议仓库结构

```
gnss-sim-platform/
├── Cargo.toml                 # Rust workspace
├── crates/
│   ├── gnss-core/             # 轨道、时基、电文、码
│   ├── gnss-synth/            # 采样合成
│   ├── gnss-sink/             # 文件/SigMF/Soapy/UHD
│   ├── gnss-cli/              # 命令行
│   └── gnss-verify/           # 自检
├── python/
│   ├── scenario/              # 场景编排
│   ├── rinex/                 # 下载/缓存
│   └── tools/                 # 分析脚本
├── presets/                   # 场景模板
├── tests/                     # 单元/回归/黄金向量
├── docs/                      # 本手册、ICD 摘要、ADR
└── third_party/               # 仅在许可证允许时引入
```

### 5.7 关键设计决策（ADR）

| 编号 | 决策 | 理由 | 代价 |
|---|---|---|---|
| ADR-01 | 内部时基用 GPS 时，UTC 仅用于显示/电文 | 避免闰秒导致采样域不连续 | 需要维护闰秒表 |
| ADR-02 | 每个频段独立进程/通道 | 单通道无法覆盖 400 MHz 间隔 | 多设备同步复杂 |
| ADR-03 | 采样率必须是 1 kHz 整数倍 | 便于 NCO/时间计算与硬件配置 | 与部分 SDR 的 61.44 MHz 族不完全匹配，需重采样 |
| ADR-04 | 载波/码 NCO 用 f64 相位累加 | 长时间相位连续，避免重锚定跳变 | 计算量略高 |
| ADR-05 | 默认 IQ16，HackRF 用 IQ8 | 动态范围/兼容性平衡 | 文件更大 |
| ADR-06 | 电文编码器必须配独立解码器 | 自检 + 回归 | 开发量增加 |
| ADR-07 | 场景帧用二进制 + CRC | 实时、可校验 | 调试不如文本直观 |
| ADR-08 | 默认禁用空口发射 | 合规 | 需要传导测试链路 |

---

## 6. 信号生成核心设计

### 6.1 通用信号模型

对第 k 颗卫星、第 b 个频段：

```
s_k(t) = A_k(t) · D_k(t) · C_k(t - τ_k(t)) · S_k(t - τ_k(t)) · exp(j(2π f_k t + φ_k))
```

- `A_k`：功率（含路径损耗、天线方向图、CN0）
- `D_k`：数据/导频符号（含 NH/次级码）
- `C_k`：主码（C/A、I5、E1、B1I…）
- `S_k`：副载波（BOC/CBOC/TMBOC/AltBOC），BPSK 时为 1
- `τ_k(t)`：时变延迟（伪距/光速），**必须连续**
- `f_k`：多普勒 + 频点偏移
- `φ_k`：载波初相（同一频段内所有卫星共享参考，便于相位一致性）

### 6.2 码与副载波

- 码发生器按信号类型分派：
  - Gold（GPS C/A、B1I? B1I 是 Gold-like）
  - Weil（GPS L1C/L2C/L5、Galileo E1/E5/E6、B1C/B2a）
  - 记忆码（Galileo E1/E6 的 primary code 表）
  - 511 码（GLONASS）
- 副载波用"码片内相位"计算，确保与码片边界对齐：
  ```
  subcarrier_phase = frac(code_phase) * 2π * f_sc / f_code
  ```
- BOC(6,1) 在采样率不足时退化为 BOC(1,1)，但**必须在 manifest 中标注**，否则会误导测试结论。

### 6.3 相位连续性（RTK 的关键）

- **码 NCO**：`code_phase += f_code * dt`，跨 0/码长回绕；不要每 0.1 s 重新从伪距计算绝对码相位（会产生跳变）。
- **载波 NCO**：`carrier_phase += f_carrier * dt`，f64 累加；每 0.1 s 只更新频率，不重置相位。
- **延迟更新**：用三次/二次插值把 10 Hz 的伪距变成连续 `τ(t)`；不要阶跃。
- **多普勒符号**：`f_d = -dρ/dt / λ`，注意接收机运动与卫星运动的符号。
- **相位一致性**：同一频段内所有卫星的 `φ_k` 应来自同一参考（例如接收机本地时间），否则载波相位差无物理意义。

### 6.4 噪声、多径、功率

- **噪声**：复高斯白噪声，功率由 `CN0` 与前端带宽决定；不要用"固定 SNR"。
- **多径**：抽头延迟线（幅度、延迟、相位、多普勒），支持静态/动态。
- **功率**：`P_rx = P_tx + G_tx + G_rx - FSPL - 大气损耗`；或直接按 CN0 配置。
- **AGC**：输出 RMS 归一化，避免量化截断；manifest 记录 target RMS。

### 6.5 量化与滤波

| 格式 | 每样本字节 | 适用 | 备注 |
|---|---|---|---|
| IQ4 | 1（I/Q 各 4 bit） | 低带宽回放、PortaPack | 动态范围差，仅实验 |
| IQ8 | 2 | HackRF、GNSS-SDR | 默认；GNSS 信号埋在噪声下，8 bit 可接受 |
| IQ16 | 4 | B210/Pluto/X310、高动态 | 推荐用于多信号/强干扰场景 |
| float32 | 8 | 离线分析 | 文件大，不用于实时 |

- **成型滤波**：理想矩形码片频谱很宽；建议在合成后加低通/根升余弦（按信号带宽），或在 SDR 前端加模拟带通。
- **采样率转换**：若硬件采样率与信号采样率不同，用多相重采样（polyphase），不要线性插值。

### 6.6 性能预算

- 单通道 25 Msps、20 颗星、每样本 20 次乘加：约 10 GFLOP/s；Rust/C++ 单核不够，需要 SIMD + 多线程。
- 参考 Rust 实测：5 s、4.2 Msps、20 通道，8 线程约 1.0 s（约 5× 实时）；25 Msps 需要 6–8 倍算力，建议 AVX2/AVX-512 + Rayon，或 GPU。
- 实时发射时，合成必须 ≥ 1.2× 实时，留缓冲；否则 underrun 会导致相位断裂。

---

## 7. 时间与时间戳模拟

### 7.1 各系统时基

| 系统 | 起点 | 与 UTC/GPS 关系 | 周数 |
|---|---|---|---|
| GPS | 1980-01-06 00:00:00 UTC | GPST = TAI - 19 s；GPS - UTC = 18 s（2017 起） | 10 bit，1024 周翻转 |
| Galileo | 1999-08-22 00:00:00 UTC | GST = TAI - 19 s；与 GPS 差 <50 ns（GGTO 播发） | 12 bit，= GPS WN - 1024 |
| BeiDou | 2006-01-01 00:00:00 UTC | BDT = UTC + 4 s = GPST - 14 s | 13 bit |
| GLONASS | — | GLONASST = UTC(SU) + 3 h，含闰秒 | — |

### 7.2 四层时间一致性

| 层 | 载体 | 精度 | 模拟要点 |
|---|---|---|---|
| 电文 | TOW/Z 计数 | 1.5 s / 6 s | 帧边界对齐，不能跨帧跳变 |
| 子帧 | 6 s / 30 s | 6 s | TLM/HOW 同步 |
| 码相位 | 伪距 | ns | NCO 连续，延迟插值 |
| 载波相位 | 多普勒积分 | ps | f64 NCO，不重置 |

接收机恢复时间的顺序：比特同步（20 ms）→ 子帧同步（6 s）→ 帧同步/CRC → 译码 TOW/星历 → 码相位细化 → 载波相位。**任何一层不一致，都会表现为 TTFF 变长、时间跳变或定位错误。**

### 7.3 可测试的时间场景

| 场景 | 注入方式 | 预期现象 |
|---|---|---|
| 固定时刻/冷启动 | 固定星历 + TOW | TTFF、首次定位时间 |
| 时间跳变（spoof） | TOW 突跳 ±1 s/±1 天 | 位置/速度突变、时钟驯服振荡 |
| 闰秒前后 | `dtLS/WNlsf/DN/dtLSF` 组合 | UTC 差 1 s、日界错 |
| 1024 周翻转 | WN≈0 + 旧星历 | 日期回退 19.6 年 |
| 钟偏/钟漂 | af0/af1/af2、toc 错 | 时间误差阶跃/斜坡/二次 |
| RTC ≠ GNSS | 接收机侧注入 | 首次定位后跳变 |
| TOT/TOW 篡改 | 子帧 HOW、子帧 5 `tot` | 伪距/UTC 参数错配 |
| 多系统时差 | GPS/BDT/GST 偏差 | 多系统 PVT 不一致 |

### 7.4 多 SDR 同步

| 手段 | 作用 | 精度/限制 |
|---|---|---|
| 10 MHz 共参考 | LO 同源、载波相参 | 不定义 epoch；线缆需等长 |
| PPS | 秒边界/epoch | GPSDO 抖动 ns 级 |
| GPSDO | 溯源 UTC、holdover | 断星后守时决定长时漂移 |
| UHD timed commands | 定时起流/突发 | 量化到主时钟 tick（X310@200 MHz=5 ns），群时延需标定 |
| HackRF CLKIN + 触发 | 两台同步 | <1 样本；无绝对时间，需 PPS 打标 |
| LimeSDR GPIO 触发 | 采样级复位 | 需实测 |
| Pluto | 无专用触发 | 能力有限，需改 HDL 或用外部 TDD |

**量化影响（25 Msps）**：

- 1 样本 = 40 ns = **12.0 m** 伪距；
- L1 载波 40 ns = 63.017 周，相位残差 **6.05°**；
- 10 Msps 时 1 样本 = 100 ns = 30 m 伪距，载波 195°。

因此：

- **伪距/定位测试**：样本级对齐 + 已知群时延即可；
- **载波相位/RTK 测试**：必须同源相参 + 相位标定，不能靠"两个独立文件"。

### 7.5 文件/流时间戳规范

建议使用 **SigMF**：

```json
{
  "global": {
    "core:datatype": "ci16_le",
    "core:sample_rate": 25000000,
    "core:version": "1.2.0",
    "core:frequency": 1176450000,
    "core:datetime": "2026-11-20T00:00:00Z",
    "gnss:system": "GPS",
    "gnss:signal": "L5",
    "gnss:week": 2345,
    "gnss:tow_at_sample0": 345600.0,
    "gnss:leap_seconds": 18,
    "gnss:clock_bias_s": 0.0,
    "gnss:group_delay_ns": 0.0
  },
  "captures": [
    { "core:sample_start": 0, "core:datetime": "2026-11-20T00:00:00Z" }
  ]
}
```

- `t_n = tow_at_sample0 + n / sample_rate`；
- 多文件时，每个文件独立记录 `week/tow_at_sample0`；
- 接收机只信电文/码相位，文件时间戳主要用于**真值比对**与**多设备对齐**。

---

## 8. 实施路线图

### Phase 0：立项与合规（1–2 周）

- **路线决策**：联系 SignalSim 作者询价/授权（重点确认：源码、商用、二次分发、多线程、TMBOC/QMBOC/AltBOC）；同时让法务确认 Rust 移植的许可证边界。若授权不可行，再启动 clean-room 重写计划。
- 建立仓库、CI、代码规范、ICD 资料库。
- 编译 `gps-sdr-sim` 与 SignalSim/Rust 生成器，建立基线测试环境（GNSS-SDR、RTKLIB、PocketSDR）。
- 产出：许可证结论、采购/自研决策、工具链清单、基线 IQ 数据集。

### Phase 1：单频 v1（4–6 周）

- 目标：GPS L1 C/A + L5 + Galileo E5a + BDS B1C/B1I + GLONASS G1，单频段。
- 工作：
  - 封装 Rust 核心为 CLI/库；增加 IQ16 输出；
  - 增加 SigMF + SHA-256 manifest；
  - 增加场景 JSON、批量生成、验证脚本；
  - 用 GNSS-SDR/RTKLIB 做闭环 PVT。
- 验收：每个信号至少 1 个真实接收机/软件接收机完成捕获、跟踪、电文解码、PVT；误差 <10 m（静态）。

### Phase 2：L1 全带与多星座（6–8 周）

- 目标：单文件覆盖 B1I + L1/E1/B1C + G1（≥50 Msps）。
- 工作：
  - 多频点合成、频谱搬移、带限滤波；
  - B210 56 Msps 实测；HackRF 8 Msps 对照；
  - 功率/AGC/量化优化；
  - B1I/B1C/E1 同频共存测试。
- 验收：一台 B210 输出，接收机同时锁定 ≥3 系统。

### Phase 3：实时流与时间戳（6–8 周）

- 目标：SoapySDR/UHD 实时发射 + PPS 对齐 + 多设备同步。
- 工作：
  - 环形缓冲、零拷贝、underrun 监测；
  - `start_at` 定时触发、PPS 对齐、样本 0 时间戳；
  - 双设备 10 MHz/PPS 接线与标定；
  - 群时延/相位差测量（回环/示波器）。
- 验收：双设备样本对齐误差 <1 样本；连续 30 min 无 underrun；时间戳可追溯。

### Phase 4：双频与时间场景（6–8 周）

- 目标：L1+L5 双频同时；闰秒/周翻转/时间跳变场景。
- 工作：
  - 双频相位/时延标定；
  - 闰秒表、UTC 参数、周翻转；
  - 时间欺骗/钟漂注入；
  - 自动化回归（每晚生成 + 验证）。
- 验收：双频接收机同时定位；闰秒测试可复现；时间跳变可被接收机检出。

### Phase 5：完整覆盖与高级功能（持续）

- B2b/B3I/E6/AltBOC/SBAS/QZSS/NavIC；
- 多径/干扰/欺骗；
- 载波相位 RTK、PPP；
- GPU 加速、GUI、Web API。

### 人力与周期

| 阶段 | 人力 | 周期 |
|---|---|---|
| Phase 0 | 1 人 | 1–2 周 |
| Phase 1 | 2 人（信号 + 软件） | 4–6 周 |
| Phase 2 | 2 人 | 6–8 周 |
| Phase 3 | 2 人（嵌入式 + 信号） | 6–8 周 |
| Phase 4 | 2 人 | 6–8 周 |
| Phase 5 | 2–3 人 | 持续 |

**总计：2–3 人，6–9 个月可达到"单频多星座 + 双频基础 + 时间戳"的可交付 v1。**

---

## 9. 测试与验证

### 9.1 单元测试

- PRN 码：与 ICD/参考实现逐比特比对（1023/10230/511/4092/5115）。
- 电文：编码 → 解码 → 与原值比对；CRC/奇偶/交织独立验证。
- 轨道：与 RTKLIB/广播星历参考比对（位置/速度/钟差）。
- 时基：UTC↔GPS/BDT/GST/GLO 往返；闰秒边界；周翻转。

### 9.2 信号级测试

- 相关峰：单星、零多普勒、零噪声，峰值位置/宽度/旁瓣。
- 频谱：PSD 与理论主瓣比对；BOC 副载波峰。
- 多普勒：已知速度下的频偏误差。
- 码相位：已知伪距下的码相位误差。
- 量化：IQ8/IQ16 的 SNR/杂散。

### 9.3 接收机级测试

- 软件接收机：GNSS-SDR、PocketSDR、RTKLIB。
- 硬件接收机：u-blox F9P（多频）、手机、测绘接收机。
- 指标：捕获时间、CN0、电文 CRC 正确率、PVT 误差、TTFF。

### 9.4 时间级测试

- PPS 对齐：示波器测 PPS 与样本 0。
- 双设备：回环测群时延；共视卫星比对。
- 闰秒/周翻转：接收机 UTC 输出与预期比对。

### 9.5 回归与证据

- 每个场景生成 IQ + TXT + manifest（SHA-256、配置、版本）。
- 黄金数据集：固定输入 → 固定哈希；任何代码改动必须通过。
- 测试报告：记录接收机型号、固件、衰减、CN0、PVT 统计。

---

## 10. 风险登记册

| 风险 | 概率 | 影响 | 对策 |
|---|---|---|---|
| Rust 核心许可证不明 | 高 | 高 | 法务确认；clean-room 重写；只做参考 |
| 电文/FEC 实现错误 | 中 | 高 | 编码器 + 独立解码器 + ICD 向量 + 真实接收机 |
| 载波相位不连续 | 中 | 高（RTK） | f64 NCO、延迟插值、相位标定 |
| 多设备同步失败 | 中 | 高 | 10 MHz+PPS、定时触发、回环标定 |
| HackRF 8 bit/20 Msps 限制 | 高 | 中 | L5 用 Pluto/B210；L1 用 8–10 Msps |
| BOC(6,1) 混叠 | 中 | 中 | 采样率不足时退化 BOC(1,1) 并标注 |
| 时钟漂移/相位噪声 | 高 | 中 | TCXO/GPSDO；频率误差预算 |
| 法规风险 | 中 | 高 | 只做传导/屏蔽；文档禁用空口 |
| 维护/人员 | 中 | 中 | 文档、CI、模块化、代码评审 |
| 商用模拟器竞争 | 低 | 中 | 明确定位（自研可控/成本/定制） |

---

## 11. 开发规范

- **语言**：核心 Rust（安全、性能、测试友好）；场景/分析 Python；SDR 胶水 C/C++（Soapy/UHD）。
- **构建**：Cargo workspace + CMake（可选）；CI 跑 `fmt`、`clippy -D warnings`、`test`。
- **风格**：Rustfmt/Black；命名清晰；禁止裸 `unwrap`（除测试）；错误用 `thiserror`/`anyhow`。
- **提交**：Conventional Commits；每个信号/电文一个 PR；必须带测试与证据。
- **文档**：每个模块 README + ADR；ICD 摘要；场景模板；故障排查。
- **数据**：RINEX 按日期缓存；IQ 文件不入库；manifest 入库。
- **安全**：默认禁用空口发射；功率/衰减检查；日志脱敏。

### 11.1 新增一个信号的检查清单

1. 频点、码率、码长、调制、电文类型写入 `constants`。
2. 实现 PRN 码（与 ICD 向量比对）。
3. 实现副载波/调制（BPSK/BOC/CBOC/TMBOC）。
4. 实现电文编码器 + 解码器（往返测试）。
5. 加入场景 JSON 的 `systemSelect`。
6. 生成 1 s IQ，做相关峰/PSD/解码测试。
7. 用 GNSS-SDR/真实接收机验证。
8. 更新能力矩阵、manifest、文档。

### 11.2 新增一个 SDR 后端的检查清单

1. 实现 `Sink` trait：`open(config)`、`write(samples)`、`flush()`、`close()`。
2. 支持 `start_at(PPS)`、`sample_rate`、`center_freq`、`gain`。
3. 环形缓冲 + underrun 统计。
4. 时间戳/元数据写入。
5. 实测 30 min 稳定性、频谱、EVM。

---

## 12. 附录

### 12.1 关键公式

- 光速：`c = 299792458 m/s`
- L1 波长：`λ = c / 1575.42e6 = 0.1902937 m`
- L5 波长：`λ = c / 1176.45e6 = 0.254828 m`
- 多普勒：`f_d = - (dρ/dt) / λ`
- 码多普勒：`f_code = f_chip * (1 + f_d / f_carrier)`
- 自由空间损耗：`FSPL(dB) = 20log10(d) + 20log10(f) - 147.55`
- 1 样本 @ fs：`Δt = 1/fs`，`Δρ = c/fs`
- 载波相位：`φ = 2π f t`，`Δφ = 2π f Δt`

### 12.2 常用工具

| 工具 | 用途 |
|---|---|
| GNSS-SDR | 开源软件接收机，验证捕获/跟踪/PVT |
| RTKLIB | 定位解算、电离层参考 |
| PocketSDR | 多频接收/分析，PRN 参考 |
| SigMF | IQ 元数据标准 |
| GNU Radio | 快速原型/流图 |
| SoapySDR | 统一 SDR API |
| UHD | USRP 定时/多通道 |
| pyadi-iio | Pluto 控制 |

### 12.3 参考链接

- GPS ICD：IS-GPS-200、IS-GPS-705（L5）、IS-GPS-800（L1C）
- Galileo OS SIS ICD
- BeiDou B1I/B1C/B2a/B2b/B3I ICD
- GLONASS ICD
- RINEX 3.04
- SigMF 规范
- UHD timed commands 文档

### 12.4 现有项目的具体问题清单（可直接提 issue）

**gps-sdr-sim**：

- `date2gps()` 未加闰秒，`-t` 实际按 GPS 时解释；
- `-L` 的 `dn` 校验条件 `&&` 应为 `||`；
- `USER_MOTION_SIZE` 默认 3000（300 s），README 写 30000；
- 无对流层/噪声/多径；
- 载波相位初值固定 0；
- 码片整数索引导致 ≤1 采样点抖动。

**lzs920924/GNSS-sdr-sim**：

- L5 `Sat.h` 引用不存在的 `Modulation.h`，且复用 L1 C/A 调制；
- `utcToConstelationTime()` 未处理闰秒；
- `DataHandler::nextBit()` 首帧 off-by-one；
- `delay -= 60/1000` 硬编码；
- Python `main.py` 每 0.1 s 重新计算，未做延迟连续性；
- 无 CMake/CI，路径硬编码；
- README 精度声明缺少可复现证据。

**danusha2345/gnss-signal-simulator-rs**：

- 缺 `LICENSE`，核心文件 "All rights reserved"；实为 SignalSim 移植；
- 只输出 IQ4/IQ8 文件，无 SDR/流式；
- 无时间戳/SigMF；
- 单频段，无双频相位一致性；
- 部分信号（L2C/L1C/E5b/E6/B2a/B2b/B3I/G2/G3）未完成 IQ/PVT 验证；
- 硬件回归未关闭（2026-10-18）。

**globsky/SignalSim**：

- 无 OSI LICENSE，商业授权；
- 免费版缺 TMBOC/QMBOC/AltBOC/L1P/L2P/LEX 与多线程；
- 部分信号仍标注"limited verification"；
- 需确认 IQ16/USRP 输出与实时流的授权边界。

### 12.5 调研来源（URL）

- GPS ICD：<https://www.navcen.uscg.gov/sites/default/files/pdf/gps/IS-GPS-200N.pdf>
- GPS L5 ICD：<https://gps.gov/sites/default/files/2025-07/IS-GPS-705J.pdf>
- GPS L1C ICD：<https://www.navcen.uscg.gov/sites/default/files/pdf/gps/IS-GPS-800.pdf>
- Galileo OS SIS ICD：<https://www.gsc-europa.eu/sites/default/files/sites/all/files/Galileo_OS_SIS_ICD_v2.2.pdf>
- BeiDou ICD（B1C/B2a/B3I/B2b）：<http://en.beidou.gov.cn/SYSTEMS/ICD/>
- GLONASS ICD：<https://glonass-iac.ru/upload/docs/stehos/stehos_en.pdf>
- GLONASS 信号计划：<https://gssc.esa.int/navipedia/index.php/GLONASS_Signal_Plan>
- RINEX 3.04：<https://files.igs.org/pub/data/format/rinex304.pdf>
- SigMF：<https://sigmf.org/>
- HackRF：<https://greatscottgadgets.com/hackrf/one/>；<https://greatscottgadgets.com/hackrf/pro/>
- Ettus B200/B210：<https://www.ettus.com/all-products/ub200-kit/>；<https://www.ettus.com/all-products/ub210-kit/>
- Ettus X310：<https://www.ettus.com/all-products/x310-kit/>；<https://www.ettus.com/all-products/ubx160/>
- Ettus N310/N320：<https://www.ettus.com/all-products/usrp-n310/>；<https://www.ettus.com/all-products/usrp-n320/>
- Ettus X410：<https://www.ettus.com/all-products/usrp-x410/>
- ADALM-Pluto：<https://www.analog.com/en/resources/evaluation-hardware-and-software/evaluation-boards-kits/adalm-pluto.html>
- LimeSDR：<https://limemicro.com/products/boards/limesdr/>；<https://limemicro.com/products/boards/limesdr-mini/>
- UHD timed commands：<https://uhd.readthedocs.io/en/latest/page_timedcmds.html>
- GNSS 时间参考：<https://gssc.esa.int/navipedia/index.php/Time_References_in_GNSS>
- GPS 周翻转：<https://gps.gov/news/gps-week-number-rollover>
- SignalSim：<https://github.com/globsky/SignalSim>
- gps-sdr-sim：<https://github.com/osqzss/gps-sdr-sim>
- lzs GNSS-sdr-sim：<https://github.com/lzs920924/GNSS-sdr-sim>
- Rust 移植：<https://github.com/danusha2345/gnss-signal-simulator-rs>
- GNSS-SDR：<https://github.com/gnss-sdr/gnss-sdr>
- RTKLIB：<https://github.com/tomojitakasu/RTKLIB>
- PocketSDR：<https://github.com/tomojitakasu/PocketSDR>

---

## 13. 下一步（建议立即执行）

1. **授权/法务（最高优先级）**：联系 SignalSim 作者询价，明确源码、商用、二次分发、多线程、TMBOC/QMBOC/AltBOC；同时让法务确认 Rust 移植的许可证边界，准备 clean-room 备选。
2. **基线**：用 `gps-sdr-sim` + SignalSim/Rust 生成器各生成 10 s L1 C/A，用 GNSS-SDR 对比捕获/PVT，确认工具链与判据。
3. **硬件**：首推 **1×USRP B210 + GPSDO**（单台即可覆盖 L1 全带 56 Msps 与 L5 21–25 Msps，12 bit）；预算有限用 HackRF One（仅 L1）或 LimeSDR Mini 2.0（L5）。搭传导链路 + 衰减 + 屏蔽，实测 CN0/频谱/EVM。
4. **原型**：给生成器加 SigMF 封装 + IQ16 输出 + 简单播放器，打通"生成 → 发射 → 接收"闭环。
5. **定稿**：根据实测结果确定 v1 的信号清单、采样率、SDR 与双频方案。

---

> 本手册为 v0.1 调研稿：信号参数以 ICD 为准，硬件规格以厂商数据手册为准；标注"需实测/待确认"的条目必须在采购或验收前完成实测。
