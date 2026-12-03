# GNSS-B210 AI Agent 协作与文档同步指南 (`docs/AGENT_GUIDE.md`)

> 本文件为**入库通用规范**（跨 Antigravity、OpenCode + DeepSeek、Claude Code、Codex、Cursor 等全部 Agent 与所有克隆环境有效）。若当前工作区存在本地不入库的 [`AGENTS.md`](../AGENTS.md)，请与之配合执行；本地安全/设备细则以本地 `AGENTS.md` 和 [`handbook/HARDWARE_AND_SAFETY.md`](handbook/HARDWARE_AND_SAFETY.md) 为准。

---

## 1. 30 秒接手流程（Start-of-Session）

1. **先读规范与红线**：若存在本地 [`../AGENTS.md`](../AGENTS.md) 先读之，否则阅读本指南与 [`handbook/HARDWARE_AND_SAFETY.md`](handbook/HARDWARE_AND_SAFETY.md)。
2. **查看实时看板**：打开 [`tracking/PROGRESS_TABLE.html`](tracking/PROGRESS_TABLE.html)（或 [`tracking/PROGRESS_TABLE.md`](tracking/PROGRESS_TABLE.md)），阅读顶部 **「Next Up」** 行动卡片与 16 信号状态矩阵。
3. **认领可执行任务卡**：打开 [`tracking/BACKLOG.md`](tracking/BACKLOG.md)，按 **Next Up** 顺序认领最高优先级未完成卡片（当前为 Wave 13 `M13-1 → M13-2 → M13-3 → M13-4`，`M6` 需新硬件暂缓），严格按卡片内的**目标文件、命令、PASS 门禁与止损规则**实施。
4. **改前防踩坑**：先查 [`testing/EVIDENCE_LOG.md`](testing/EVIDENCE_LOG.md) 最近 Wave 记录与对应 `handbook/*.md` 技术手册，严禁重复已知硬件或脚本错误。

---

## 2. 强制文档补全与进度同步铁律（Done-Means-Documented & Synced）

> **核心铁律**：**代码改完、Bug 修完或实测跑完 ≠ 任务完成。**
> 每次开发、修复、重构或硬件/离线验证结束后，**必须同步补全受影响的技术手册与证据档案，并刷新 `BACKLOG.md`、`status.json` 与 `PROGRESS_TABLE.{html,md}`**。任何未完成文档同步与 `--check` 校验的交付，一律视为**未收尾**。

### 2.1 改动 → 必同步/补全文档映射表（Change-to-Doc Sync Matrix）

请根据你本轮实际触碰的代码或硬件范围，对照下表逐项补全对应文档（若本次新增了通用踩坑、参数契约或模块，必须写入对应正文，而非只写一句 commit message）：

| 本轮改动 / 测试范围 | 必须同步 / 补全的技术文档 | 必须同步的进度与追踪文件 |
|---|---|---|
| **Rust 信号引擎 / 调制 / 电文 / 轨道 / 时标 (`crates/`)** | [`handbook/SIGNAL_ENGINE_GUIDE.md`](handbook/SIGNAL_ENGINE_GUIDE.md)；若增删 crate/模块同步 [`handbook/ARCHITECTURE.md`](handbook/ARCHITECTURE.md) | `docs/tracking/status.json`（`signals`、`test_counts`）+ [`tracking/BACKLOG.md`](tracking/BACKLOG.md) |
| **C++ `SdrSink` / 新 SDR 驱动 / TX 参数 (`cpp/gnss-tx/`)** | [`handbook/SDR_ABSTRACTION.md`](handbook/SDR_ABSTRACTION.md)；若涉及新硬件能力或设备限制同步 [`handbook/HARDWARE_AND_SAFETY.md`](handbook/HARDWARE_AND_SAFETY.md) | `docs/tracking/status.json` + [`tracking/BACKLOG.md`](tracking/BACKLOG.md) |
| **后端控制面 / API / Storage v2 / 清理 / 部署 (`backend/`, `scripts/`, `deploy/`)** | [`handbook/OPS_STORAGE_API.md`](handbook/OPS_STORAGE_API.md)；若改模块边界同步 [`handbook/ARCHITECTURE.md`](handbook/ARCHITECTURE.md)；若改分块流或 `truth.csv` 契约同步 [`handbook/SIGNAL_ENGINE_GUIDE.md`](handbook/SIGNAL_ENGINE_GUIDE.md) | `docs/tracking/status.json`（`test_counts` 等）+ [`tracking/BACKLOG.md`](tracking/BACKLOG.md) |
| **Web 前端控制台路由 / 页面 / 核心交互 (`web/`)** | [`handbook/ARCHITECTURE.md`](handbook/ARCHITECTURE.md)；若改启动方式或入口说明同步 [`../README.md`](../README.md) | `docs/tracking/status.json`（`test_counts` 等）+ [`tracking/BACKLOG.md`](tracking/BACKLOG.md) |
| **验证脚本 / 探针 / 场景模板 / GNSS-SDR 预设 (`python/`, `presets/`)** | [`testing/VALIDATION_SOP.md`](testing/VALIDATION_SOP.md)；若增删预设或场景同步 [`../presets/README.md`](../presets/README.md) | `docs/tracking/status.json`（`test_counts`）+ [`tracking/BACKLOG.md`](tracking/BACKLOG.md) |
| **任意真机（Mi 10 / UB482 / B210）或离线（GNSS-SDR）实测，或新发现硬件规律/深坑** | **必写** [`testing/EVIDENCE_LOG.md`](testing/EVIDENCE_LOG.md)（日期、参数、采样率、`underflows`、水平/3D 误差、星历/`OBSVMA`、根因）；可复用硬件规律/踩坑 **必补入** [`handbook/HARDWARE_AND_SAFETY.md`](handbook/HARDWARE_AND_SAFETY.md)（及本地 `AGENTS.md` 若存在） | `docs/tracking/status.json`（`signals`、`milestones`、`next_up`、`changelog`）+ [`tracking/BACKLOG.md`](tracking/BACKLOG.md) |
| **新增、重命名或调整文档结构** | 同步 [`INDEX.md`](INDEX.md)；若影响顶层目录或入口同步 [`../README.md`](../README.md)（若工作区存在上层 `../../README.md` 亦同步） | 保持全部相对链接有效 |

### 2.2 所有任务统一必做收尾步骤（5 步闭环）

无论本轮是改代码、修文档还是跑真机验证，结束前均须完成以下 5 步：

1. **停发校验（涉及发射时必做）**：调用 `POST /api/v1/quick/stop`，并在服务器确认 `pgrep -a gnss-tx` 为空（`NO_TX`）。
2. **补全技术文档与证据**：对照 2.1 映射表更新对应 `handbook/*.md` / `testing/*.md` / `presets/README.md` / `INDEX.md`。
3. **更新任务书（`BACKLOG.md`）**：在 [`tracking/BACKLOG.md`](tracking/BACKLOG.md) 勾选已完成项、补记最新实测或实现结论，并刷新文档顶部的 **Next Up** 与阻塞项；若工作区存在本地 `AGENTS.md`，同步更新其第 2 节实时基线与当前执行顺序。
4. **刷新 SSOT 进度与 HTML/MD 看板**：更新 [`tracking/status.json`](tracking/status.json)（`updated`、`git_baseline`、`signals`、`test_counts`、`milestones`、`next_up`、`changelog`），随后执行：
   ```bash
   python python/render_progress.py && python python/render_progress.py --check
   ```
   > **严禁**手工直接修改 `PROGRESS_TABLE.html` 或 `PROGRESS_TABLE.md`（二者为 `render_progress.py` 生成物）。
5. **汇报文档同步清单**：在给用户的最终回复中，**必须明确列出「本次同步更新的文档与进度清单」**（若某类文档无需更新，也须简要说明原因，避免隐式漏更新）。

---

## 3. 交卷前 6 项强制自检门禁（Pre-Finish Self-Check）

在宣布任务完成或提交收尾前，逐项核对：

- [ ] **射频安全 (`NO_TX`)**：若启动过任何发射，已停发且确认 `pgrep -a gnss-tx` 无残留进程。
- [ ] **自动化门禁全绿**：按改动层跑通对应测试：
  - Rust：`cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test`
  - 后端 Python：服务器运行 `backend/.venv/bin/pytest -q`（本地 Windows 可跑 `pytest` 纯单元子集）
  - 探针与进度渲染：`python -m pytest python/tests -q && python python/render_progress.py --check`
  - 前端：`cd web && npm test && npm run build`
- [ ] **技术文档已补全**：已按 2.1 映射表同步对应 `docs/handbook/*`、`docs/testing/*`、`presets/README.md`、`docs/INDEX.md`。
- [ ] **进度看板已刷新**：`docs/tracking/BACKLOG.md`、`docs/tracking/status.json` 已更新，且 `python python/render_progress.py --check` 返回 `OK`。
- [ ] **换行与仓库卫生**：**仅将本轮修改过的文件**保持 LF (`\n`) 换行（严禁全仓 `rglob` 改动无关文件）；`git status -s` 确认无 `AGENTS.md`、`out/`、`logs/`、`*.iq` 或密钥/Token 混入。
- [ ] **规范提交与推送**：仅在 `main` 分支按 Conventional Commits（`feat(...)` / `fix(...)` / `docs(...)` / `test(...)`）提交；若当前环境具备远端权限，同时推送 `origin main` 与 `deploy main`（无权限则如实说明，严禁 `reset --hard` 或 force push）。

---

## 4. 核心安全红线与止损规则

1. **BlackSDR B210 mini FPGA 绝对保护**：`/usr/share/uhd/images/usrp_b210_fpga.bin` 的 MD5 **必须始终为 `f8a3511c7a2a5d13ed07a494b49c874e`**。**严禁**执行 `uhd_images_downloader`、`apt upgrade uhd-host` 或覆写该镜像。
2. **禁止无确认真实发射与无衰减环回**：默认 `--dry-run`；真发仅允许在用户明确授权、屏蔽箱或 ≥40 dB 传导衰减链 + DC Block 条件下进行（`serial=2548123`、`type=b200`）；严禁将约 `+20 dBm` 的 B210 TX 无衰减直连 RX。
3. **UB482 配置保护**：**严禁执行 `freset`、随意执行 `saveconfig` 或执行 `CONFIG SIGNALGROUP`**（`CONFIG SIGNALGROUP` 为 Nebulas-IV 指令，在 UB482 上不可回滚）。
4. **时标与坐标统一**：核心层内部统一使用 **WGS84 / ECEF** 与连续 **GPS 时标**（BDT 落后 GPS 14 s，换算 `toc`/`toe` 先转 BDT）；GCJ-02 与本地时区仅允许在前端显示层转换。
5. **单步专注与 2 次失败止损**：一次聚焦一张任务卡，不擅自重构无关模块；同一问题连续修正 2 次仍失败或发现设计假设不成立时，**立即停止、保存现场日志并向用户报告**。
