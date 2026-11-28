# 自研 GNSS 工具：技术栈、构建与部署方案

- 版本：v1.0
- 日期：2026-11-20
- 前提：个人开发、个人使用、不商用；只参考 SignalSim/gps-sdr-sim 的设计，代码全部自己实现
- 目标硬件：USRP B210（Windows 为主，Linux 用于验证）

---

## 0. 先回答授权问题

你的用法是：

- 自己开发、自己用；
- 不商用、不分发；
- 只参考设计，代码自己写。

**这种用法不需要商业授权。** 需要注意的只有两点：

1. **不要复制源码/常量表/注释/命名**，只参考架构、公式、ICD、论文；
2. **不要把对方的代码或二进制再分发**（包括上传 GitHub、发给同事）。

做到这两点，就是 clean-room，没有授权问题。

---

## 1. 技术栈结论（推荐）

| 层 | 选型 | 理由 |
|---|---|---|
| 核心引擎（轨道/电文/合成） | **Rust（stable, MSVC toolchain）** | 内存安全、Cargo 依赖/测试/基准成熟、SIMD 可用、长期维护成本低 |
| B210 发射层 | **C++17 + UHD（独立进程）** | UHD 官方 API 对 timed/PPS/多设备支持最好；C++ 与 UHD 同源，避免 FFI/ABI 坑 |
| 场景/验证/分析 | **Python 3.12 + uv** | 快速迭代、numpy/scipy/matplotlib、RINEX/报告 |
| 构建编排 | **Cargo + CMake + just + uv** | 各管各的，跨 Windows/Linux |
| CI | **GitHub Actions（Windows + Ubuntu 矩阵）** | 自动跑 fmt/clippy/test/cmake/pytest，硬件测试本地手动 |
| 打包 | **便携目录 zip + manifest.json** | 个人工具不需要安装器；需要时再加 Inno Setup/WiX |
| 版本锁定 | `rust-toolchain.toml` + `Cargo.lock` + `uv.lock` + 固定 UHD 版本 | 可复现 |

### 1.1 三个可执行文件

```
gnss-sim      (Rust)    场景 → IQ16 + truth.csv + SigMF + manifest
gnss-tx       (C++17)   IQ/SigMF → B210（UHD timed/PPS）
gnss-verify   (Python)  IQ/truth → 相关/PSD/PVT 报告
```

**为什么拆成三个进程，而不是一个二进制：**

- `gnss-tx` 用 C++/UHD，`gnss-sim` 用 Rust；拆开后**不需要 Rust↔C++ FFI**，避免 MSVC/MinGW ABI、异常、内存管理问题；
- 发射进程崩溃不会带走生成进程；可以单独重启；
- 构建链简单：Rust 用 Cargo，C++ 用 CMake，互不干扰；
- 未来要实时流，只需把 `gnss-sim` 的输出从文件换成共享内存/TCP，`gnss-tx` 不变。

### 1.2 数据流

```
scene.json
   │ gnss-sim (Rust)
   ▼
out/
  ├─ rf.iq            (IQ16, ci16_le)
  ├─ rf.sigmf-meta    (采样率/中心频率/week/tow)
  ├─ truth.csv        (位置/速度/伪距/多普勒/CN0)
  ├─ obs.rnx          (可选)
  └─ manifest.json    (SHA-256/版本/校准ID)
   │ gnss-tx (C++/UHD)
   ▼
B210 → 衰减器 → 手机/接收机
   │
   ▼
gnss-verify (Python) → report.pdf
```

---

### 1.3 为什么是 Rust（对比 C++/Python）

先说结论：**Rust 的优势不在"更快"，而在"更容易把复杂的 DSP 状态写对、测全、长期维护"；性能与 C++ 同级；GNSS 基带生态足够；UHD 用 C++ 独立进程避开短板。**

| 维度 | Rust | C++ | Python |
|---|---|---|---|
| 内存安全 | 编译期保证（无 GC） | 靠 discipline/RAII/sanitizer | 安全但慢 |
| 数据竞争 | 编译期 `Send/Sync` 检查 | 靠 discipline/TSan | GIL，多进程 |
| 性能 | 与 C++ 同级（LLVM） | 同级，极致优化更灵活 | 慢 10–100× |
| SIMD | `wide`（稳定）、`std::simd`（nightly） | intrinsics/ISPC/Eigen 更成熟 | numpy 向量化 |
| DSP 生态 | 中等（rustfft 等） | 最成熟（FFTW/Volk/GNU Radio/IPP） | numpy/scipy |
| 构建/依赖 | Cargo 一体化 | CMake+vcpkg/Conan，较繁琐 | pip/uv 简单 |
| 测试 | 内置 test/proptest/criterion | GoogleTest/Catch2 | pytest |
| 硬件/UHD | 绑定不成熟，需 C++ shim | 原生 | 绑定一般 |
| 学习曲线 | 较陡（所有权/借用） | 中–高 | 低 |
| 长期维护 | 编译器强制重构安全 | 靠规范/评审 | 动态类型，重构风险 |
| 跨平台部署 | 单一 toolchain，静态二进制 | 平台差异大 | 需解释器/打包 |

**对 GNSS 模拟这个具体项目：**

1. **正确性是第一位的**：电文/FEC/码相位/载波相位一旦错一位，接收机就不定位。Rust 的 enum/pattern matching 能强制处理所有信号变体，`Result` 让错误路径显式，测试体系让 bit-exact 回归容易。
2. **多卫星并行是天然需求**：`rayon` + `Send/Sync` 让"每颗星一个任务、最后归并"几乎不会写出数据竞争；C++ 需要自己保证。
3. **长时运行/大缓冲**：NCO、码相位、导航比特状态多，Rust 的借用检查能消除 use-after-free/越界；C++ 的 DSP 代码里这类 bug 很常见。
4. **离线优先**：v1 生成 IQ 文件，对实时性要求低；Rust 的性能足够。未来实时 61.44 Msps 可以把热循环换成 C++/CUDA，Rust 继续做编排。
5. **Windows 开发体验**：Cargo 比 CMake+vcpkg+Boost+FFTW 省心得多；UHD 用 C++ 独立进程，不碰 Rust 的 UHD 绑定。

**Rust 的代价（要诚实）：**

- 学习曲线：所有权/借用/生命周期，前期开发速度慢于 Python/C++；
- DSP 生态：FFTW/Volk/GNU Radio 这类成熟库在 Rust 侧没有完全对等物，但 GNSS 基带主要自己写循环，影响有限；
- SIMD：`std::simd` 还不稳定，极致优化可能要 `unsafe`/intrinsics；
- 编译时间：LTO/单态化会让 release 构建变慢；
- 社区：GNSS/DSP 的 Rust 社区比 C++ 小，遇到问题资料少。

**什么时候不要选 Rust：**

- 你已经是 C++ 专家，且希望 in-process 调 UHD/FFTW/Volk；
- 你要最快出原型，不介意后期重构；
- 团队/协作方都是 C++，维护一致性优先；
- 你需要大量现成 DSP/GPU 库，且不想自己写。

**一句话**：**如果你愿意投入学习成本，Rust 是这个项目"长期正确"的选择；如果你更熟 C++，全 C++ 也完全可行——真正决定成败的是三层架构（生成/发射/验证）和数据契约，而不是语言。**

---

## 2. 为什么不选其他方案

| 方案 | 问题 |
|---|---|
| 纯 Python 做合成 | 61.44 Msps 太慢；20 Msps 也吃力；GIL/循环开销大 |
| 纯 C++ 做全部 | 可行，但构建/依赖/内存安全/测试成本高；Rust 更适合长期自研 |
| 纯 Rust 直接调 UHD | Rust 的 UHD 绑定不成熟；timed/PPS/多设备 API 容易踩坑；C++ shim 更稳 |
| GNU Radio 做主链 | 61.44 Msps/定时/多设备/低抖动不如直接 UHD；适合快速验证，不适合产品 |
| WSL2 + USB 直通跑 B210 | `usbipd` 可用但实时性/稳定性差；硬件测试用原生 Windows 或原生 Linux |
| 一开始就上 GPU | 离线优先阶段不需要；先保证信号正确，再谈实时 |

---

## 3. 仓库结构

```
gnss-b210/
├── Cargo.toml                 # Rust workspace
├── rust-toolchain.toml        # 固定 Rust 版本
├── Cargo.lock
├── justfile                   # 顶层构建编排
├── crates/
│   ├── gnss-core/             # 时间、坐标、轨道、Sagnac、电离层/对流层
│   ├── gnss-nav/              # 电文编码/解码 + FEC
│   ├── gnss-synth/            # per-ms 插值 + NCO + BOC + 量化
│   ├── gnss-truth/            # truth.csv / obs.rnx
│   └── gnss-cli/              # gnss-sim 主程序
├── cpp/
│   └── gnss-tx/
│       ├── CMakeLists.txt
│       ├── src/main.cpp
│       └── src/uhd_sink.cpp
├── python/
│   ├── pyproject.toml         # uv 管理
│   ├── uv.lock
│   ├── scenario/              # scene.json schema/校验
│   ├── verify/                # 相关/PSD/PVT 报告
│   └── cal/                   # 功率/时延/相位校准脚本
├── presets/                   # 场景模板
├── cal/                       # 校准结果（JSON）
├── tests/                     # 黄金向量/回归
├── packaging/
│   ├── package.ps1            # Windows 便携包
│   ├── package.sh             # Linux 便携包
│   └── windows/gnss-sim.iss   # 可选 Inno Setup
├── docker/
│   └── Dockerfile             # Linux 构建/验证（无硬件）
├── docs/
│   ├── BUILD.md
│   ├── SCENE_SCHEMA.md
│   └── SIGMF_EXT.md
└── .github/workflows/ci.yml
```

---

## 4. 依赖与版本锁定

### 4.1 Rust crates（建议）

| crate | 用途 |
|---|---|
| `serde` + `serde_json` | 场景/元数据 |
| `clap` | CLI |
| `anyhow` / `thiserror` | 错误 |
| `rayon` | 多线程 |
| `wide` | SIMD（稳定版可用的 f32x4/f32x8） |
| `tracing` + `tracing-subscriber` | 日志 |
| `time` 或 `chrono` | 时间 |
| `byteorder` | 二进制读写 |
| `crc` | CRC/校验 |
| `sha2` | manifest |
| `proptest`（dev） | 属性测试 |
| `criterion`（dev） | 基准 |

### 4.2 C++

- UHD（与 B210 固件/FPGA 匹配的版本）；
- CMake ≥ 3.20；
- MSVC 2022（Windows）/ GCC 11+（Linux）；
- 可选 `fmt`（日志）。

### 4.3 Python

- Python 3.12；
- `uv`（依赖/锁文件/虚拟环境）；
- `numpy`, `scipy`, `matplotlib`, `pytest`, `ruff`, `pydantic`（schema 校验）。

### 4.4 版本锁定

- `rust-toolchain.toml`：固定 stable 版本；
- `Cargo.lock` 提交；
- `uv.lock` 提交；
- `docs/BUILD.md` 记录 UHD 版本、B210 FPGA/firmware 版本；
- `manifest.json` 记录 git SHA、rustc、UHD、编译选项、校准 ID。

---

## 5. Windows 构建链（主开发环境）

### 5.1 安装

```powershell
winget install Rustlang.Rustup
winget install Kitware.CMake
winget install Microsoft.VisualStudio.2022.BuildTools
winget install Python.Python.3.12
```

- Rust 使用 **MSVC toolchain**（不要用 GNU）：`rustup default stable-x86_64-pc-windows-msvc`；
- VS Build Tools 勾选 "Desktop development with C++"（MSVC + Windows SDK）；
- UHD：安装 Ettus 官方 Windows 安装包（含 UHD DLL、头文件、USB 驱动）；
- 设备管理器确认 B210 无黄色感叹号；必要时按 Ettus 文档装 USB 驱动。

### 5.2 环境变量

```powershell
$env:UHD_ROOT = "C:\Program Files\Ettus Research\UHD"
$env:Path += ";$env:UHD_ROOT\bin;$env:UHD_ROOT\lib"
```

### 5.3 构建

```powershell
# Rust
cargo build --release

# C++ / UHD
cmake -S cpp/gnss-tx -B build/tx -G "Visual Studio 17 2022" -A x64 `
      -DUHD_ROOT="$env:UHD_ROOT"
cmake --build build/tx --config Release

# Python
cd python
uv sync
```

### 5.4 DLL 部署

`gnss-tx.exe` 依赖：

- `uhd.dll`
- `libusb-1.0.dll`（UHD 自带）
- 可能的 Boost DLL（取决于 UHD 构建方式）

用 `dumpbin /dependents build\tx\Release\gnss-tx.exe` 查缺，把 DLL 拷到 `dist\` 同目录。

### 5.5 常见坑

| 问题 | 解决 |
|---|---|
| Rust 用 GNU toolchain，链接 UHD MSVC 库失败 | 切到 `stable-x86_64-pc-windows-msvc` |
| `uhd_find_devices` 找不到 B210 | 装 USB 驱动；换 USB3 口；不要用 Hub |
| `UHD_ERROR_USB` | 换线/换口；确认供电（B210 需外部电源） |
| CMake 找不到 UHD | 设 `UHD_ROOT` 或 `-DUHD_DIR=...` |
| 运行时缺 DLL | `dumpbin /dependents` + 拷 DLL |

---

## 6. Linux 构建链（验证环境）

```bash
sudo apt update
sudo apt install build-essential cmake ninja-build libuhd-dev uhd-host \
                 python3 python3-venv python3-pip
sudo uhd_images_downloader
```

```bash
cargo build --release
cmake -S cpp/gnss-tx -B build/tx -G Ninja -DCMAKE_BUILD_TYPE=Release
cmake --build build/tx
```

- GNSS-SDR/RTKLIB 建议源码编译或 apt（视发行版）；
- B210 udev 规则：`/lib/udev/rules.d/` 里 UHD 自带；把用户加入 `plugdev`；
- 硬件测试用原生 Linux，不要用 WSL2 USB 直通做实时。

---

## 7. 顶层构建编排（justfile）

```make
# justfile
set shell := ["powershell.exe", "-NoProfile", "-Command"]

build:
    cargo build --release
    cmake -S cpp/gnss-tx -B build/tx -G "Visual Studio 17 2022" -A x64
    cmake --build build/tx --config Release

test:
    cargo test
    cargo clippy -- -D warnings
    cd python && uv run pytest

fmt:
    cargo fmt --all
    cd python && uv run ruff format .

dist: build
    pwsh -File packaging/package.ps1

clean:
    cargo clean
    Remove-Item -Recurse -Force build -ErrorAction SilentlyContinue
```

Linux 用 `just` 的 bash 版本或 `make`；也可以只用 `cargo-make`（跨平台）。

---

## 8. CI（GitHub Actions）

```yaml
name: ci
on: [push, pull_request]
jobs:
  build:
    strategy:
      matrix:
        os: [windows-latest, ubuntu-22.04]
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with:
          components: rustfmt, clippy
      - run: cargo fmt --all -- --check
      - run: cargo clippy --all-targets -- -D warnings
      - run: cargo test
      - run: cargo build --release
      # Linux: apt install libuhd-dev; Windows: 下载 UHD 安装包
      - run: cmake -S cpp/gnss-tx -B build/tx -DCMAKE_BUILD_TYPE=Release
      - run: cmake --build build/tx --config Release
      - uses: actions/setup-python@v5
        with: { python-version: "3.12" }
      - run: pip install uv && uv sync --directory python
      - run: uv run --directory python pytest
```

**硬件测试不进 CI**：B210 在本地/专用机跑，脚本化但手动触发。

---

## 9. 打包与部署

### 9.1 便携包（推荐）

```
dist/gnss-b210-win64/
├── gnss-sim.exe
├── gnss-tx.exe
├── uhd.dll
├── libusb-1.0.dll
├── presets/
├── cal/
├── docs/
├── LICENSES/
├── VERSION
└── manifest.json
```

- `package.ps1`：`cargo build --release` + `cmake --build` + 拷 DLL + 拷 presets/cal/docs + 生成 manifest + zip；
- 不需要安装器；双击 `gnss-sim.exe` 即可；
- 需要时再加 Inno Setup（Windows）或 `.deb`/AppImage（Linux）。

### 9.2 manifest.json

```json
{
  "version": "0.1.0",
  "git_sha": "abc1234",
  "build_date": "2026-11-20T10:00:00Z",
  "rustc": "1.xx.x",
  "uhd": "4.x.y",
  "b210_fpga": "...",
  "target": "x86_64-pc-windows-msvc",
  "calibration_id": "b210_sn1234_20261120"
}
```

### 9.3 可选：Docker（只做无硬件部分）

```dockerfile
FROM ubuntu:22.04
RUN apt update && apt install -y build-essential cmake libuhd-dev python3 python3-venv
# 只用于生成/验证；B210 需要 --device /dev/bus/usb + udev
```

- 适合 CI/离线生成/验证；
- 不适合 Windows 主机上的 B210 实时发射。

---

## 10. 测试、调试、性能

### 10.1 测试层次

| 层 | 工具 | 内容 |
|---|---|---|
| 单元 | `cargo test` | PRN/电文/轨道/时间 |
| 属性 | `proptest` | 编码→解码往返、边界 |
| 黄金 | 固定输入 → SHA-256 | IQ/truth 回归 |
| 集成 | Python/pytest | 场景→IQ→解析 |
| 硬件 | PowerShell/bash | UHD 发现、回环、功率表 |
| 接收机 | GNSS-SDR/手机 | 捕获/跟踪/PVT |

### 10.2 调试

- `tracing` 结构化日志；`--log-level`；
- `manifest.json` 记录构建信息；
- IQ dump + Python 分析；
- UHD 日志：`UHD_LOG_LEVEL=debug`；
- 失败时保留 `scene.json`/`cal`/`manifest`，便于复现。

### 10.3 性能

- `[profile.release] lto = "fat"`, `codegen-units = 1`；
- `target-cpu=native` 可选（会牺牲可移植性，文档注明）；
- `rayon` 按卫星并行；
- `wide` SIMD；
- `criterion` 基准；
- 61.44 Msps 先离线，实时/GPU 后置。

---

## 11. 技术路径（构建链里程碑，不排工期）

| 里程碑 | 目标 | 验收 |
|---|---|---|
| M0 | 空仓库能 build | `cargo build` + `cmake --build` + `pytest` 都过 |
| M1 | `uhd_find_devices`/`probe` | B210 被识别，能读序列号/时钟源 |
| M2 | `gnss-tx` 回放 10 s IQ | 频谱/手机看到信号；无 underflow |
| M3 | `gnss-sim` 生成 L1 C/A + truth | IQ 可解析，truth 与手机粗吻合 |
| M4 | `gnss-verify` 出报告 | 相关峰/PSD/CN0/PVT |
| M5 | 便携包 + manifest | 换机器可复现 |

---

## 12. 第一批文件清单（从零开始）

1. `Cargo.toml`（workspace）
2. `rust-toolchain.toml`
3. `crates/gnss-core/src/lib.rs`
4. `crates/gnss-cli/src/main.rs`
5. `cpp/gnss-tx/CMakeLists.txt`
6. `cpp/gnss-tx/src/main.cpp`
7. `python/pyproject.toml`
8. `python/scenario/schema.py`
9. `justfile`
10. `docs/BUILD.md`
11. `.github/workflows/ci.yml`
12. `packaging/package.ps1`

---

## 13. 一句话总结

**Rust 做核心、C++/UHD 做发射、Python 做场景与验证；三个进程、三套构建、一个便携包。** 这样既避开 FFI/ABI 坑，又能让每一层独立测试、独立替换；B210 的 timed/PPS 交给最成熟的 UHD C++ API，信号正确性交给 Rust 的测试体系。
