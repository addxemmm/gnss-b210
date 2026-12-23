# 核心技术手册与实现思维指南 (`SIGNAL_ENGINE_GUIDE.md`)

**简体中文** · [English](SIGNAL_ENGINE_GUIDE.en.md)

> 本手册沉淀了本平台从 0 到 16 个 GNSS 信号跑通真实软件/硬件接收机的核心数学原理、工程实现套路与真机排坑心法，供后续人类开发者和自动化 Agent（如 OpenCode + DeepSeek）在新增信号、修改编码或排查接收机无解问题时直接遵循。

---

## 第 1 章：总体数学与时间基准模型

### 1.1 时间尺度换算铁律
仿真引擎内部所有轨道积分与多普勒/时延计算均统一在**连续 GPS 时 (`GpsTime`)** 下进行；在打包导航电文时才转换为各系统广播时标：

| 系统 | 电文时标 | 与 GPS 时关系 | 电文周比特与翻转 |
|---|---|---|---|
| GPS / QZSS | GPST | 基准 | GPS 10-bit WN (`week % 1024`) |
| Galileo | GST | `GST_SOW = GPS_SOW`；周起算点晚 1024 周 | `gst_week = (gps_week - 1024) mod 4096` |
| BeiDou (D1/B-CNAV) | BDT | **落后 GPS 14 s**：`bdt_abs = gps_abs - 14.0`；周起算点 2006-01-01 | `bdt_gps_week = floor(bdt_abs / 604800)`；`bdt_week = (bdt_gps_week - 1356) mod 8192` |
| GLONASS | GLOT (UTC+3h) | 需扣除当前闰秒 + 加 3 小时 | 以当前 GLOT 日内秒 `tb` 与日号 `N_T` / 四年周期 `N_4` 表达 |

**关键教训**：
1. 计算 BeiDou 升交点经度修正或 D1 `toc/toe` 量化时，**必须先把时刻换算为 `bdt_sow` 再量化与模 `75_600`（`604800 / 8`）**；若直接用 GPS `toe` 会导致约 14 s 的自转偏差（固定 ~6.5 km 东向位置偏移）。
2. **多星座 `--retime` 必须按各系统独立广播 LSB 对齐（`M8-3c` 已修复）**：旧实现给整个 RINEX 一个 `target`，一旦命中 BDT 8 s 分支就有 `target.tow % 8 == 6 rem 8`，永远无法同时满足 GPS LNAV 16 s（差 2 s ≈ 7.7 km）与 Galileo 60 s（差 ≤30 s，0 PVT）。现由 `RinexNav::retimed_per_system()` 调用公共 `align_time_to_grid()` 分别对齐：GPS/QZSS 16 s（CNAV/L1C 300 s）、GAL 60 s、BDS D1 8 s @ BDT(-14 s)（B-CNAV 300 s）、GLO 900 s；旧的 `retimed_to(target)` 保留并等价于全系统统一 target。

### 1.2 伪距与卫星钟差符号铁律
本平台采用发射时刻几何距离减卫星钟超前修正：

$$\rho = r_{\text{geom}}(t_{\text{rx}}, t_{\text{tx}}) + \text{Sagnac} - c \cdot \delta t_{\text{sv}}$$

其中 $\delta t_{\text{sv}} = a_{f0} + a_{f1}\Delta t + a_{f2}\Delta t^2 + \Delta t_{\text{rel}} - T_{\text{GD}}$。
> **已验证深坑**：GPS 手机第一次 3D Fix 失败的根因是误把钟差写成加号；`+delta_t_sv` 方向相反会直接导致接收机解算收敛到完全错误位置甚至拒绝定位。**所有新增信号必须复用 `rinex::Ephemeris` 或保持与之一致的负号约定。**

### 1.3 `f64` 连续相位累加原则
载波相位与码相位**绝不允许在每 1 ms 边界重新从浮点截断时间计算或归零**。所有多普勒/时延变化必须使用 `f64` 在整个合成区间或连续分块之间平滑步进，最终混频查表前再换算为局部整数相位。

### 1.4 可选大气传播模型（`M15-1`：Klobuchar 电离层 + Saastamoinen 对流层）
为确保回归基线零风险，大气延迟默认全关（`--iono off --tropo off`）：当关闭时，`code_delay` 与 `carrier_delay` 直接取几何 `geom.delay` 且不做任何 `+0.0` 浮点运算，输出与既有基线**逐位一致**。开启后的物理耦合位于 `crates/gnss-core/src/atmo.rs` 与 `crates/gnss-synth/src/plan.rs`：

- **色散与折射约定**：
  - `code_delay = geom.delay + dt_tropo + dt_iono`（电离层延迟码群速度）
  - `carrier_delay = geom.delay + dt_tropo - dt_iono`（电离层使载波相位超前，码相分离；对流层非色散，两者同号叠加）
- **Klobuchar 电离层（`--iono klobuchar`）**：按 IS-GPS-200 §20.3.3.5.2.5 / Fig. 20-4（半周角度、`PER >= 72000`、`AMP >= 0`）计算 L1 垂直/斜路径延迟，并按 $(F_{L1} / f_{\text{carrier}})^2$ 自动缩放至 L1 / B1I / L5 / E5a 等频点；若 RINEX 导航头未含 `ION ALPHA/BETA` 或 RINEX 3 `GPSA/GPSB`（即系数全 0），自动使用标准昼间参数 `IonoParams::default_daytime()` 并通过 `effective_iono_params()` 写入 GPS LNAV SF4 Page 18 广播。
- **Saastamoinen 对流层（`--tropo saastamoinen`）**：采用海平面参考标准大气（$P_0=1013.25\text{ hPa}$、$T_0=288.15\text{ K}$、RH $70\%$）随高程衰减并使用 $1/\sin(\text{el})$（$\text{el}\in[1^\circ, 90^\circ]$）映射（海平面天顶约 $8.10\text{ ns} \approx 2.428\text{ m}$）。
- **副产物**：`truth.csv` `iono_m` / `tropo_m` 记录当前历元斜路径延迟米数；`manifest.json` 新增 `atmosphere: {iono, tropo, iono_alpha, iono_beta}`。

### 1.5 可选物理损伤模型（`M15-2`：仰角衰落、扇区遮蔽、2-Ray 多径与可控干扰）
为保持基线回归零偏差，所有损伤项默认全关，开启后的实现位于 `crates/gnss-synth/src/impairments.rs`，并通过 `plan.rs`（`MsStep::amp_scale`）、`synth.rs` 与 `crates/gnss-cli/src/main.rs` 接入：

- **仰角滚降（`--elev-cn0-model off|hemisphere`）**：`hemisphere` 按 $-8\cdot((90^\circ-\text{el})/85^\circ)^2\text{ dB}$ 随仰角平滑衰减（天顶 `0 dB`、`5°` 约 `−8 dB`）。
- **城市峡谷方位遮蔽（`--mask-sector AZ1:AZ2:MIN_ELEV`，可重复）**：支持跨越正北的回绕区间（如 `330:30:40`），对落在方位扇区且低于门限仰角的卫星按 1 ms 栅格抑制，并将各星遮蔽时长 `masked_ms` / `visible_fraction` 写入 `manifest.json` `"impairments"`。
- **2-Ray 镜面多径（`--multipath DELAY_CHIPS:ATTEN_DB:DOPP_HZ`）**：叠加延迟 `DELAY_CHIPS` 码片、衰减 $10^{-\text{ATTEN\_DB}/20}$ 及缓变附加多普勒 `DOPP_HZ` 的直/反相干分量，引起可测 DLL 相关峰畸变。
- **可控窄带 CW / 带限干扰（`--jammer cw|band:OFFSET_HZ:JSR_DB:START_S:END_S`，可重复）**：使用独立确定性 RNG（不扰动热噪声基线）在 `[START_S, END_S)` 内按相对合成信号总功率 `JSR_DB` 注入 CW 单音或宽带高斯干扰，并预先计入 AGC RMS 预算避免 `int16` 削波（`clipped_samples = 0`）。
- **逐位等价保证**：默认全部关闭时与既有基线输出 `rf.iq` SHA-256 **100% 逐字节一致**（`HEAD` 隔离实测已验；`--jammer band:0:18:45:65` 在 GNSS-SDR 90 s 离线 A/B 中将窗内 C/N0 由 `44.0` 压低至 `36.4 dB-Hz` 且出窗即刻恢复）。
- **逐星/仰角选择性多径（Wave 19 · `--multipath-sv G02,G07` 或 `elev<35`）**：经 `MsStep::mp_scale` 按目标星或仰角动态门控回波，避免全星共模被钟差吸收并在 `manifest.json` 记录 `multipath_ms`。
- **360° 城市天际线遮蔽（Wave 19 · `--horizon-profile AZ:EL,...` 或 `@FILE`）**：跨 `360°→0°` 回绕分段线性插值仰角门限，与 `--mask-sector` 叠加。
- **C² 平滑渐进位置牵引（Wave 19 · `--spoof-ramp hold_s:ramp_s:de_m:dn_m:du_m`）**：采用五次多项式 $s(u)=6u^5-15u^4+10u^3$（起止零速度/零加速度跳变）叠加 ENU 牵引位移，保持 `truth.csv` 24 列不变并写入 `manifest.json` `"spoof_ramp"`；90 s GNSS-SDR 离线实测 `--spoof-ramp 30:30:100:0:0` 平滑牵引 `+100.95 m`（RMS `1.26 m`）且全程不断锁。

---

## 第 2 章：扩频码、二级码与调制架构

### 2.1 调制方式与采样率/MCR 匹配
GNSS 码片速率基频为 $1.023\text{ Mcps}$ 的整数/有理倍，**USRP B210 的 MCR 必须按采样率整数分频**：

| 信号类型 | 码片速率 | 调制 | 推荐 `fs` | 必须匹配的 B210 MCR |
|---|---|---|---|---|
| GPS L1 C/A / QZSS L1 C/A | 1.023 Mcps | BPSK(1) | `2.5 Msps`（或 2.046/5 Msps） | `40 MHz` |
| Galileo E1 | 1.023 Mcps | BOC(1,1) / CBOC(6,1,1/11) | **`5.0 Msps` (`gal_max_sat=12`，UB482/Mi 10 通用)**；`2.5 Msps` 截断 ±2.046 MHz | `40 MHz`（CBOC 建议 `12.5+` 或 `20.46 / 40.92`） |
| GPS L2C / L1C / BDS B1C | 1.023 Mcps | BPSK(1) / TMBOC / QMBOC | `>= 2.046 Msps`（含 BOC(6,1) 须 ≥12.5） | `40.92 MHz` |
| BeiDou B1I / B2I | 2.046 Mcps | BPSK(2) | `4.092 Msps` | **`40.92 MHz`**（40 MHz 无法整除） |
| GLONASS G1 / G2 | 0.511 Mcps (FDMA) | BPSK(0.5) @ $f_0 + k\Delta f$ | `10.0 Msps`（覆盖 $k\in[-7,6]$） | `40 MHz` |
| L5 / E5a / E5b / B2a / B2b / B3I | 10.23 Mcps | BPSK(10) | `20.46 Msps` | **`40.92 MHz`** |

### 2.2 已踩深坑：BOC/CBOC 子载波与多毫秒周期
1. **E1 码周期为 4 ms（4092 chips），不是 1 ms**：`plan_channel` 按 1 ms 分段规划时，必须把当前毫秒在整个 4 ms 码周期内的偏移量累加上，否则每 1 ms 码相位跳 1023 chips，彻底无法相关。
2. **BOC/CBOC 子载波锁死在码片网格上**：子载波符号必须由连续码片相位 `chip_phase` 计算（每半片或 $1/12$ 片翻转），绝不能按毫秒时间窗口重置。
3. **热循环、并行几何与直写性能设计（`crates/gnss-synth/src/{rng.rs,synth.rs,plan.rs}`，`M14-1` 优化 2.3–2.7× 提速）**：
   - **快正态采样（`rng.rs`）**：采用 Doornik (2005) ZIGNOR Ziggurat 确定性正态采样，常路仅 1 次 `next_u64` + 乘 + 比较，消除逐样本 `f64::ln()/sqrt()/sin_cos()`；
   - **1 ms 内 `f32` NCO/累加 + 12 倍频 LUT（`synth.rs`）**：外层每毫秒 `MsStep` 保持 `f64` 精确重锚（零长时累积漂移），1 ms 内部改 `f32` 累加、整数 chip + 分数相位增量及 `[f32; 12]` 查表（`SUB_BOC11/61/CBOC/QMBOC`）消除每样本 `f64::floor()`；持久线程池复用缓冲，Unix 下按块偏移 `FileExt::write_all_at` (`pwrite`) 并行落盘（`--reuse-out` 保持 `truncate(false)` 零页分配停顿）；
   - **并行几何网格（`plan.rs`）**：`plan_channel` 先以 `plan_geometry`（`MAX_PLAN_THREADS=8`，`<1024 ms` 走串行）并行求算每毫秒 `(delay, t_tx)`，再串行生成步进与电文（与串行结果逐字节一致）；服务器 27 通道 30 s 宽带 `/dev/shm` 生成由 `26.5 s` 降至 **`11.1 s`**（`25M` 由 `31.25 s` 降至 **`13.5 s`**）。

---

## 第 3 章：导航电文编码与真机解调要点

| 信号 | 电文框架与速率 | 真机/接收机关键踩坑点（改动前必读） |
|---|---|---|
| **GPS L1 C/A** | LNAV 50 bps · 300 bit/子帧 · SF1–3 星历 + SF4/5 历书 | 1) **奇偶校验跨子帧**：下一子帧 Word1 的 `D29*/D30*` 来自上一子帧 Word10 最后两位；<br>2) `Cuc/Cus` 为 16-bit、`TGD` 在高字节；<br>3) 每 30 s 帧都必须含可解 page18/25，否则手机冷启动极慢或 `eph=0`；<br>4) **SF4/5 历书的倾角字段是 `δi = i0 - 0.30` semicircles（LSB 2⁻¹⁹，16-bit signed），不是完整 `i0`**。直接写 `i0/PI` 会 16-bit 环绕，手机虽置 `hasAlmanacData=true` 却无法用该历书算方位/仰角，只认本地缓存历书里的少数星 → 冷启动长期不 Fix（2026-11-28 修复，见 `EVIDENCE_LOG` 0.3）。 |
| **QZSS L1 C/A** | LNAV (Data ID=3) · PRN 193–202 | 1) QZO 偏心率可达 0.075，RINEX 过滤上限必须用 `0.10`（不能用 GPS 的 `0.05`）；<br>2) IODC MSB=`00` 且 **`AODO` 必须固定为 `31` (`11111`)**（误填 30 手机不解星历）；<br>3) SF4/5 需广播 SV51（历书 health）与 SV56/61（UTC/Iono）；<br>4) RINEX 中不健康记录多时，`<4` 颗健康星会自动回退到全部 QZSS 记录以保台架星座几何。 |
| **Galileo E1 / E5b** | I/NAV 250 sps · 15 nominal pages / 30 s | 1) 奇数秒开始页面发送（even/odd page pair）；<br>2) 严格遵循 15 页/30 s Word 分配表及 Word 5 ICD Table 44 健康位布局；<br>3) Word 7–10 承载历书；I/NAV `ai0` 需合理 clamp 与 GST 周翻转处理；<br>4) **2026-12-02 UB482 实测突破（`M9-3` 已满贯）**：2019 固件 `R3.00Build20655` 忽略 2019 后新 PRN（`E16/E32`）并要求 ≥5 星出 PVT，已固化 **`5.0 Msps / gal_max_sat=12 / route_hold_s=120`**；静态 `3.3 m` + 动态 `uf=0 / matched 507 / P95 2.44 m` 双 PASS（4/4 主星座闭环）；另 `plan.rs:768` 将 `E1-C` 相偏置设为 `0.0`（非 ICD `π`），**`M13-2` 实测离线 6/6 PASS 且 UB482 4 臂公共 PRN C/N0 无退化（`48.5` vs `46.9–48.1 dB-Hz`），因 160 s 单文件未见合法 GAL-only PVT PASS 且为保护 `M9-3/M12-2` 回归基线，Wave 13 仍保持 `0.0`，留待 `M6` 相干 B+C 接收机切换**。 |
| **Galileo E5a** | F/NAV 50 sps · 500 bit/10 s | 1) E5a-I 加 `CS20`、E5a-Q 导频加 `CS100`；<br>2) Page 1–4 承载星历/钟差/GST-UTC，Page 5–6 承载历书。 |
| **BeiDou B1I / B2I / B3I** | D1 50 bps + NH20 · 300 bit/6 s · 72 页历书 (36 min) | 1) `toe` 是 17-bit（LSB 8 s）**跨 SF2 与 SF3 拆分**，拼错会小 8 倍；<br>2) SF4/5 的 BCH 校验是前后半字按位交织，不能简单按奇偶位拆 `A/B`；<br>3) 基础历书页 `AmEpID` 必须写 `11b` (`3`)，否则 GNSS-SDR 不解 SV31–63 扩展历书；<br>4) **UB482 已实测验证**：`2026-11-28` 用最新 `main` 已在 UB482 上直接取得 `4.2 m` 3D Fix（`6/6 used`，`#BDSEPHEMA=6`），当前无需修改 `tgd = 0.0`。 |
| **GLONASS G1 / G2** | GNAV 100 sps (差分+meander) + 511 chip m-seq | 1) PZ-90 状态矢量 RK4 积分（含 $J_2$ 与旋转坐标系），与 RTKLIB `geph2pos` 一致；<br>2) 频率号 `k` 取自 RINEX `R` 记录；<br>3) GNAV 字 6–15 当前为零填充占位（`M13-2` 核对 ICD 5.1 确认为 `nA=0/C=0` 结构合法但语义为空占位，合规接收机忽略，已由 `gnav::tests::almanac_placeholder_strings_are_empty_and_ignored_by_icd` 回归测试锁定，Wave 13 暂不实现，待无辅助冷启动硬指标触发）。 |
| **GPS L2C / L5** | CNAV 300 bit (L5 6 s / L2C 12 s) | 1) L2C 为 CM/CL 码片级时分复用（偶 CM、奇 CL），电文仅调在 CM 上；TOW 为 6 s 步进每条 L2C CNAV +2；<br>2) L5 I5 含 NH10、Q5 含 NH20 正交。 |
| **L1C / B1C / B2a / B2b** | 新一代电文（CNAV-2 / B-CNAV1/2/3 + BCH/LDPC） | 均已完成编解码自检（含自研解码器回环测试），受限于无开源/商用接收链暂归 `SELF-CHECK ONLY`。 |

---

## 第 4 章：实时流式合成与跨分块不断锁设计

为避免生成几十 GB 的巨型单文件并支持无限时长持续模拟：

1. **分块策略与 `/dev/shm` 余量阈值**：默认按约 3 GB/段切片写入 `/dev/shm/gnss_live_<id>/`（2.5 Msps → 300 s/块；4.092 Msps → 180 s/块；10 Msps → 70 s/块；20.46 Msps → 30 s/块），`gnss-tx --follow-dir` 顺序消费。`--duration 1800 s` 仅是**防遗留进程的安全上限**，日志中的 `/ 1800.000 s` 不是计划发射时长，正常会话由 `quick/stop` 结束；900 s 长稳验证不受影响。**重要实测陷阱**：`quick.py` 要求 `/dev/shm` 剩余空间 `> (LIVE_MAX_AHEAD + 1) * chunk_bytes + 1 GB`（10 Msps 需约 `12.2 GB`），否则会回落到磁盘 `tmp/` 引发高频 underflow；启动高采样率持续流前应先保证 `/dev/shm` 足够空闲（≥12.5 GB）。回落时会显式记录 `session["stream_storage"]="disk"`（`GET /quick/status` 可直接读到 `stream_storage: shm|disk`），并在 `generate.log` 写入 `[WARN] /dev/shm free bytes insufficient; falling back to disk tmp/ (need <N> bytes)`；`run.json` 同步保存 `stream_storage`，事后可审计本轮落点，**不得再靠采样率或日志缺失来猜测**。
2. **`truth.csv` 多分块拼接（`P0-0` 已修复，`P0-0b` 加固）**：`_generate_live_chunk()` 每个 chunk 都会生成独立的 `truth.csv`；`_publish_live_truth()` 对 `index == 0` 或 `stream_dir/truth.csv` 尚不存在时直接 `os.replace()` 落盘，后续 chunk 则**跳过重复表头、仅追加 UTC 严格大于上一块末行的时间行**（`utc = duration` 在相邻块两侧都会生成，必须去重；若上一块尾部缺换行会先补 `\n`）。`manifest.json` 与 `rf.sigmf-meta` 仍按块覆盖，取最后一块。各块 `--start` 已按 `index * chunk_s` 前移，`utc / gps_tow` 绝对时标连续且唯一，`receiver_probe.py --truth` 按 UTC 匹配即可跨块对表；`elapsed_s` 仍是块内相对时间（逐块从 0 重新计数），做时间轴分析时必须用 `utc`/`gps_tow`。流式目录/运行目录名追加 3 字节随机后缀，避免同一秒内 `stop`→`start` 复用到上一轮目录。回归测试见 `backend/tests/test_quick_stream_truth.py`。
3. **固定锚点重对齐（`--retime-to <ISO8601>`）**：多块拼接时，必须以首块起始时刻为统一参考，防止跨天/跨块时重定标引起轨道和钟差微小跳变。
4. **LNAV/帧边界预热（`--warmup`）**：确保块首字节具备前导/连续奇偶状态，避免边界 1 帧丢解。
5. **零欠载连续流与 tmpfs 池复用（`M9-1b` 已闭环）**：UHD `send_frame_size` 以**字节**计（默认 `8192` B ≈ 2040 sc16；live 配合 `num_send_frames=4096`）。C++ `FollowDir` 使用专用预读线程 + 3 s 环形缓冲 + 预打开下一块 + 单一回收线程（实时发送线程只拷贝样本、绝不调 `stat()/open()`）；后端用 `posix_fallocate` 预分配 chunk 并通过 `gnss-sim --reuse-out` 原地覆写 `free/` 回收块，同时将 `gnss-tx` 绑 CPU 0–3、`gnss-sim` 绑 4–23 核，实测 `5 Msps` 与 `20.46 Msps` 均为 **`uf=0`**。
6. **非流式路线时长 0.1 s 对齐（`P0-0` 已修复）**：`mode="route"` 且 `loop=false` 时，轨迹按 10 Hz 采样，末端可能落在 `365.096 s` 这类非 0.1 s 整数倍。`_align_route_duration()` 以 `aligned = ceil(round(metadata.duration_s * 10, 6) - 1e-9) / 10` 向上对齐 `--duration`（先 round 再减 epsilon，避免 `1.4000000000000001` 被抬成 `1.5`），并通过 `trajectory.extend_hold(path, duration + 0.2)` 追加 0.2 s 静止尾段，彻底消除 `gnss-sim` 的 `trajectory ends at 365.096 s but --duration is 365.1 s` 报错；若请求时长本身更长，则保持用户时长并同样补 0.2 s 尾段。回归测试见 `backend/tests/test_quick_stream_truth.py`。
7. **`1575.42 MHz` 同频多星座合路（`M7-1`）**：`gnss-sim` / `gnss-synth` 支持单 B210 在 `1575.42 MHz` 同频合路发射 `--galileo --with-gps`（`GPS L1 + Galileo E1`）与 `--galileo --qzss --with-gps`（`GPS L1 + Galileo E1 + QZSS L1`），同时仍拒绝跨频段或不兼容组合；`synth.rs` 基于全通道功率自动归一化固定 `scale`，确保 14–20+ 通道合播零溢出削波，`rf.sigmf-meta` 记录 `GPS+Galileo` / `GPS+Galileo+QZSS`。
8. **隧道/遮挡重捕获窗口（`M8-1`，`--outage START_S:END_S`）**：`gnss-cli` 支持可重复 `--outage`，对应 `OutageWindow { start_s, end_s }` 在闭开区间 `[start_s, end_s)` 内压制所有卫星信号通道输出，同时保持 `scale` 与每毫秒热噪声底连续、以及通道相位/码相位/电文演进不断开；离开遮挡区后可直接检验接收机热重捕获能力，并记入 `manifest.json`。
9. **单 B210 宽带三星座 `B1I + GPS L1 + GAL E1`（`M8-3` / `M8-3b` / `M8-3c` / `M9-1b`，`--wideband-b1i-l1`）**：以 `1568.259 MHz` 为中心，`rf_freq=1568.259e6`，`fs>=20.46 Msps`；`Channel.baseband_offset_hz` 设为 `carrier_hz - rf_freq`（B1I `-7.161 MHz`、GPS/GAL `+7.161 MHz`）。**三项核心不变量**：①必须在 `plan_channel()` 之前生效（宽带分支调用 `replan_with_baseband_offset()`，且 `metadata_labels()` 标为 `BDS+GPS+Galileo` / `B1I+L1 C/A+E1`）；②`--retime` 必须按星座各自 LSB 独立对齐（`M8-3c` `retimed_per_system`：GPS `16 s`、GAL `60 s`、BDS D1 `8 s @ BDT`），离线 20.46 Msps 三链已 `3/3 PASS`；③28 通道（8 BDS + 8 GPS + 6×2 GAL）共享 `agc_target_rms` 使单星功率相比单系统**稀释约 4.5 dB**，**`M9-1b` 已以 `20.46 Msps / gain=89.75 dB` 实现 `uf=0` 真发闭环**（UB482 `used=23 / HDOP 0.7 / ephem GPS12+BDS11+GAL6`、Mi 10 旁路 C/N0 45.4）。后端信号名为 `Multi Wideband (BDS+GPS+GAL)`。

---

## 第 5 章：新增一个 GNSS 信号的 6 步落地清单

任何 Agent 要接入新信号（例如后续的 SBAS L1 / Galileo E6 / NavIC），严格按以下顺序修改并逐步验证：

1. **ICD 对齐与常量确认**：核对载波频率、码长/码率、二级码、调制（BPSK vs BOC/CBOC）、时标偏移（GPST/GST/BDT/GLOT）、电文速率/交织/CRC/FEC；确认是否存在可用接收机（GNSS-SDR / UB482 / Mi 10 / PocketSDR）。
2. **`crates/gnss-core` 实现（带单元测试）**：
   - 新建或扩展 `<sys>_codes.rs`（码表/PRN 生成，核对 ICD 首末至少 10–24 chips）；
   - 新建电文模块（帧编码 + 校验 + **自研解码往返单元测试**，确保位数/端序/量化缩放无误）；
   - 加入 `orbit` / `rinex` 转换与 `--retime` 逻辑（对齐该系统 `toe` LSB 步长）。
3. **`crates/gnss-synth` 接入合成管线**：
   - 补全 `SignalType`、码周期与二级码相位推进（注意非 1 ms 周期如 E1 4 ms / L2C 20 ms）；
   - 接入 `synth.rs` 混频内核、`truth.csv` 与 `rf.sigmf-meta` 字段。
4. **`crates/gnss-cli` 暴露参数**：增加 `--<signal>` 开关，拒绝不合法单系统混发（除非显式 diagnostic flag），校验 `--fs` 下限与中心频率。
5. **`backend/` 与 `web/` 适配**：在 `backend/app/services/sdr.py` / `signal_profiles` 添加推荐采样率、MCR、增益、最大星数与路由保持时长；更新前端控制台选项与参数约束提示。
6. **四级渐进验收**：
   - Level 1：`cargo test`（编码/解码/相关峰 z-score）全绿；
   - Level 2：若 GNSS-SDR 支持，增加 `presets/gnss-sdr/` 配置并在 `scripts/validate_iq.sh` 跑通静态+动态 PVT；否则明确输出 `SELF-CHECK ONLY`；
   - Level 3：若 UB482/Mi 10 支持，通过传导链路完成静态 3D Fix 验收；
   - Level 4：600–900 s 动态路线与边界切换验收，更新 `docs/tracking/status.json` 并运行 `python python/render_progress.py`。

---

## 第 6 章：真实接收机排坑与物理铁律库

1. **单台 USRP B210 共本振（Shared TX LO）**：TX0 与 TX1 来自同一 AD9361，最大带宽 56 MHz，**绝不可能同时发 `1575.42 MHz (L1)` 与 `1176.45 MHz (L5)`**（相距 398.97 MHz）。手机 L5/E5a/B2a 必须等双 SDR（双 B210 共时钟或 X310），不要浪费时间在单台 B210 上尝试 `L1+L5` 双发。
2. **Mi 10 跨星座切换必重启**：从 Galileo / GPS 切换到 BeiDou B1I 等另一系统时，手机高通/系统 GNSS 引擎常卡在旧历书/搜星状态并报 `eph=0`；**每次切换星座前必须 `adb -s e03e3272 reboot`**，并保持飞行模式 + 清 aiding。
3. **物理链路增益实测铁律**：代码/预设默认 `gain=45 dB` 仅为**近场/低功率安全基线**；在现「屏蔽箱 + ≥40 dB 衰减 + DC Block」传导链路上，2026-11-30 扫频实测 **`45–80 dB` 全部 0 观测**，UB482 与 Mi 10 均需 **`gain=85 dB`**（B1I 900 s 高速长跑推荐 **`89.75 dB`**, `bds_max_sat 10`）；过饱和阈值仅适用于无外接 40 dB 衰减的近场直连。
4. **UB482 主口与天线检测**：UB482 是双天线定向板，单天线定位与传导测试必须接在 **`ANT1`**；无源传导线使 `#ANTENNAA` 显示 `OFF,OFF,OFF,0` 属正常现象，不能仅凭 `OFF` 误判线没接，应结合 `#OBSVMA` / `$G*GSV` 与 `reset` 后搜星判定。
5. **UB482 `MASK=0` 与陈旧缓存**：2026-11-28 `COM5` 实测确认板卡未屏蔽任何系统，但 NVM 会保留上次 GPS 17 颗星历；跨星座/跨时间测试应发 `reset`（勿 `saveconfig`）。
6. **UB482 采样率、固件与高程基准边界（Galileo E1 & QZSS）**：`2.5 Msps` 会切掉 `BOC(1,1)` 两侧 ±2.046 MHz 能量，且 UB482 2019 固件忽略 2019 后新 Galileo PRN（`E16/E32`）并要求 ≥5 颗有效星才能出 PVT，故 **`Galileo E1` 默认已提升为 `5.0 Msps` + `gal_max_sat=12`**；另外 UB482 `$G*GGA` 报的是 **MSL 正高 `H`**，而 `truth.csv` 为 WGS84 椭球高 `h`，跨地域三维对表必须按 `h = H + N`（读取 GGA 第 12 字段大地水准面差距 `N`，如东京 `36.83 m`）换算后再评分。

---

## 第 7 章：自动化 Agent 改码与提交门禁

每次修改代码后，在本地与服务器分别执行以下对应门禁，**全部通过才允许标记完成或写进 `status.json`**：

```bash
# Rust 信号核心
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test

# Python 后端（Linux 服务器走 backend/.venv/bin/pytest；Windows 本地跑 python/tests）
python -m pytest python/tests -q
python python/render_progress.py --check

# Web 前端
cd web && npm test && npm run build
```
