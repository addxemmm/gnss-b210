# SDR 发射抽象层与多设备能力说明

本文档定义 `gnss-b210` 平台在 **C++ 发射器（`cpp/gnss-tx`）** 与 **Python 控制面（`backend/`）** 中的 SDR 驱动抽象契约、安全门禁边界，以及现役设备（USRP B210）与后续规划 SDR 硬件的能力对比与物理约束。

---

## 1. 设计目标

1. **核心与驱动解耦**：信号合成（Rust `gnss-sim`）只输出标准小端 interleaved IQ16（`sc16`）+ SigMF 元数据，发射器主流程通过统一抽象接口驱动具体 SDR 硬件。
2. **安全门禁前置**：无论采用何种驱动，真实射频发射前必须通过 `--tx`、`GNSS_ALLOW_TX=1`、设备白名单与硬件标识复核；默认始终为 `--dry-run`。
3. **能力显式建模**：不同 SDR 的频率范围、瞬时带宽、主时钟率（MCR）、TX 通道数、本振共享（LO sharing）与时钟锁定能力在控制面与发射端显式声明，避免前端/API 下发硬件不可达的参数组合。

---

## 2. C++ `SdrSink` 接口（`cpp/gnss-tx`）

### 2.1 接口定义（`src/sdr_sink.hpp`）

`gnss-tx` 将射频发射抽象为 `gnss_tx::SdrSink` 纯虚基类，并由 `create_sdr_sink(const Options& opts)` 按 `--driver <name>` 构造具体驱动：

```cpp
struct TxStats {
    std::uint64_t samples_sent = 0;
    std::uint64_t underflows = 0;
    std::uint64_t async_errors = 0;
    std::uint64_t send_timeouts = 0;
    // M14-2: send() returning 0 while a timed burst is still waiting for
    // --start-delay to elapse (expected), not a steady-state USB3 stall.
    std::uint64_t startup_timeouts = 0;
    bool interrupted = false;
    bool completed = false;
};

struct SdrDriverCapabilities {
    std::string name;
    bool implemented = false;
    double min_freq_hz = 0.0;
    double max_freq_hz = 0.0;
    double min_rate_sps = 0.0;
    double max_rate_sps = 0.0;
    double min_bandwidth_hz = 0.0;
    double max_bandwidth_hz = 0.0;
    double min_gain_db = 0.0;
    double max_gain_db = 0.0;
    std::size_t tx_channels = 1;
    bool shared_tx_lo = true;
    bool supports_timed_tx = false;
};

class SdrSink {
public:
    virtual ~SdrSink() = default;

    virtual const char* driver_name() const = 0;
    virtual SdrDriverCapabilities capabilities() const = 0;
    virtual void configure() = 0;
    virtual TxStats run(SampleSource& src, std::uint64_t target_samples,
                        const std::atomic<bool>& stop) = 0;
    // M12-1: live gain change; default is a no-op for drivers without it.
    virtual bool set_tx_gain(double gain_db) { (void)gain_db; return false; }
};
```

### 2.2 CLI 约定与驱动选择

- `--driver <name>`：指定 SDR 驱动，默认 `uhd`。
  - **已实现（active）**：`uhd`（`UhdB210Sink`，基于 UHD `multi_usrp`）。
  - **规划中（planned）**：`hackrf`（已提供条件编译）、`bladerf`、`pluto`、`limesdr`、`uhd_x310`。在 `options.cpp`（`validate_options`）及工厂函数 `create_sdr_sink` 中均会明确区分“未实现的规划驱动”与“未知驱动”，并列出当前可用与规划驱动列表。
- `--channel <0|1>`：选择 TX 通道（B210 上 `0 = TX/RX A`、`1 = TX/RX B`，输出计划中打印为 `TX0` / `TX1`）。
- `--mcr <hz>`：指定主时钟率（如 `40000000`、`40920000`）；`0` 表示沿用驱动默认行为。
- `--send-frame-size <bytes>` / `--num-send-frames <n>`：UHD USB3 `stream_args` 传输帧参数。**注意 `send_frame_size` 在 UHD 中以字节计**（B210 单帧上限 2040 sc16 + 16 B CHDR = 8176 B），`gnss-tx` 默认 `8192`（live 高采样率由控制面传 `--num-send-frames 4096`）。
- 信号处理：`main.cpp` 注册 `SIGINT`、`SIGTERM`（`#ifdef SIGTERM`）与 `SIGHUP`（`#ifdef SIGHUP`），收到信号后置位 `g_stop` 触发优雅收尾。

### 2.3 `UhdB210Sink` 生产实现要点（`src/tx_engine.hpp/.cpp`）

1. **打开后硬件序列号二次核验**：`configure()` 调用 `uhd::usrp::multi_usrp::make(opts_.args)` 后立即读取 `get_usrp_tx_info(opts_.channel)` 中的 `mboard_serial`，使用 `serial_is_whitelisted()` 核对通过后才允许配置 MCR、频点、增益与天线。
2. **定时起流与突发收尾**：首包携带 `start_of_burst = true`、`has_time_spec = true`（`now + start_delay`）；无论正常结束、`SIGINT/SIGTERM/SIGHUP` 中断，还是发生连续 `send()` 超时/异常，都在退出前保证发送零长度 `end_of_burst = true` 数据包，防止硬件停留在载波悬空状态。
3. **EOB 后异步事件排空**：发送 `end_of_burst` 之后，以 50 ms 上限轮询 `recv_async_msg()`（收到 `EVENT_CODE_BURST_ACK` 后非阻塞排空剩余队列并提前结束），确保尾部的 `UNDERFLOW`、`SEQ_ERROR`、`TIME_ERROR` 事件完整计入 `TxStats`。
4. **零欠载连续流消费（`FollowDir` / `M9-1b`）**：`FollowDir` 采用**专用预读线程 + 3 s 有界环形缓冲 + 预打开下一块 + 单一回收线程**：UHD 发送热路径只做环形缓冲内存拷贝，**绝不执行 `stat()` / `open()` / 建线程**（进度日志改为 `\n` 并统计 `source_stalls`）。消费完成的 chunk 移入 `free/` 复用目录，配合后端 `posix_fallocate` 预分配与 `gnss-sim --reuse-out` 原地覆写消除 tmpfs 分配抖动；`~FollowDir()` 停止预读与回收线程并 `join()` 后清理未消费文件，避免悬挂线程或 `/dev/shm` 泄漏。
5. **实时线程优先级与启动/稳态超时分离（`M14-2` / `M14-3`）**：`run()` 进入发送循环前调用 `uhd::set_thread_priority_safe(1.0F, true)`（`<uhd/utils/thread.hpp>`），并打印 `thread:   realtime priority enabled` 或 `thread:   realtime priority unavailable (normal priority)`；**无 `CAP_SYS_NICE` 只降级、不报错退出**。**注意服务前提**：`gnss-web.service` 必须配置 `LimitRTPRIO=99` 与 `AmbientCapabilities=CAP_SYS_NICE`（通过 `sudo bash deploy/install.sh` 安装），否则 systemd 默认 `LimitRTPRIO=0` 会导致 `pthread_setschedparam` 失败并退回普通优先级（`M14-3` 实测暴露）。`--start-delay > 0` 时 UHD 会在 ~50 ms 内填满 `num_send_frames`，随后 `send()` 持续阻塞至硬件时间到达 `now + start_delay`，期间返回 0 属定时起播的正常等待：`is_startup_timeout_window(elapsed, start_delay, send_timeout)`（`elapsed < start_delay + send_timeout` 且 `start_delay > 0`）内的 0 字节返回计入 `startup_timeouts`，其余计入 `send_timeouts`；启动窗内**不累计**连续超时，稳态连续 10 次超时熔断逻辑不变。总结行在 `send_timeouts=` 后新增 `startup_timeouts=`，其余字段名与顺序保持兼容（`backend/app/services/quick.py` 的 `underflows`/`source_stalls`/`tx_rate_msps` 正则不受影响）。单测见 `tests/test_tx_stats.cpp`（CTest `tx_stats`）。

---

## 3. 后端多 SDR 驱动契约（控制面）

控制面（`backend/app/services/sdr.py` 与 `/api/v1/devices`）维护与发射器对齐的驱动注册表与能力元数据：

| 字段 / 契约项 | 语义与用途 |
|---|---|
| `driver` / `cli_driver` | 控制面驱动 ID（如 `uhd_b210`）及其传给 `gnss-tx --driver` 的 CLI 名称（如 `uhd`） |
| `active` / `implemented` | 是否允许真实调度发射；未实现的规划驱动仅暴露能力元数据供前端展示，禁止发起 TX |
| `freq_range_hz` | 支持的射频中心频率范围（用于校验选定 GNSS 频点是否可达） |
| `max_bandwidth_hz` / `max_rate_sps` | 最大基带/射频带宽与最大采样率 |
| `tx_channels` / `shared_tx_lo` | TX 通道数量及是否共享发射本振（决定双通道能否独立调谐到不同频段） |
| `mcr_rule` | 给定目标采样率 `fs` 时对应的主时钟率（MCR）推导策略（如 B210：`4.092 / 20.46 Msps -> 40.92 MHz`，`5 / 10 / 20 Msps -> 40 MHz`，避免非整数抽取导致码率/载波时间漂移） |
| `safety_requirements` | 发射前必须满足的硬件安全门禁（如 B210 必须校验自定义 FPGA MD5 与设备序列号白名单，并写入 `tx_audit.ndjson`） |

控制面通过 `GET /api/v1/devices` 向前端暴露当前活跃驱动与已注册驱动的能力边界（同时保留既有响应字段向后兼容），并在拉起 `gnss-tx` 时显式传入 `--driver`、`--channel`、`--args serial=...` 与 `--mcr`。前端 `lib/deviceCapabilities.ts` 对该响应做 `freq/sample_rate/gain/tx_channel` 校验，越界时在 `RfTunePanel` 告警并阻止 `startQuickSim`；规划的 HackRF/bladeRF/Pluto/LimeSDR/X310 在面板中标注“未实现”。`QuickSession.stream_storage` 为 `disk` 时 `LaunchDock` 显示 underflow 风险告警。

### 3.1 HackRF One 条件编译（M5-2）

- `src/hackrf_convert.hpp`：纯函数 `sc16_to_sc8()` / `convert_sc16_to_sc8()`，右移 8 bit 并钳位 `[-128,127]`；`tests/test_hackrf_convert.cpp` 覆盖 0、±满量程与 I/Q 交织边界。
- `src/hackrf_sink.{hpp,cpp}`：能力声明 `1 MHz–6 GHz / 2–20 Msps / 0–47 dB / 1 TX channel`，`configure()` 设置 rate、bandwidth、freq、TX VGA，`run()` 分块 `hackrf_transfer`。
- 构建：
  ```bash
  cmake -S cpp/gnss-tx -B cpp/build -DGNSS_TX_ENABLE_HACKRF=ON
  cmake --build cpp/build -j8
  ctest --test-dir cpp/build --output-on-failure
  ```
  只有找到 `libhackrf` 时才编译 sink；缺库时 CMake 给 warning，默认 UHD 构建保持正常，`--driver hackrf` 返回明确“not compiled”提示。
- `backend/app/services/sdr.py` 在无实体 HackRF 前保持 `status="planned"`，`notes` 说明条件编译驱动已提供。

---

## 4. 多 SDR 硬件能力对比表

| 特性 / 约束 | USRP B210（**现役 / active**） | HackRF One（规划） | BladeRF 2.0 micro xA4/xA9（规划） | ADALM-Pluto（规划） | LimeSDR USB / Mini（规划） | USRP X310（规划） |
|---|---|---|---|---|---|---|
| C++ `--driver` 名称 | `uhd` | `hackrf` | `bladerf` | `pluto` | `limesdr` | `uhd_x310` |
| 射频芯片 / 架构 | AD9361（直采零中频） | MAX2837 + RFFC5072 | AD9361（直采零中频） | AD9363（可软扩 AD9361） | LMS7002M | 双子板（如 UBX-160） |
| 频率范围 | 50 MHz – 6 GHz | 1 MHz – 6 GHz | 47 MHz – 6 GHz | 325 MHz – 3.8 GHz（扩展 70 MHz – 6 GHz） | 10 MHz – 3.5 GHz | 10 MHz – 6 GHz（UBX） |
| 最大采样率（TX） | 61.44 Msps | 20 Msps | 61.44 Msps | 61.44 Msps（USB2 实测 ~3–5 Msps 稳定） | 61.44 Msps（Mini ~30.72 Msps） | 200 Msps（10GbE） |
| 最大瞬时射频带宽 | 56 MHz | 20 MHz | 56 MHz | 20 MHz（扩展 56 MHz） | 60 MHz（Mini ~30–40 MHz） | 160 MHz / 通道 |
| 样点格式 / 分辨率 | `sc16`（12-bit DAC） | `sc8`（8-bit DAC） | `sc16`（12-bit DAC） | `sc16`（12-bit DAC） | `sc16`（12-bit DAC） | `sc16`（16-bit DAC） |
| TX 通道数与 LO | 2 TX，**共享 TX LO** | 1 TX（半双工），1 LO | 2 TX，**共享 TX LO** | 1 TX（Rev C/D 可开 2T2R，共享 LO） | 2 TX（Mini 为 1 TX），共享 TX LO | 2 槽位，**独立子板独立 LO** |
| 主机接口与吞吐瓶颈 | USB 3.0（5 Gbps，建议直连 xHCI） | USB 2.0（~40 MB/s 上限） | USB 3.0（5 Gbps） | USB 2.0（~3–5 Msps 无丢包上限） | USB 3.0（5 Gbps） | 双 10GbE / PCIe |
| 时钟 / MCR 约束 | 可编程 MCR（如 40 / 40.92 MHz）；内置 TCXO，支持外部 10 MHz + PPS（与 GPSDO 互斥） | 固定/有限时钟分频，普通晶振（ppm 级频偏大，需外接 10 MHz 才能稳定 PVT） | 可编程 MCR；板载 VCTCXO（支持外部 10 MHz / PPS） | 板载 40 MHz TCXO（精度有限，需外接基准或校频） | 可编程参考时钟；支持外部参考（视硬件版本） | 10 MHz / PPS / GPSDO，200 MHz 固定主时钟 + FPGA DUC |
| 硬件定时起流 / EOB | 原生 `time_spec` + `end_of_burst` + `BURST_ACK` | 无硬件 `time_spec` | 支持硬件时间戳（`tx_meta`） | 无标准高精度定时起流 | 支持硬件时间戳（Soapy/LimeSuite） | 原生 `time_spec` + 精确同步 |
| GNSS 场景适用性 | **主力平台**：覆盖 L1/L2/L5/G1/B1I/B2I/B3I 全频段 | 仅适合低采样率单频实验（8-bit 动态范围受限、晶振漂移大） | 与 B210 同为 AD9361，适合作为 B210 替代硬件 | 仅适合低速率 L1 C/A / B1I 便携测试（USB2 带宽受限） | 可支持单频段全带宽（需注意 LMS7002M 本振校准） | **双频同发平台**：可同时独立发射 L1 + L5 |

---

## 5. 关键物理与硬件约束

### 5.1 为什么单台 USRP B210 不能同时发射 L1 + L5？

GNSS 主要民用双频点之间的频率间隔远超单颗射频前端的瞬时带宽能力：

- **GPS L1 / Galileo E1 / BDS B1C**：中心频率 `1575.42 MHz`
- **GPS L5 / Galileo E5a / BDS B2a**：中心频率 `1176.45 MHz`
- **频点间隔**：`1575.42 - 1176.45 = 398.97 MHz`

单台 USRP B210 在硬件架构上有两项硬性约束：

1. **双 TX 通道共享同一 TX 本振（Shared TX LO）**：B210 的 `TX0`（`TX/RX A`）与 `TX1`（`TX/RX B`）均来自同一颗 AD9361 收发芯片，只能锁在**同一个 TX LO 中心频率**上，不支持让 `TX0` 锁定 `1575.42 MHz` 的同时让 `TX1` 锁定 `1176.45 MHz`。
2. **最大瞬时带宽 56 MHz / 最大 MCR 61.44 Msps**：即使通过复基带数字搬移试图在一个信道里同时覆盖两个频点，B210 的模拟滤波器带宽上限只有 `56 MHz`、最大采样率只有 `61.44 Msps`，远小于 `398.97 MHz` 的 L1–L5 跨度。

因此，**单台 B210 的双通道只能用于同一 ≤ 56 MHz 射频窗口内的信号组合**（例如 L1 频段内 `1575.42 MHz` 附近多星座同窗，或利用合路器在低采样率/多通道中频做有限偏置）。如果需要真正意义上的 **L1 + L5 双频同步发射**：

- **方案 A**：两台 USRP B210 共用外部 `10 MHz` 参考时钟与 `1 PPS` 触发，通过 `time_spec` 对齐发播时刻，一台发 L1、一台发 L5，射频端经功率合路器接入衰减/屏蔽链路；
- **方案 B**：采用 **USRP X310**（配备两块独立 UBX/SBX 射频子板），利用两路完全独立的 TX LO 分别发射 L1 与 L5。

### 5.2 MCR、采样率与定时精度的约束

- **避免非整数重采样误差**：GNSS 码片速率以 `1.023 MHz` 为基准（如 B1I `2.046 Mcps`、L1 C/A `1.023 Mcps`、L5 `10.23 Mcps`），而 UHD B210 默认 MCR（`16 MHz`）无法被 `4.092 Msps` 或 `20.46 Msps` 整除。当实际采样率偏离请求值超过 `0.1%` 时会产生伪距/多普勒时间尺度畸变。`gnss-tx` 在 `UhdB210Sink::configure()` 中对 `actual_rate` 与 `--rate` 做 `0.1%` 告警与 `1%` 硬截断，并配合 `--mcr 40000000` / `--mcr 40920000` 保证精确整数分频。
- **内部 TCXO 限制**：当前 B210 未安装 GPSDO（`clock_source=internal`、`ref_locked=false`），适合功能验证与短中时长 PVT 测试；定量级钟差/速度测试应接入外部 `10 MHz` 恒温参考与 `1 PPS`（注意 B210 上安装 GPSDO 后与外部 10 MHz 输入互斥）。
- **克隆硬件 FPGA 保护**：BlackSDR B210 mini 克隆设备必须使用校验通过的自定义 FPGA 镜像（MD5 `f8a3511c7a2a5d13ed07a494b49c874e`），任何驱动升级或镜像重写都会被控制面安全门禁拦截并拒绝发射。

---

## 6. 运行时动态增益与 `M6` 双 SDR 扩展契约

### 6.1 运行时在线调增益契约（`M12-1` ✅ 2026-12-03 已实现）

`box_link_cal.py` 首轮测试表明：若每次切增益档都 `stop -> start` 重启会话，UB482 从零重捕获会在 90 s 窗口内产生随机性失配，且 `80–85 dB` 已处于 C/N0 饱和平台区。`M12-1` 已按以下最小侵入契约实现不中断射频流的在线调增益：

1. **C++ `SdrSink` 扩展（已落地）**：
   - `virtual bool set_tx_gain(double gain_db)`（基类默认 `return false`，HackRF 等驱动保持 no-op）；
   - `UhdB210Sink::set_tx_gain(double)` 用 `clamp_tx_gain()` 钳位 `[0.0, 89.75]` 后调用 `usrp_->set_tx_gain(clamped, opts_.channel)`，成功时打印 `[control] set_tx_gain=<val> dB`（可被后端解析为 `gain_online`），失败打印 warning 并返回 false。
2. **控制通道隔离（已落地）**：`--control-file <path>` 由独立的 `GainControl` 监听线程每 100 ms 读取（容忍 `gain = 65.5`、大小写、CRLF），解析后只更新 `std::atomic<double>` + 代际计数；UHD 送样主循环仅在 `send()` 批次之间用原子 `poll()` 取一次新值并调用 `set_tx_gain()`，**热路径无 `stat()/open()`，无阻塞**。
3. **控制面与审计（已落地）**：`POST /api/v1/quick/gain`（`{gain, session_id?}`）校验活跃会话与归属（不匹配 409 `session_mismatch`），原子写入控制文件（`os.replace`），同步 `session["gain"]` 并追加 `logs/tx_audit.ndjson`（action `quick_gain`）；停发时删除控制文件。`/quick/status` 的 `_parse_tx_telemetry` 同时暴露 `underflows`、`source_stalls`、`tx_rate_msps`、`gain_online`。
4. **诊断行**：进度行追加 `stalls=<n> | gain=<val> dB`，便于破载与在线增益同时观测。

### 6.2 `M6` 双 B210 / 双 LO 真双频同步契约（远期）

待第二台 B210（或 X310 双子板）就位后，`M6` 阶段启用真双频同发（如 `L1 1575.42 + L5 1176.45`）：
- 两台设备共用同一外部 `10 MHz` 参考与 `1 PPS` 触发（`clock_source=external`、`time_source=external`）；
- 上电后各自 `set_time_next_pps(0.0)` 对齐系统时间零点，并发传入相同的未来 `start_time_spec`；
- 在单一共视或可拆分基带调度下独立锁定主频 LO 与副频 LO，后端通过多 Sink 会话协同启停，保证 `EOB` 同步退出。
