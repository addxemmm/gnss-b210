# SignalSim 设计迁移与 B210 技术方案

- 版本：v1.0
- 日期：2026-11-20
- 目标：把 SignalSim 的**设计思想**迁移到自研的 B210 GNSS 场景模拟工具
- 关联文档：
  - `B210_GNSS_Toolchain_Blueprint.md`
  - `B210_v1_Technical_Plan.md`
  - `GNSS_SDR_SIM_Tech_Plan_and_Dev_Guide.md`

---

## 0. 结论

1. **SignalSim 是目前最接近你目标的参考设计**：场景 JSON → 星历/轨道/钟差 → 卫星参数 → 信号通道 → 每毫秒合成 → 量化 → IF 文件/tag。它已经覆盖 GPS/Galileo/BeiDou/GLONASS 的主流频点。
2. **但它的代码不能直接迁移**：没有 OSI LICENSE，核心文件是 "All rights reserved"，README 明确"高级功能需商业授权"（TMBOC/QMBOC/AltBOC/L1P/L2P/LEX、多线程）。**设计可以学，代码不能抄。**
3. **正确的迁移方式是"设计级迁移"**：
   - 保留它的**分层**（场景 → 参数 → 信号 → 合成 → 输出）；
   - 保留它的**每毫秒两点相位/码相位插值**（这是它最核心的工程技巧）；
   - 保留它的**信号属性表 + 数据/导频复幅度 + CN0/AGC/量化**；
   - 替换它的**文件输出**为 B210 sink；
   - 补上它没有的 **Sagnac、PPS/定时、真值/观测、RF 校准、真实 BOC**。
4. **推荐技术路线**：Rust clean-room 核心（场景/轨道/电文/合成） + C++17 UHD 发射层 + Python 场景/验证层。不要直接改 SignalSim 的 C++，也不要在 gps-sdr-sim 上硬加多星座。
5. **B210 的边界不变**：一台一次一个频段组；L1 全带 47 MHz 用 61.44 Msps 单通道；L1+L5 必须两台或换 X310。

---

## 1. SignalSim 设计解剖

### 1.1 五段式流水线

```
scenario.json
   │  JsonInterpreter / JsonParser
   ▼
CNavData / Rinex        ← 星历、电离层、UTC、历书
   │
   ▼
CSatelliteParam         ← 位置/速度/钟差/相对论/TGD/电离层/对流层/CN0
   │
   ▼
CSatelliteSignal        ← 数据/导频比特、NH/次级码、BOC/AltBOC 相位
   │
   ▼
CSatIfSignal            ← 每毫秒：载波相位、码相位、采样点
   │
   ▼
IFdataGen loop          ← 噪声 + 多通道求和 + AGC + 量化 + 写文件
   │
   ▼
.bin + .bin.tag         ← PocketSDR 兼容元数据
```

这个分层的价值：

- **场景与信号解耦**：场景只描述"谁、在哪、什么时候、什么功率"，不关心采样。
- **参数与采样解耦**：卫星参数以 1 ms 为步长更新，合成器只做插值。
- **信号体制与调制解耦**：`CSatelliteSignal` 负责"数据/导频/NH/BOC 的复幅度"，`CSatIfSignal` 只负责"码片 + 载波"。
- **输出与算法解耦**：换 sink 就能从文件变成 SDR。

### 1.2 关键数据结构

**信号属性表**（`CSatelliteSignal::SignalAttributes`，压缩表示）：

| index | 信号 | CodeLength | NHLength | NHCode | FrameLength (ms) |
|---|---|---|---|---|---|
| 0 | GPS LNAV | 1 | 20 | 0x0 | 6000 |
| 1 | GPS CNAV-2 (L1C) | 10 | 1 | 0x0 | 18000 |
| 2 | GPS CNAV (L2C) | 20 | 1 | 0x0 | 12000 |
| 3 | GPS CNAV (L5) | 1 | 10 | 0x2B0 | 6000 |
| 4 | BDS B-CNAV1 (B1C) | 10 | 1 | 0x0 | 18000 |
| 5 | BDS D1 (B1I/B2I/B3I) | 1 | 20 | 0x72B20 | 6000 |
| 6 | BDS D2 (GEO) | 1 | 2 | 0x0 | 600 |
| 7 | BDS B-CNAV2 (B2a) | 1 | 5 | 0x8 | 3000 |
| 8 | BDS B-CNAV3 (B2b) | 1 | 1 | 0x0 | 1000 |
| 9 | Galileo I/NAV (E1) | 4 | 1 | 0x0 | 2000 |
| 10 | Galileo F/NAV (E5a) | 1 | 20 | 0x97421 | 10000 |
| 11 | Galileo I/NAV (E5b) | 1 | 4 | 0x7 | 2000 |
| 12 | Galileo C/NAV (E6) | 1 | 1 | 0x0 | 1000 |
| 13 | GLONASS GNAV | 1 | 10 | 0x0 | 2000 |

> 这是"用 4 个整数描述一种信号时序"的极简设计：码周期（ms）、NH 长度、NH 码、帧长（ms）。数值需按 ICD 复核，但**表驱动**的思路值得直接采用。

**卫星参数**（`SATELLITE_PARAM` / `CSatelliteParam`）：

```c
struct SatelliteParam {
    int svid, system, FreqID;
    double TravelTime;        // 发射时刻 → 接收时刻
    double IonoDelay;         // L1 电离层延迟（米）
    double TropoDelay;        // 对流层延迟（米）
    double GroupDelay[NSIG];  // 每信号 TGD
    double Elevation, Azimuth;
    double RelativeSpeed;     // 径向速度 + 钟漂
    int CN0;                  // 0.01 dBHz
};
```

### 1.3 核心算法：每毫秒两点插值

`CSatIfSignal::GetIfSample(CurTime)` 的做法：

1. 由当前接收时刻和 `TravelTime` 得到 `StartTransmitTime`；
2. 由下一毫秒得到 `EndTransmitTime`；
3. 载波：
   ```
   PhaseStep = (StartCarrierPhase - EndCarrierPhase) / N + IfFreq / 1000 / N
   CurPhase  = 1 - frac(StartCarrierPhase)
   ```
   用 32 bit 整数相位累加（`CurIntPhase`、`IntPhaseStep`），每样本旋转。
4. 码：
   ```
   CodeDiff = (TransmitMsDiff + EndSubMs - StartSubMs) * ChipRate
   CodeStep = CodeDiff / N
   CurChip  = (StartMs % PilotPeriod + StartSubMs) * ChipRate
   ```
   每样本 `CurChip += CodeStep`，用 `int(CurChip)` 查 PRN。
5. 信号：
   ```
   Sample[i] = PRN(CurChip) * Rotate(CurPhase) * Amp
   ```
6. `Amp = pow(10, (CN0 - 3000) / 2000) / sqrt(N)`。

**为什么这个设计好**：

- 每毫秒只算一次"起点/终点"相位，毫秒内线性插值，计算量低；
- 载波相位由**传输时间**导出，天然与伪距/码相位一致；
- 码相位用整数 + 分数，避免每样本重算几何；
- 32 bit 相位累加器保证长时间相位连续；
- 1 ms 块天然对齐 GPS 码周期，便于多通道求和。

### 1.4 信号复幅度表

`CSatelliteSignal::GetSatelliteSignal()` 用一张 switch 表描述"数据/导频的复幅度和相位"：

| 信号 | DataSignal | PilotSignal |
|---|---|---|
| GPS L1CA | (DataBit, 0) | (0, 0) |
| GPS L1C | (DataBit·1/4, 0) | (PilotBit·√29/44, 0) |
| GPS L2C | (DataBit·1/√2, 0) | (1/√2, 0) |
| GPS L5 | (0, DataBit·1/√2) | (PilotBit·1/√2, 0) |
| BDS B1C | (0, −DataBit·1/4) | (PilotBit·√29/44, 0) |
| BDS B2a | (0, −DataBit·1/√2) | (PilotBit·1/√2, 0) |
| Galileo E1 | (−DataBit·1/√2, 0) | (PilotBit·1/√2, 0) |
| Galileo E5a/E5b | (0, −DataBit·1/√2) | (PilotBit·1/√2, 0) |

**价值**：把"数据/导频的正交关系、幅度比、相位"集中在一张表里，新增信号只需加一行；比在每个调制器里散落 `if/else` 可维护得多。

### 1.5 频率规划

`GNSS_Signal_Calculations.md` 给出了可直接复用的频段组合：

| 组合 | 中心频率 | 跨度 | 建议 Fs |
|---|---|---|---|
| L1CA+L1C+B1C+E1 | 1575.42 | 4.092 | 5–6 |
| + B1I | 1568.26 | 18.41 | 20–25 |
| + G1 | 1582.21 | 46.32 | 50–60 |
| L2C+B2I+B2b+E5b+G2 | 1222.77 | 51.72 | 55–60 |
| L5+B2a+E5a | 1176.45 | 20.46 | 25–30 |
| B3I+E6 | 1278.75 | 40.92 | 45–50 |

对 B210：

- 46.32 MHz → 61.44 Msps 单通道（56 MHz 模拟带宽）；
- 51.72 MHz → 61.44 Msps（勉强，注意模拟滤波器边缘）；
- 20.46 MHz → 25 Msps；
- 18.41 MHz → 20.48 Msps；
- 4.092 MHz → 5 Msps。

### 1.6 工程化亮点

- JSON 场景（`JsonInterpreter`/`JsonComposer`），支持生成/编辑/校验；
- RINEX 2/3/4，混合星座；
- OpenMP 按卫星通道并行，串行累加；
- AGC 每 100 ms 根据 clipping 调整；
- IQ2/IQ4/IQ8/IQ16 量化；
- `.tag` 文件（PocketSDR 兼容），记录 Fs/Fc/格式/时长；
- 多星座多频点组合，自动过滤带外信号（`FilterSignal`）。

### 1.7 局限与需要补强的地方

| 局限 | 影响 | 我们的对策 |
|---|---|---|
| 无 OSI 许可证 | 不能直接复用代码 | 设计级迁移 / 商业授权 / clean-room |
| 无显式 Sagnac/地球自转改正 | 伪距在低仰角有米级~十米级偏差 | 在 `TravelTime` 中显式加 Sagnac |
| 免费版 BOC 简化（BOC(1,1)） | L1C/E1/B1C 的 BOC(6,1) 不真实 | 实现真 CBOC/TMBOC/QMBOC，按 Fs 退化并标注 |
| 文件输出、无 PPS | 不能直接上 B210 定时发射 | 增加 `Sink` 抽象 + UHD timed/PPS |
| 无真值/观测输出 | 无法定量评估定位/路径/时间 | 增加 `truth.csv`/`obs.rnx` |
| 无 RF 校准 | 功率/群时延/相位不可追溯 | 增加功率/时延/IQ/相位校准 |
| 全内存/大数组 | 61.44 Msps 长场景内存压力 | 流式块处理 + 环形缓冲 |
| 单进程 | 多频段/多设备难扩展 | 每频段一个合成进程 + 统一时间基准 |

---

## 2. 迁移原则

### 2.1 可以迁移（设计/算法/数据结构）

- 五段式分层；
- 场景 JSON 的字段组织；
- 卫星参数的计算顺序（几何 → 钟差 → 相对论 → TGD → 电离层 → 对流层）；
- 每毫秒两点相位/码相位插值；
- 信号属性表 + 数据/导频复幅度表；
- CN0 → 幅度、噪声、AGC、量化；
- 频率规划表；
- tag 元数据的思想（我们用 SigMF 替代）。

### 2.2 不能迁移（代码/实现）

- 任何 `.cpp/.h` 源码、常量表、注释、数据结构命名；
- 除非取得 SignalSim 商业授权。

### 2.3 必须重写/补强

- Sagnac 改正；
- 真 BOC/CBOC/TMBOC/QMBOC/AltBOC；
- B210 sink + PPS/定时；
- truth/obs；
- 校准；
- 流式内存管理；
- 多频段/多设备调度。

---

## 3. 目标架构

### 3.1 分层

```
┌─────────────────────────────────────────────────────────────┐
│ L5 场景层（Python）                                          │
│  scene.json：时间、轨迹、星座、信号、功率、异常               │
└───────────────────────┬─────────────────────────────────────┘
                        │
┌───────────────────────▼─────────────────────────────────────┐
│ L4 场景编译器（Rust）                                        │
│  - RINEX 2/3/4、星历选择                                      │
│  - 轨道/钟差/相对论/TGD/电离层/对流层/Sagnac                  │
│  - 电文编码（LNAV/CNAV/CNAV2/INAV/FNAV/BCNAV/GNAV）           │
│  - 时间服务（UTC/GPS/BDT/GST/GLO、闰秒、周翻转）              │
│  - 输出：SignalPlan + truth.csv + obs.rnx                     │
└───────────────────────┬─────────────────────────────────────┘
                        │ 每 ms 的卫星参数（二进制）
┌───────────────────────▼─────────────────────────────────────┐
│ L3 信号合成器（Rust + SIMD）                                 │
│  - 每 ms 两点插值 + 每样本 NCO                                │
│  - 码/副载波/数据/导频/NH                                     │
│  - 噪声/多径/功率/AGC                                         │
│  - IQ16/IQ8 量化                                              │
└───────────────────────┬─────────────────────────────────────┘
                        │ 复数样本块（文件/共享内存）
┌───────────────────────▼─────────────────────────────────────┐
│ L2 B210 发射层（C++17 + UHD）                                │
│  - 单/双设备、定时起流、PPS 对齐、underrun 监测               │
│  - 功率/群时延/相位校准                                      │
└───────────────────────┬─────────────────────────────────────┘
                        │ RF
┌───────────────────────▼─────────────────────────────────────┐
│ L1 验证层（Python）                                          │
│  - Android/GPS Test Plus、B210 RX、GNSS-SDR、u-blox           │
└─────────────────────────────────────────────────────────────┘
```

### 3.2 模块与职责

| 模块 | 语言 | 输入 | 输出 | 关键点 |
|---|---|---|---|---|
| `scenario` | Python | scene.json | 校验后的场景 | 轨迹段、时间、频段 |
| `rinex` | Rust | RINEX 2/3/4 | 星历/电离层/UTC | 混合星座、缓存 |
| `orbit` | Rust | 星历 + 时间 | 卫星位置/速度/钟差 | Sagnac、相对论、TGD |
| `navenc` | Rust | 星历 + 时间 | 电文比特 | 编码器+独立解码器 |
| `plan` | Rust | 卫星参数 | SignalPlan | 每 ms 状态、延迟/多普勒/功率 |
| `synth` | Rust | SignalPlan | 复数样本 | per-ms 插值、NCO、BOC |
| `sink` | Rust/C++ | 样本块 | 文件/UHD | 定时、PPS、underrun |
| `truth` | Rust/Python | 场景+星历 | truth.csv/obs.rnx | 独立计算、交叉校验 |
| `cal` | Python/C++ | 测量数据 | cal/*.json | 功率/时延/相位/时钟 |
| `verify` | Python | IQ+truth | 报告 | 相关/PSD/PVT |

### 3.3 数据模型

**场景（scene.json）**：见 `B210_v1_Technical_Plan.md` 第 6 节。

**卫星参数（SignalPlan，每 ms）**：

```rust
struct SatSamplePlan {
    svid: u8,
    system: GnssSystem,
    signal: SignalId,
    travel_time_s: f64,     // 含 TGD/iono/tropo/Sagnac
    doppler_hz: f64,
    cn0_dbhz: f32,
    nav_bit: i8,
    code_phase_chips: f64,
    carrier_phase_cycles: f64,
    subcarrier_phase: f64,
}
```

**真值（truth.csv）**：见 `B210_v1_Technical_Plan.md` 第 6.2 节。

**元数据（SigMF）**：

```json
{
  "global": {
    "core:datatype": "ci16_le",
    "core:sample_rate": 20480000,
    "core:frequency": 1575420000,
    "core:datetime": "2026-11-20T10:00:00Z",
    "gnss:week": 2398,
    "gnss:tow_at_sample0": 36000.0,
    "gnss:leap_seconds": 18,
    "gnss:scenario": "l1_cluster",
    "gnss:calibration_id": "b210_sn1234_20261120"
  }
}
```

### 3.4 接口契约

```rust
trait SignalSource {
    fn next_block(&mut self, n: usize) -> &[Complex<f32>];
}

trait Sink {
    fn open(&mut self, cfg: &SinkConfig) -> Result<()>;
    fn write(&mut self, samples: &[Complex<f32>]) -> Result<()>;
    fn flush(&mut self) -> Result<()>;
}

trait TimeService {
    fn now(&self) -> GnssTime;
    fn to_utc(&self, t: GnssTime) -> UtcTime;
    fn leap_seconds(&self, t: GnssTime) -> i32;
}
```

- `FileSink`：IQ16/SigMF；
- `UhdSink`：C++ FFI 或独立进程 + 共享内存；
- `TcpSink`：远程/GUI。

---

## 4. 信号合成核心设计（SignalSim 映射）

### 4.1 映射表

| SignalSim 设计 | 我们的实现 | 说明 |
|---|---|---|
| `CSatelliteParam` | `SatelliteParam` Rust struct | f64，1 ms 更新 |
| `SignalAttributes[32]` | `SignalSpec` 表 | 增加真 BOC/次级码 |
| `GetSatelliteSignal` | `NavModulator` trait | 数据/导频复幅度表 |
| `GetIfSample` | `PerMsInterpolator` | 每 ms 两点插值 |
| 32-bit 相位累加 | `PhaseNco`（u32/f64） | 保留整数相位，长时连续 |
| `CN0` → `Amp` | `cn0_to_amplitude` | 同一公式 |
| 噪声 + 求和 + AGC | `NoiseAgc` | 每 100 ms 调增益 |
| IQ2/4/8/16 | `Quantizer` | 增加 IQ16 默认 |
| `.tag` | SigMF + manifest | 标准化 |
| OpenMP | Rayon/thread pool | 按卫星并行、按块合并 |

### 4.2 每毫秒两点插值（保留）

```rust
struct PerMsState {
    start_carrier_phase: f64,
    start_code_phase: f64,
    start_sub_ms: f64,
    code_rate: f64,
    carrier_rate: f64,
}

fn synthesize_ms(state: &mut PerMsState, n: usize, out: &mut [Complex<f32>]) {
    let carrier_step = state.carrier_rate / n as f64;
    let code_step = state.code_rate / n as f64;
    let mut carrier = state.start_carrier_phase;
    let mut code = state.start_code_phase;
    for s in out.iter_mut() {
        let chip = prn_lookup(code);
        let sub = subcarrier(code);
        *s = chip * sub * exp_i(carrier);
        carrier += carrier_step;
        code += code_step;
    }
    state.start_carrier_phase = carrier;
    state.start_code_phase = code;
}
```

**改进**：

- 用 f64 相位，不用 32-bit 整数（避免 B210 长场景的相位截断）；
- 每样本 `exp_i` 用查表 + 线性插值，或 SIMD 复数旋转；
- 码相位用 f64，`prn_lookup` 用 `(code as usize) % code_len`，避免整数截断抖动；
- BOC 副载波按 `frac(code) * 2π * f_sc / f_code` 计算，不靠"码片翻倍"近似。

### 4.3 信号属性表（扩展）

```rust
struct SignalSpec {
    code_len_chips: u32,
    code_period_ms: f64,
    chip_rate: f64,
    nh_len: u32,
    nh_code: u64,
    frame_len_ms: u32,
    data_rate_bps: f64,
    fec: FecType,
    secondary: Option<&'static [u8]>,
    modulation: Modulation,
}
```

- `Modulation`：BPSK(n)、BOC(a,b)、CBOC、TMBOC、QMBOC、AltBOC；
- `FecType`：None、Hamming、Conv、LDPC、BCH；
- 新增信号只加一行 + 一个 PRN 生成器 + 一个电文编码器。

### 4.4 数据/导频复幅度

保留 SignalSim 的"复幅度表"思想，但用 Rust enum + match：

```rust
fn data_pilot_amplitude(sig: SignalId, data_bit: i8, pilot_bit: i8, nh: i8) -> (Complex<f32>, Complex<f32>) {
    match sig {
        SignalId::GpsL1CA => (Complex::new(data_bit as f32, 0.0), Complex::ZERO),
        SignalId::GpsL5   => (Complex::new(0.0, data_bit as f32 * FRAC_1_SQRT_2),
                             Complex::new(pilot_bit as f32 * FRAC_1_SQRT_2, 0.0)),
        // ...
    }
}
```

### 4.5 功率/噪声/AGC

- `CN0` 配置 → 幅度：
  ```
  amp = 10^((CN0_dBHz - 30) / 20) / sqrt(N_samples_per_ms)
  ```
  （SignalSim 用 `(CN0-3000)/2000`，其中 CN0 单位为 0.01 dBHz，等价。）
- 噪声：复高斯，功率由噪声底和带宽决定；
- AGC：每 100 ms 统计 clipping：
  - >1% → 增益 ×0.95；
  - <0.1% 且增益 <1 → ×1.02；
- 量化：IQ16 默认（B210 12-bit DAC），HackRF 用 IQ8。

### 4.6 多线程/SIMD

- 按卫星通道并行（Rayon `par_iter`），每通道生成 `Vec<Complex<f32>>`；
- 串行/并行归并到 `acc`（避免伪共享）；
- 每样本用 `wide`/`std::simd` 做 4–8 路复数乘加；
- 61.44 Msps 建议 GPU 或分块离线生成；20–25 Msps CPU 足够。

---

## 5. B210 发射层

### 5.1 采样率与主时钟

| 场景 | Fs | MCR | 通道 |
|---|---|---|---|
| L1 C/A | 5.0 | 40 | 1 |
| L1 簇（L1CA+L1C+B1C+E1） | 20.48 | 61.44 | 1 |
| L5/E5a/B2a | 25.0 | 50 | 1 |
| L1+B1I | 20.48 | 61.44 | 1 |
| L1 全带（+G1） | 61.44 | 61.44 | 1 |
| 同带双通道 | 30.72/通道 | 30.72 | 2 |
| 双频（两台） | 20.48 + 25 | 61.44/50 | 2 台 |

> B210 要求 MCR 是 Fs 的整数倍；多设备必须显式设同一个 MCR。

### 5.2 定时与 PPS

```cpp
usrp->set_clock_source("external");   // 10 MHz
usrp->set_time_source("external");    // PPS
usrp->set_master_clock_rate(61.44e6);
usrp->set_time_unknown_pps(uhd::time_spec_t(0.0));

uhd::tx_metadata_t md;
md.start_of_burst = true;
md.has_time_spec = true;
md.time_spec = usrp->get_time_now() + uhd::time_spec_t(3.0);
tx->send(&buf[0], n, md, 1.0);
```

- 第一包带 `time_spec`，之后 `has_time_spec=false`；
- 结束包 `end_of_burst=true`；
- 两台设备用同一绝对时间，误差 <1 样本。

### 5.3 缓冲与吞吐

- 61.44 Msps × sc16 = 245.76 MB/s；
- 发送块 1–10 ms；独立线程 + 环形缓冲；
- 监控 `UNDERFLOW`，记录并补零；
- USB3 直连、xHCI、不用 Hub；必要时调 `send_frame_size`。

### 5.4 双设备

- 两台 B210 去掉 GPSDO，共 10 MHz + PPS；
- 同 MCR/Fs/BW；
- 同一秒内 `set_time_unknown_pps(0)`；
- 读 `get_time_now()` 校验；
- 回环/合路测残余样本偏移，写 `cal/dual_delay.json`。

### 5.5 校准

| 项 | 方法 | 产物 |
|---|---|---|
| 功率 | 功率计/频谱仪测 TX gain→dBm | `cal/power.json` |
| 群时延 | TX→40 dB→RX，PN/Chirp 相关 | `cal/delay.json` |
| IQ 不平衡 | UHD cal 工具或数字预补偿 | `cal/iq.json` |
| 相位（双设备） | 合路器 + 频谱仪测相位差 | `cal/phase.json` |
| 时钟 | GPSDO/PPS + 频率计/回环 | `cal/clock.json` |

---

## 6. 时间/真值/观测

### 6.1 时间

- 内部采样域用 GPS 时，不跳秒；
- UTC 只在电文/truth 输出；
- 闰秒表：1981–2017 共 18 次，当前 GPS−UTC=18 s；
- BDT=GPST−14 s；GST=GPS−1024 周；GLONASS=UTC+3 h；
- 周翻转：电文 `WN%1024`，内部保持完整周数。

### 6.2 真值

- 独立于信号生成器计算；
- 每 0.1 s 记录接收机位置/速度、卫星方位/仰角/伪距/多普勒/CN0/iono/tropo；
- 与 SigMF 的 `week/tow_at_sample0` 对齐；
- 用于 PVT 误差、时间误差、轨迹误差评估。

### 6.3 观测

- 可选输出 RINEX OBS（伪距/多普勒/载波相位），给 RTKLIB/PPP；
- 注意：载波相位需要相位连续性设计，v1 可先输出伪距/多普勒。

---

## 7. 验证

| 层 | 手段 | 判据 |
|---|---|---|
| 单元 | PRN/电文/轨道 vs ICD/RTKLIB | 逐比特/厘米级 |
| 信号 | 相关峰/PSD/CN0 | z-score >30；主瓣符合 |
| 手机 | GPS Test Plus | ≥4 星、60 s 内定位 |
| B210 RX | 回环/频谱 | 功率/频偏/EVM |
| GNSS-SDR | IQ/实时 | 捕获/跟踪/CRC/PVT |
| u-blox | F9P | 定量 PVT/时间 |
| 时间 | PPS/示波器 | 样本 0 <1 样本 |

---

## 8. 技术路径（按能力阶段，不排工期）

### Stage 0：基线与 bring-up

- 目标：B210 能发、手机能收、工具有日志。
- 关键工作：
  - UHD 安装、`uhd_usrp_probe`；
  - 回环 40–50 dB、CW、功率/频偏；
  - 回放 gps-sdr-sim 10 s L1 C/A；
  - 手机 GPS Test Plus 看到 ≥4 星。
- 退出条件：手机出卫星；回放无 underflow。
- 风险：无 GPSDO、功率过大/过小。

### Stage 1：L1 C/A 单频闭环

- 目标：自研场景/真值/回放，L1 C/A 可复现。
- 关键工作：
  - scene.json + truth.csv；
  - 轨道/星历/LNAV；
  - per-ms 插值 + NCO；
  - IQ16 + SigMF；
  - B210 回放。
- 退出条件：手机定位；truth 与手机位置粗吻合；IQ 哈希可复现。
- 风险：电文/码相位错误。

### Stage 2：L1 多星座（1575.42 簇）

- 目标：一台 B210 同时发 GPS L1CA/L1C + Galileo E1 + BDS B1C。
- 关键工作：
  - 20.48 Msps；
  - 真 CBOC/TMBOC/QMBOC（或按 Fs 退化并标注）；
  - I/NAV、CNAV-2、B-CNAV1 编码器；
  - 多系统功率/AGC。
- 退出条件：接收机同时锁 ≥3 系统。
- 风险：BOC(6,1) 混叠、电文 FEC。

### Stage 3：L5/E5a/B2a

- 目标：25 Msps，L5 单频闭环。
- 关键工作：
  - I5/Q5 码、NH10/NH20；
  - CNAV/F/NAV/B-CNAV2；
  - 25 Msps 回放；
  - 手机/软件接收机验证。
- 退出条件：L5 捕获/跟踪；手机支持则看到 L5。
- 风险：HackRF 不适用；B210 25 Msps 可行。

### Stage 4：L1 全带（B1I+G1）

- 目标：61.44 Msps 单通道，46.32 MHz。
- 关键工作：
  - 频率规划/中心频率；
  - 多频点合成；
  - USB3 吞吐/缓冲；
  - 带通/衰减。
- 退出条件：接收机同时锁 ≥4 系统。
- 风险：61.44 Msps 吞吐、模拟滤波器边缘。

### Stage 5：双频（L1+L5）

- 目标：两台 B210，共 10 MHz+PPS。
- 关键工作：
  - 双设备定时；
  - 时延/相位校准；
  - 双频场景/真值。
- 退出条件：L1+L5 同时定位；样本对齐 <1 样本。
- 风险：相位不共本振；载波相位 RTK 不可用。

### Stage 6：实时与高级

- 目标：实时 25/61.44 Msps、多径/干扰/欺骗、RTK。
- 关键工作：
  - GPU/多线程；
  - 多径抽头；
  - 时间欺骗；
  - 换 X310 做共本振。
- 退出条件：按场景验收。

---

## 9. 方案对比与决策

| 方案 | 描述 | 优点 | 缺点 | 适用 |
|---|---|---|---|---|
| A. 直接迁移 SignalSim 代码 | 买商业授权，改 sink | 最快、功能最全 | 授权成本/条款；C++ 老架构 | 预算允许、要快 |
| **B. 设计级迁移 + clean-room（推荐）** | 参考设计，Rust 重写 | 无授权风险、可控、可测试 | 工作量大 | 长期自研 |
| C. 改 gps-sdr-sim | 在现有 C 上加 L5/多星座 | 起点简单 | 架构不匹配，等同重写 | 不推荐 |
| D. 商用模拟器 | Skydel/Spirent/IFEN | 省事 | 贵、不可定制 | 预算充足 |
| E. GNU Radio 流程 | 快速原型 | 上手快 | 61.44 Msps/定时/多设备不理想 | 只做验证 |

**推荐**：

- 如果 SignalSim 商业授权价格可接受，选 **A + 我们补 B210 sink/时间/真值**；
- 如果必须自主可控，选 **B**；
- 不建议 C；D 作为兜底；E 只做测试。

---

## 10. 风险

| 风险 | 影响 | 对策 |
|---|---|---|
| SignalSim 许可证 | 法律风险 | 只做设计参考；买授权；clean-room |
| Sagnac/几何误差 | 伪距偏差 | 显式改正 + 与 RTKLIB 对比 |
| BOC(6,1) 混叠 | L1C/E1/B1C 性能失真 | Fs ≥14.32；否则退化并标注 |
| 电文/FEC | 不定位 | 编码器+解码器+ICD 向量 |
| B210 吞吐 | underflow | 61.44 单通道；缓冲；监控 |
| 无 GPSDO | 时间/速度不可信 | 功能验证限定；加 GPSDO |
| 手机验证局限 | 无法定量 | B210 RX + GNSS-SDR/u-blox |
| 双设备相位 | RTK 不可用 | 不做 RTK；或 X310 |

---

## 11. 交付物与目录

```
gnss-b210/
├── crates/
│   ├── gnss-core/     # 时间、坐标、轨道、Sagnac
│   ├── gnss-nav/      # 电文编码/解码 + FEC
│   ├── gnss-synth/    # per-ms 插值 + NCO + BOC
│   ├── gnss-truth/    # truth/obs
│   └── gnss-cli/
├── cpp/gnss-tx/       # UHD sink
├── python/
│   ├── scenario/
│   ├── verify/
│   └── cal/
├── presets/
├── cal/
├── tests/
└── docs/
```

---

## 12. 下一步

1. **法律**：确认 SignalSim 授权边界；决定 A 还是 B。
2. **设计冻结**：确定 v1 的信号清单（建议 L1 C/A + L5）和 B210 采样率。
3. **骨架**：先写 `SignalSpec` 表、`SatelliteParam`、`PerMsInterpolator`、`FileSink`，用 gps-sdr-sim 的输出做对照。
4. **B210 sink**：UHD 定时回放 + 日志 + underrun 统计。
5. **真值**：Python 独立计算 truth，和合成器交叉校验。
6. **验证**：手机 + B210 RX + GNSS-SDR，形成第一份报告。

---

> 本方案的核心一句话：**学 SignalSim 的"场景→参数→每毫秒插值→量化"设计，不抄它的代码；用 B210 sink、时间戳、真值和校准把它变成你自己的工具。**
