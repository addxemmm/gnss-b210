# 构建指南

## 1. Linux（服务器，主开发/测试）

### 1.1 依赖

```bash
sudo apt update
sudo apt install -y build-essential cmake ninja-build pkg-config \
  libuhd-dev uhd-host python3 python3-venv python3-pip \
  nodejs npm git jq
# 注意：不要运行 uhd_images_downloader（会覆盖自定义 FPGA）
```

### 1.2 后端

```bash
cd backend
python3 -m venv .venv
. .venv/bin/activate
pip install -e ".[dev]"
uvicorn app.main:app --host 127.0.0.1 --port 8080
```

### 1.3 前端

```bash
cd web
npm install
npm run dev          # 开发
npm run build        # 产物在 web/dist，由后端静态托管
```

### 1.4 Rust

```bash
cargo build --release
cargo test
```

### 1.5 C++/UHD

```bash
cmake -S cpp/gnss-tx -B cpp/build -G Ninja -DCMAKE_BUILD_TYPE=Release
cmake --build cpp/build
```

### 1.6 一键

```bash
./scripts/build.sh
./scripts/doctor.sh
```

## 2. Windows（计划，v1 不实施）

- Rust：`rustup default stable-x86_64-pc-windows-msvc`；
- VS 2022 Build Tools（C++ 工作负载）；
- CMake；
- UHD Windows 安装包（含 DLL/USB 驱动）；
- Python 3.12 + venv；
- Node 22；
- 构建顺序：`cargo build` → `cmake --build` → `npm run build` → 打包 `dist/`；
- DLL：`uhd.dll`、`libusb-1.0.dll` 等用 `dumpbin /dependents` 查；
- 注意：Windows 下 UHD USB 驱动/时序与 Linux 有差异，v1 只做计划。

## 3. 版本锁定

- Rust：`rust-toolchain.toml`；
- Python：`requirements.lock`/`uv.lock`；
- Node：`package-lock.json`；
- UHD：4.6.0（`apt-mark hold uhd-host libuhd4.6.0`）；
- FPGA：MD5 `f8a3511c7a2a5d13ed07a494b49c874e`。

## 4. 产物

```
dist/
├── backend/          # wheel/venv 或源码
├── web/dist/         # 静态文件
├── bin/gnss-sim      # Rust
├── bin/gnss-tx       # C++
├── presets/
├── cal/
├── docs/
├── VERSION
└── manifest.json
```

## 5. 测试

```bash
# 后端
cd backend && pytest

# 前端
cd web && npm test

# Rust
cargo test

# C++
ctest --test-dir cpp/build

# 硬件（手动，需衰减/假负载）
sudo GNSS_ALLOW_TX=1 ./scripts/hw_smoke.sh
```
