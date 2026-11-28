# 基于 USRP B210 的 GNSS 场景模拟工具链 —— 工程蓝图

- 版本：v1.0
- 日期：2026-11-20
- 目标硬件：USRP B210（单台起步，双台扩展双频）
- 目标能力：GNSS 信号 + 定位/路径/运动/时间参数的可复现模拟
- 配套文档：`GNSS_SDR_SIM_Tech_Plan_and_Dev_Guide.md`

---

## 1. 产品定义：你要做的到底是什么

不是"一个能发 GPS 信号的脚本"，而是一套**场景编译器 + 信号合成器 + B210 发射器 + 真值/观测输出 + 验证器**：

```
场景描述（轨迹、时间、星座、功率、异常）
        │
        ▼
[1] 场景编译器：轨道/钟差/电离层/对流层/可见性/电文
        │  输出：信号计划 + 真值 + 观测
        ▼
[2] 信号合成器：码/载波/副载波/多普勒/功率/噪声
        │  输出：复数基带样本流
        ▼
[3] B210 发射器：UHD 定时流、PPS 对齐、多设备同步
        │  输出：1575.42 / 1176.45 MHz RF
        ▼
[4] 被测接收机
        │
        ▼
[5] 验证器：PVT/时间/路径误差 vs 真值
```

**核心交付物**（每次运行都产出）：

| 产物 | 格式 | 用途 |
|---|---|---|
| `scene.json` | JSON | 输入场景，可版本化、可复现 |
| `signal_plan.bin` | 二进制 | 每卫星状态（延迟/多普勒/功率/电文索引） |
| `truth.csv` | CSV | 接收机位置/速度/时间/星历/伪距/多普勒/CN0 |
| `rf.iq` | IQ16/IQ8 | 基带样本 |
| `rf.sigmf-meta` | SigMF JSON | 采样率、中心频率、GPS 周/TOW、群时延 |
| `obs.rnx` | RINEX OBS | 可选，给 RTKLIB/PPP 用 |
| `manifest.json` | JSON | SHA-256、版本、校准 ID、配置快照 |
| `report.pdf` | PDF | 捕获/PSD/CN0/PVT 误差报告 |

> "定位、路径、运动、时间参数"主要活在 `truth.csv` 和 `obs.rnx` 里；RF 只是把它们"广播"给接收机。**没有真值输出的模拟器，无法做定量评估。**

---

## 2. B210 的硬约束（架构必须以此为前提）

来自 Ettus B2x0 手册与实测经验：

| 约束 | 数值 | 对架构的影响 |
|---|---|---|
| TX 通道 | 2 | 可做双通道，但共享 TX LO |
| TX LO | 2 路共用 | **不能一 L1 一 L5** |
| 最大模拟带宽 | 56 MHz | L1 全带（≈47 MHz）刚好；L1+L5（≈410 MHz）不可能 |
| 最大主时钟 | 61.44 MHz（双通道 30.72） | 单通道 61.44 Msps；双通道各 30.72 Msps |
| DAC | 12 bit | 用 IQ16，别用 IQ8 做计量 |
| 参考输入 | 外部 10 MHz（J100）、外部 PPS（J104） | 多设备同步的基础 |
| GPSDO | 可选（U100） | **装了 GPSDO 就不能用外部 10 MHz**，二者互斥 |
| 定时能力 | FPGA timed commands / timed sampling | 可做样本级定时起流 |
| TX 最大功率 | +20 dBm（勿超） | 必须外加 40–60 dB 衰减 |
| RX 最大输入 | -15 dBm | 回环至少 30 dB，建议 40–50 dB |
| 主机接口 | USB 3.0 | 61.44 Msps × 4 B = 245 MB/s，接近上限 |

### 2.1 由此得到的四条铁律

1. **一台 B210 一次只能覆盖一个频段组**：L1 全带（47 MHz）或 L5 组（21 MHz）或 E5b 组。
2. **双频必须两台 B210（或 B200）**，共 10 MHz + PPS；或者换 X310 双子板。
3. **B210 的双通道共享 LO**，两路各 30.72 Msps 时覆盖的是**同一个 30.72 MHz 窗口**，不能拼成 61.44 MHz，也不能跨 L1/L5；要覆盖 L1 全带 47 MHz，必须用**单通道 61.44 Msps**。
4. **要载波相位相干，必须共本振**；两台 B210 即使共 10 MHz，TX 载波相位仍有未知常数，需要标定，且随温度漂移。

### 2.2 推荐工作模式：离线优先，实时其次

| 模式 | 做法 | 优点 | 缺点 |
|---|---|---|---|
| **离线生成 + B210 回放** | 生成 IQ16 文件，UHD 流式回放 | 可复现、可校验、可跑长场景、CPU 压力小 | 占磁盘；不能实时改场景 |
| 实时合成 + 直发 | 合成器直接喂 UHD | 可交互、可闭环 | 61.44 Msps 对 CPU/GPU 要求高；underrun 风险 |
| 混合 | 10–30 s 预生成，循环/拼接 | 平衡 | 拼接处相位需处理 |

**建议 v1 只做离线生成 + 回放**，把实时合成放到 v2；这样能把"信号正确性"和"实时性"两个风险分开。

---

## 3. 总体架构（五层）

```
┌──────────────────────────────────────────────────────────────┐
│ L5 场景层（Python）                                           │
│  scene.json：时间、轨迹、星座、信号、功率、异常                │
└───────────────────────┬──────────────────────────────────────┘
                        │
┌───────────────────────▼──────────────────────────────────────┐
│ L4 场景编译器（Rust/C++）                                     │
│  - RINEX 2/3/4 解析、星历选择                                  │
│  - 轨道/钟差/电离层/对流层/可见性                              │
│  - 电文编码（LNAV/CNAV/CNAV2/INAV/FNAV/BCNAV/GNAV）            │
│  - 时间服务（UTC/GPS/BDT/GST/GLO、闰秒、周翻转）               │
│  - 输出 signal_plan + truth + obs                              │
└───────────────────────┬──────────────────────────────────────┘
                        │ 二进制计划（1 Hz 状态 + 1 ms 插值）
┌───────────────────────▼──────────────────────────────────────┐
│ L3 信号合成器（Rust/C++ + SIMD）                              │
│  - 每卫星：码 NCO、载波 NCO、副载波、数据/导频                │
│  - 分数延迟、多普勒、功率、噪声、多径                          │
│  - IQ16/IQ8 量化、AGC                                          │
└───────────────────────┬──────────────────────────────────────┘
                        │ 复数样本（共享内存/文件）
┌───────────────────────▼──────────────────────────────────────┐
│ L2 B210 发射层（C++17 + UHD）                                 │
│  - 单/双设备、定时起流、PPS 对齐、underrun 监测                │
│  - 功率/群时延/相位校准表                                      │
└───────────────────────┬──────────────────────────────────────┘
                        │ RF
┌───────────────────────▼──────────────────────────────────────┐
│ L1 验证层（Python）                                           │
│  - GNSS-SDR / PocketSDR / u-blox                              │
│  - PVT vs truth、时间误差、CN0、捕获时间                       │
└──────────────────────────────────────────────────────────────┘
```

### 3.1 技术栈选择

| 层 | 语言 | 理由 |
|---|---|---|
| 场景 | Python 3.11+ | 快速迭代、JSON/YAML、绘图、RINEX 工具 |
| 编译器 | Rust（或 C++20） | 性能、内存安全、测试友好；RINEX/轨道/电文 |
| 合成器 | Rust/C++ + AVX2/AVX-512 | 61.44 Msps 需要 SIMD；Rust 可用 `std::simd`/`wide` |
| 发射 | C++17 + UHD | UHD 官方 API 最完整；定时/多设备支持最好 |
| 验证 | Python | GNSS-SDR/RTKLIB 都是 C++，Python 做胶水 |

**不建议**：

- 纯 Python 做 61.44 Msps 合成（太慢）；
- GNU Radio 做主发射链（定时/多设备/低抖动不如直接 UHD；可用于快速频谱验证）；
- 直接在 B210 上跑实时 47 MHz 全带 + 30 星（CPU 不够，需 GPU/FPGA）。

---

## 4. B210 播放引擎设计（最关键的一层）

### 4.1 采样率与主时钟选择

B210 的主时钟（MCR）必须是采样率的整数倍，范围 5–61.44 MHz。建议固定 MCR，避免自动切换导致同步丢失。

| 场景 | 采样率 | MCR | 通道 | 说明 |
|---|---|---|---|---|
| GPS L1 C/A 单频 | 5.0 Msps | 40 MHz | 1 | 2.046 MHz 主瓣，余量充足 |
| L1 簇（GPS/GAL/B1C） | 20.48 Msps | 61.44 MHz | 1 | 61.44/3，覆盖 14.32 MHz BOC |
| L5/E5a/B2a | 25.0 Msps | 50 MHz | 1 | 覆盖 20.46 MHz |
| L1 全带（含 B1I/G1） | 61.44 Msps | 61.44 MHz | 1 | 覆盖 ≈47 MHz；56 MHz 模拟带宽 |
| 同带双通道 | 30.72 Msps/通道 | 30.72 MHz | 2 | 共享 LO，两路同一 30.72 MHz 窗口 |
| 双频（两台） | 20.48 + 25 | 61.44/50 | 2 台 | 共 10 MHz + PPS |

> 对多设备，**必须显式设置相同的 MCR**，不要依赖 `auto_tick_rate`；否则两台设备的 tick 不一致，定时命令会对不齐。

### 4.2 时钟与时间同步

**方案 A：内置 GPSDO（最简单）**

```cpp
usrp->set_clock_source("gpsdo");
usrp->set_time_source("gpsdo");
// 等 GPS 锁定（LED100 绿）
```

- 优点：单台即可溯源 UTC；
- 缺点：**装了 GPSDO 就不能用外部 10 MHz**；两台设备的 GPSDO 独立，PPS 对齐约 10–50 ns（3–15 m），频率不相干。

**方案 B：外部共 10 MHz + PPS（多设备推荐）**

```cpp
usrp->set_clock_source("external");
usrp->set_time_source("external");
usrp->set_master_clock_rate(61.44e6);
usrp->set_time_unknown_pps(uhd::time_spec_t(0.0)); // 在 PPS 后调用
```

- 需要去掉 GPSDO 模块（硬件互斥）；
- 共源 10 MHz 保证频率相干；PPS 定义秒边界；
- 两台设备的 `set_time_unknown_pps(0)` 要在同一个秒内先后调用，之后读取 `get_time_now()` 校验；若差整数秒，用 `set_time_now()` 修正。

**方案 C：自由振荡（仅功能验证）**

- 不推荐；1 ppm ≈ 1575 Hz ≈ 300 m/s 距离率误差。

### 4.3 定时起流（样本级对齐）

```cpp
uhd::tx_streamer::sptr tx = usrp->get_tx_stream(uhd::stream_args_t("sc16", "sc16"));

uhd::tx_metadata_t md;
md.start_of_burst = true;
md.end_of_burst   = false;
md.has_time_spec  = true;
md.time_spec      = usrp->get_time_now() + uhd::time_spec_t(3.0); // 3 s 后开始

// 第一次 send 带 time_spec，之后置 has_time_spec=false
size_t sent = tx->send(&buf[0], nsamps, md, 1.0);
```

- `start_of_burst=true` 只在第一包；
- 之后 `has_time_spec=false`，连续流；
- 结束包 `end_of_burst=true`；
- 两台设备用**同一个绝对时间**（同一 PPS 基准 + 3 s），误差 <1 样本。

### 4.4 缓冲与吞吐

- 61.44 Msps × `sc16`（4 B/样本）= **245.76 MB/s**，接近 USB3 实际上限；
- 若 UHD 支持 `sc8`，可用 2 B/样本降到 123 MB/s，但 B210 的 12-bit DAC 用 `sc8` 会损失动态范围；**建议 `sc16` + 单通道 61.44**，或降到 30.72；
- 发送缓冲 1–10 ms（61.44k–614k 样本），用独立线程 + 环形缓冲；
- 监控 `tx->recv_async_msg` 的 underflow（`event_code::UNDERFLOW`），记录并重发/补零；
- USB3 控制器建议 xHCI、直连、不用 Hub；`send_frame_size`/`recv_frame_size` 可调（如 2048/4096）。

### 4.5 双设备同步流程（双频）

```
1. 两台 B210 去掉 GPSDO，接共 10 MHz + PPS 分配器
2. 设置相同 MCR/采样率/带宽
3. 分别 set_clock_source("external") / set_time_source("external")
4. 在同一秒内依次 set_time_unknown_pps(0)
5. 读取两台 get_time_now()，差值 >1 ms 则告警
6. 计算统一 t_start = max(now1, now2) + 3 s
7. 两台各起一个发送线程，第一包 md.time_spec = t_start
8. 用回环/合路器测残余样本偏移，写入 calibration.json
```

**残余偏移的影响**：25 Msps 下 1 样本 = 40 ns = **12 m** 伪距；L1 载波 40 ns = 63 周 = **6.05°** 相位。伪距测试要求 <1 样本；载波相位测试要求共本振 + 相位标定。

---

## 5. 信号合成引擎设计

### 5.1 每卫星的状态

```rust
struct SatState {
    prn: u8,
    band: Band,
    code_phase: f64,      // chips
    carrier_phase: f64,   // cycles
    code_rate: f64,       // chips/s，含码多普勒
    carrier_freq: f64,    // Hz，含多普勒
    delay: f64,           // s
    amplitude: f64,       // 线性幅度
    nav_bit: i8,          // ±1
    subcarrier_phase: f64,
}
```

### 5.2 每样本合成

```
for sat in active:
    chip = code_lookup(sat.code_phase)
    sub  = subcarrier(sat.subcarrier_phase)
    s   += sat.amplitude * sat.nav_bit * chip * sub * exp(j*2π*sat.carrier_phase)
    sat.code_phase      += sat.code_rate * dt
    sat.carrier_phase   += sat.carrier_freq * dt
    sat.subcarrier_phase += f_sc * dt
```

- **相位连续**：`carrier_phase` 用 f64 累加，绝不在 0.1 s 边界重置；
- **延迟连续**：`delay(t)` 用三次/二次插值，不要阶跃；
- **码多普勒**：`code_rate = f_chip * (1 + f_d/f_c)`；
- **BOC**：副载波相位与码片边界对齐（`frac(code_phase)*2π*f_sc/f_code`）；
- **量化**：先算浮点，再 AGC 归一化，最后 IQ16。

### 5.3 电文与 FEC

- 每个信号一个 encoder + 一个独立 decoder；
- 必须通过"编码→解码→与 RINEX 原值比对"；
- L2C/L5/I/NAV/F/NAV 的卷积码、L1C/B1C/B2a 的 LDPC、B1I/B3I 的 BCH、GLONASS 的汉明码，逐个单独验证；
- **不要**用"看起来像"的随机比特；接收机一定会校验 CRC/奇偶。

### 5.4 功率与噪声

- 按 CN0 配置，而不是固定 SNR：
  ```
  CN0 = P_signal / N0
  N0 = k*T 或直接给 dBm/Hz
  ```
- 噪声：复高斯白噪声，功率由带宽和噪声系数决定；
- 路径损耗：`FSPL = 20log10(d) + 20log10(f) - 147.55`；
- 天线方向图：仰角/方位角查表；先做全向，再做接收机天线方向图；
- AGC：输出 RMS 归一化，manifest 记录 target RMS 与 clipping 计数。

### 5.5 性能预算

- 61.44 Msps × 30 星 ≈ 每样本 30 次码/副载波查表 + 30 次复乘加；
- 估算 15–30 GFLOP/s；AVX2 单核约 20–30 GFLOP/s，需要 2–4 核；
- 离线生成可以"慢于实时"（例如 0.5×），回放不受影响；
- 实时 61.44 Msps 建议 GPU（CUDA/OpenCL）或 FPGA；CPU 只做 20–25 Msps。

---

## 6. 场景/轨迹/时间引擎

### 6.1 轨迹段

| 类型 | 参数 | 用途 |
|---|---|---|
| `static` | LLA/ECEF | 固定点、TTFF |
| `linear` | 起点、速度、航向、时长 | 匀速直线 |
| `circle` | 中心、半径、速度 | 圆周（gps-sdr-sim 的 circle.csv） |
| `waypoint` | 一系列点 + 速度/加速度限制 | 路径规划、车辆 |
| `nmea` | NMEA GGA 文件 | 真实轨迹回放 |
| `rocket` | 初始位置/速度/加速度/重力 | 高动态 |
| `sinusoidal` | 振幅、频率 | 振动/动态应力 |

### 6.2 时间模型

```json
{
  "time": {
    "system": "UTC",
    "start": "2026-11-20T00:00:00Z",
    "duration_s": 600,
    "leap_seconds": 18,
    "week_rollover": "auto",
    "clock_bias": { "af0": 0.0, "af1": 1e-12, "af2": 0.0 }
  }
}
```

- 内部采样域一律 GPS 时（不跳秒）；
- UTC 只在电文/truth 输出层换算；
- 闰秒事件：`dtLS/WNlsf/DN/dtLSF`；
- 周翻转：`WN % 1024`，但内部保持完整周数；
- 时间异常：TOW 跳变、UTC 参数错配、接收机 RTC 偏置（后者在接收机侧）。

### 6.3 真值输出

`truth.csv` 至少包含：

```
week,tow,utc,x,y,z,vx,vy,vz,lat,lon,h,
prn,sys,az,el,range,range_rate,doppler,cn0,iono,tropo,clock_bias
```

每 0.1 s 一行（或每 1 s），与 RF 的 `tow_at_sample0` 对齐。验证时用接收机 PVT 与之比较，算 CEP50/95、时间误差、速度误差。

---

## 7. 校准（这是自研工具的护城河）

### 7.1 功率校准

- 用功率计（或频谱仪）测 B210 TX 输出 vs `set_tx_gain()`，在 1575.42/1176.45 MHz 各做一张表；
- 存 `cal/power_b210_snXXXX.json`；
- 运行时按目标接收机输入功率反查增益 + 外接衰减。

### 7.2 群时延校准

- 回环：TX/RX A → 40 dB 衰减 → RX2 A；
- 发已知 PN/Chirp，相关测峰值；
- 记录每通道/频点的 `group_delay_ns`；
- 双设备时，用合路器 + 接收机测相对时延，写入 `cal/dual_delay.json`。

### 7.3 IQ 不平衡/LO 泄漏

- B210 的 LO 泄漏会落在带中心；把 LO 偏置 5–10 MHz，信号数字搬移；
- 若 UHD 提供 B2x0 的 TX DC/IQ 校准工具则使用；否则测出镜像/DC，做数字预补偿；
- 外接 1575/1176 MHz 带通，抑制谐波/镜像。

### 7.4 相位校准（双设备/双频）

- 两台 B210 共 10 MHz 时，TX 载波相位有未知常数；
- 用合路器把两路合成，送频谱仪/接收机，测相位差；
- 存 `cal/dual_phase.json`（频率、温度、时间戳）；
- 每次开机复测；温度变化 >5°C 重测；
- **如果要做 RTK 载波相位，双 B210 方案不够稳，建议 X310 双子板共本振。**

### 7.5 时钟校准

- GPSDO/PPS：用示波器测 PPS 与 10 MHz 的相位；
- 测 1 ppm 对应 1575 Hz/1176 Hz；目标 ≤0.01–0.05 ppm；
- 记录 `cal/clock.json`（频率偏差、PPS 抖动、温度）。

---

## 8. 验证体系

### 8.1 分层验证

| 层 | 工具 | 判据 |
|---|---|---|
| 单元 | Rust `#[test]` | PRN 与 ICD 逐比特一致；电文 encode/decode 往返 |
| 信号 | Python + NumPy | 相关峰 z-score >30；PSD 主瓣/旁瓣符合理论 |
| 接收机 | GNSS-SDR / PocketSDR | 捕获、跟踪、CRC、PVT |
| 硬件 | u-blox F9P / 手机 | 冷启动 TTFF、CN0、定位误差 |
| 时间 | 示波器 + PPS | 样本 0 与 PPS 对齐 <1 样本 |
| 双设备 | 回环/合路 | 相对时延 <1 样本；相位漂移记录 |

### 8.2 验收指标（v1）

- 静态 L1 C/A：水平误差 <5 m（95%），TTFF <60 s；
- 静态 L5：水平误差 <10 m；
- 动态圆周：轨迹误差 <10 m（95%），速度误差 <0.5 m/s；
- 时间：UTC 输出与 truth 差 <1 µs（接收机侧）；
- 双设备：样本对齐 <1 样本，连续 30 min 无 underrun；
- 可复现：同一 scene + 同一校准 → IQ SHA-256 一致（或差异可解释）。

---

## 9. 路线图（B210 版）

### P0：B210 打通（第 1–2 周）

- 安装 UHD 4.x、GNU Radio（可选）、GNSS-SDR、RTKLIB；
- `uhd_find_devices`、`uhd_usrp_probe`；
- 配置时钟/PPS（GPSDO 或外部 10 MHz+PPS）；
- 回环：TX→40 dB→RX，发 CW，测功率/频偏/相噪；
- 回放 `gps-sdr-sim` 生成的 10 s L1 C/A，用 GNSS-SDR 验证；
- 产出：bring-up 脚本、功率表、回环基线。

**验收**：GNSS-SDR 能捕获 ≥4 颗星；回环 EVM/功率可重复。

### P1：单频 L1 C/A + L5（第 3–6 周）

- 场景 JSON + 轨迹（static/linear/circle）；
- 轨道/电文（LNAV、CNAV）；
- 合成器（NCO、码、载波、噪声、IQ16）；
- truth.csv + SigMF + manifest；
- B210 回放 5/25 Msps；
- GNSS-SDR 闭环 PVT。

**验收**：静态 L1 误差 <5 m；L5 捕获/跟踪；truth 与 PVT 对齐。

### P2：L1 多星座 + 时间（第 7–12 周）

- GPS L1C、Galileo E1、BDS B1C（1575.42 簇，20.48 Msps）；
- 闰秒/周翻转/TOW 跳变/钟漂；
- 自动化回归（每晚生成 + 验证）；
- 真实接收机（u-blox F9P）测试。

**验收**：一台 B210 同时被接收机锁定 ≥3 系统；时间异常可复现。

### P3：L1 全带 + 双频（第 13–20 周）

- L1 全带 47 MHz（B1I + L1/E1/B1C + G1），61.44 Msps；
- 第二台 B210：L5 25 Msps，共 10 MHz/PPS；
- 双设备时延/相位校准；
- 30 min 稳定性 + underrun 监测。

**验收**：B210 单台锁定 ≥4 系统；双台 L1+L5 同时定位；样本对齐 <1 样本。

### P4：实时与高级（第 21 周+）

- GPU 实时合成（61.44 Msps）；
- 多径/干扰/欺骗；
- 载波相位 RTK（若换 X310）；
- GUI/API/远程控制。

---

## 10. 仓库结构建议

```
gnss-b210/
├── Cargo.toml                 # Rust workspace
├── crates/
│   ├── gnss-core/             # 时间、坐标、轨道、星历
│   ├── gnss-nav/              # 电文编码/解码 + FEC
│   ├── gnss-synth/            # 信号合成 + 量化
│   ├── gnss-truth/            # 真值/观测输出
│   └── gnss-cli/              # 命令行
├── cpp/
│   └── gnss-tx/               # UHD 发射（C++17）
├── python/
│   ├── scenario/              # 场景编辑/校验
│   ├── rinex/                 # 下载/缓存
│   └── verify/                # 相关/PSD/PVT 报告
├── presets/                   # 场景模板
├── cal/                       # 功率/时延/相位/时钟校准
├── tests/                     # 单元/回归/黄金向量
├── docs/                      # 本蓝图、ICD 摘要、ADR
└── scripts/                   # bring-up、回环、自动化
```

### 10.1 关键接口

```rust
trait Sink {
    fn open(&mut self, cfg: &SinkConfig) -> Result<()>;
    fn write(&mut self, samples: &[Complex<f32>]) -> Result<()>;
    fn flush(&mut self) -> Result<()>;
}
```

- `FileSink`（IQ16/SigMF）
- `UhdSink`（C++ FFI 或独立进程 + 共享内存）
- `TcpSink`（远程/GUI）

### 10.2 推荐开发顺序

1. 先做 `FileSink` + 离线 IQ，验证信号正确；
2. 再做 `UhdSink` 回放，验证 B210 链路；
3. 最后做实时合成，避免"信号不对 + 实时不对"同时排查。

---

## 11. 风险与对策

| 风险 | 概率 | 影响 | 对策 |
|---|---|---|---|
| B210 双通道共享 LO 导致双频不可行 | 确定 | 高 | 双频用两台；或 X310 |
| 61.44 Msps USB3 吞吐不足 | 中 | 高 | sc16 单通道；降 30.72；调 frame size；xHCI 直连 |
| 实时合成 CPU 不够 | 高 | 中 | 离线优先；GPU/多线程；20 Msps 起步 |
| 双设备样本对齐误差 | 中 | 高 | 共 10 MHz+PPS；定时起流；回环标定 |
| 相位漂移（双设备） | 高 | 高 | 不做 RTK；或换共本振 X310 |
| LO 泄漏/镜像 | 高 | 中 | LO 偏置 5–10 MHz；带通；数字预补偿 |
| 时钟精度不足 | 中 | 高 | GPSDO/OCXO；≤0.01–0.05 ppm |
| 电文/FEC 错误 | 中 | 高 | 编码器+独立解码器+ICD 向量+接收机 |
| 法规 | 中 | 高 | 只做传导/屏蔽；40–60 dB 衰减 |
| 许可证（若复用 SignalSim） | 高 | 高 | 商业授权或 clean-room |

---

## 12. 第一周就做的 10 件事

1. 装 UHD 4.x，`uhd_find_devices` 确认 B210 识别。
2. `uhd_usrp_probe` 记录 MCR、TX/RX 增益范围、GPSDO 是否存在。
3. 决定时钟方案：GPSDO 还是外部 10 MHz+PPS（二者互斥）。
4. 接 40–50 dB 衰减 + DC Block，做 TX→RX 回环。
5. 发 1575.42 MHz CW，测输出功率 vs gain，存表。
6. 发 1176.45 MHz CW，重复。
7. 用 `gps-sdr-sim` 生成 10 s L1 C/A，用 UHD 回放，GNSS-SDR 捕获。
8. 测 PPS 与样本 0 的对齐（示波器/回环）。
9. 写 `scene.json` 最小 schema + `truth.csv` 生成器。
10. 把上述步骤脚本化，形成 `bringup.sh` / `bringup.ps1`。

---

## 13. 结论

- **B210 是单频段王者、双频段的半成品**：一台覆盖 L1 全带或 L5，不能同时 L1+L5；双频必须两台或 X310。
- **先离线、后实时**：离线生成 + B210 回放能在 2 个月内形成可用工具；实时 61.44 Msps 是第二阶段。
- **真值是核心**：没有 truth.csv/obs.rnx，就无法评估"定位/路径/运动/时间"模拟得对不对。
- **校准是护城河**：功率、群时延、IQ 不平衡、双设备相位，决定工具是"玩具"还是"计量设备"。
- **电文/FEC 是最容易翻车的地方**：每个信号必须编码→解码往返 + 真实接收机验证。
