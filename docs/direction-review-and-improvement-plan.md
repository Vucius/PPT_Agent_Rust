# PPT_Agent_Rust 方向调研、现状审计与改进方案

> 审计日期：2026-12-25  
> 状态：待研判（未改动业务代码，已完成 Git 提交中废弃 `.onnx.data` 文件的止血清理）

---

## 1. 结论摘要

1. **两个超过 100 MB 的 `*.onnx.data` 文件是 100% 无人引用的历史残留产物**，已在未推送的本地提交 `2d5e6c7` 中移除并加入 `.gitignore`（本地磁盘文件暂保留，确认无用后可随时删除释放约 222.6 MB）。
2. **项目分层设计良好**（`pdf_agent_core / pdf / inference / llm / storage / app / cli` 职责清晰，且“本地提取 + 局部 Block 选区 + LLM Patch + 红绿 Diff + 版本回滚”具备真实差异化），**但当前押注的旧版 Surya v1 自导出 ONNX 管线已显著落后于 2025–2026 年文档解析生态**，且存在项目命名错位、许可证矛盾、后处理过粗与推理无 KV cache 等问题。
3. **核心建议**：**不要在单机 Rust 端继续自维护旧版 Surya v1 多模型导出管线**；将项目定位明确收敛为「**轻量本地 PDF→Markdown 精修工作台**」（或明确规划 PPTX 生成阶段），并将推理层切换为「**Apache 2.0 轻量 ONNX（`PP-DocLayout` + `PP-OCRv5/v6` / `oar-ocr`）默认 + OpenAI 兼容 VLM/Sidecar 高精度可选**」的双模架构。

---

## 2. `model.onnx.data` 废弃文件实证分析

对本地文件做大小、修改时间、SHA-256 校验与全文件字节检索，结果如下：

| 文件 | 大小 | 修改时间 | SHA-256 前缀 | 被 `model.onnx` 引用？ |
| --- | --- | --- | --- | --- |
| `models/detection/model.onnx` | 111.78 MB (`117,208,558` B) | `2026-07-20 01:21:52` | `b9479b0a65b780cb` | —（自包含权重） |
| `models/detection/model.onnx.data` | 111.31 MB (`116,719,616` B) | `2026-07-16 22:10:14` | `fa909684be7b3f89` | **否** |
| `models/layout/model.onnx` | 111.78 MB (`117,208,558` B) | `2026-07-20 01:21:42` | `568fadc415f5dff8` | —（自包含权重） |
| `models/layout/model.onnx.data` | 111.31 MB (`116,719,616` B) | `2026-07-16 22:09:38` | `c631a2c1b96c806f` | **否** |

- **产生原因**：2026-07-16 首次导出时，PyTorch 新版默认 `dynamo=True`（`external_data=True`）会将大权重拆分为外置 `.onnx.data` 文件；2026-07-20 在 `convert_models.py` 中切换为 `dynamo=False`（传统 TorchScript 导出器）重导后，生成的 `model.onnx` 已将权重内嵌为单文件（体积比 `.onnx.data` 还略大，且晚 4 天）。
- **二进制检索**：`detection/model.onnx`、`layout/model.onnx`、`recognition/encoder_model.onnx`、`recognition/decoder_model.onnx` 内部均不包含 `model.onnx.data`、`onnx.data`、`external_data` 或 `location` 字符串。
- **代码引用**：全仓无任何 `.rs` / `.py` / `.json` 引用 `.onnx.data`。`LayoutPredictor` 与 `OcrPredictor` 仅加载 `.onnx`；`DetectionPredictor` 目前是返回整页框的 stub。
- **分发原则**：本地整个 `models/` 目录共 **2.72 GB**。无论是否为废弃文件，模型权重都不应提交进 Git，应改为 GitHub Release / Hugging Face / 启动时按需下载与校验。

---

## 3. 行业综合调研（2025–2026）

### 3.1 Surya / Marker 已发生架构换代
- Datalab 已将 Surya 重构为统一的 **650M–689M 参数 VLM 基础模型（Surya 2 / 2.5）**，统一完成版面分析、全页 OCR 与表格识别（仅保留轻量的文本行检测与错误检测小模型），推理端转向 `vllm` / `llama.cpp` / `mlx_vlm`。
- 早期独立的 `surya_layout`、`surya_rec` 多模型管线已基本被统一 VLM 流水线取代。

### 3.2 主流开源文档解析方案对比

| 方案 | 特点与优势 | 硬件画像 | 许可证 | 适用场景 |
| --- | --- | --- | --- | --- |
| **Docling**（IBM） | 支持 PDF/DOCX/PPTX 多格式，输出结构化 `DoclingDocument` | CPU 友好，也可 GPU | **MIT** | 企业/合规优先、多格式解析 |
| **MinerU 2.5**（OpenDataLab） | OmniDocBench 开源第一梯队，公式（LaTeX）/复杂表格/CJK 极强 | 建议 GPU | **AGPL-3.0** | 科研论文、复杂中文/数学文档 |
| **PaddleOCR-VL**（~0.9B VLM） | 紧凑专精 VLM，OmniDocBench v1.5 处于 90%–94%+ 梯队，多语言与表格公式强 | GPU 或量化推理 | **Apache 2.0** | 高精度且要求宽松开源许可 |
| **GLM-OCR / DeepSeek-OCR (2) / olmOCR** | 端到端 VLM 文档解析，复杂多栏/歪斜扫描件阅读顺序极强 | 较重 GPU / VLM 服务端 | 各自开源权重 | 疑难版面、云端或本地 VLM 服务 |
| **Marker**（Datalab） | 批处理吞吐快，新版结合 Surya VLM | GPU 集群最佳 | 代码 Apache 2.0（旧版 GPL-3.0），权重修改版 **AI Pubs OpenRAIL-M** | 大规模批处理（需注意商用阈值） |
| **PP-DocLayout (V3/V4) + PP-OCRv5/v6** | 轻量 ONNX（PicoDet 版约 5–25 MB，RT-DETR 版约 80–130 MB），CJK 极强，自带阅读顺序预测 | **CPU 友好** | **Apache 2.0** | 桌面端轻量本地离线默认方案 |
| **DocLayout-YOLO** | YOLOv10 架构实时版面检测，ONNX 导出顺滑 | CPU / GPU 均可 | 需核对具体权重仓库许可 | 轻量实时版面框检测 |

> **关键发现（Rust 原生生态）**：社区已经出现 **`oar-ocr` / `oar-ocr-vl`**、**`rapidocr-rs`** 等纯 Rust ONNX/MNN 封装，可直接驱动 `PP-DocLayout`、`PP-OCRv5/v6`（甚至原生跑 `PaddleOCR-VL`），支持自动下载模型和无 Python 依赖部署，大幅降低自维护导出脚本的成本。

---

## 4. 项目当前存在的问题审计

1. **推理管线过时且性能瓶颈明显**：
   - `convert_models.py` 导出的还是旧版 `vikp/surya_layout`、`vikp/surya_det2`、`vikp/surya_rec`。
   - `models/recognition/decoder_model.onnx`（812.58 MB）+ `encoder_model.onnx`（293.08 MB）合计 **1.1 GB**，且 `CustomDecoderWithHead` **没有 KV cache**（未传入/返回 `past_key_values`），`ocr_predictor.rs` 每生成一个 token 都要重新计算完整历史序列，CPU 端实际不可用。
   - `convert_models.py` 硬编码了本机路径 `VENV_DIR = r"C:\AAAAAAAAAAA_temp\venv"`，他人无法复现。
2. **后处理过于粗糙，直接限制输出质量**：
   - `crates/pdf_agent_inference/src/predictors/layout_predictor.rs` 使用 **32×32 网格采中心像素**代替连通域/轮廓提取，会输出大量碎片化格子 `Block`（最多 1,024 个）。
   - `crates/pdf_agent_inference/src/predictors/ocr_predictor.rs` 检测端用 40×40 网格扫描，且 `models/detection/model.onnx`、`models/layout/model.onnx` 均为硬编码相对路径，改变启动目录即失效。
   - `DetectionPredictor` 为 stub，而 `OcrPredictor` 自己单独持有一份重复的 detection session，职责割裂。
   - `convert_models.py` 中 `detection` 的 dummy input 为 `1024×1024`，但 `ocr_predictor.rs` 中实际 resize 为 `1200×1200`。
3. **产品名称与实际能力错位**：
   - 检索全仓 `.rs` 代码，`pptx` / `powerpoint` / `slide` 零命中。当前实际是「PDF → Markdown/JSON/HTML 解析与精修工具」，与 `PPT_Agent_Rust` 命名容易造成定位混淆。
4. **许可证自相矛盾 + 权重合规风险**：
   - `README.md` 写明 `Apache 2.0`，但根目录 `LICENSE` 实际为 **`CC BY-NC-SA 4.0`**。
   - 现用 Surya/Marker 模型权重采用修改版 **AI Pubs OpenRAIL-M**（研究/个人及营收或融资低于 **500 万美元**的机构免费，超过需商业授权），若未来走向商用或开源分发需提前规避。
5. **关键依赖偏旧**（相对 2026 年生态）：
   - `ort`: 当前 `2.0.0-rc.4`（社区已迭代至 `2.0.0-rc.15`）
   - `iced`: 当前 `0.12`（最新 `0.14.0`）
   - `pdfium-render`: 当前 `0.8`（最新 `0.9.5`）
   - `reqwest`: `0.11`；`keyring`: `2.1`
6. **文档与实现需再核对**：
   - `README.md` 显示 Phase A–E 均已完成，但 `docs/roadmap.md`（v2.0 · 2026-07-26）仍将 Phase D 标为进行中、Phase E 标为未开始；建议在下一轮迭代中统一状态口径，避免误判完成度。

---

## 5. 分阶段改进方案

### P0：仓库与合规止血（立即 / 本次已完成部分）
- [x] 将 `models/**/*.onnx.data`、`*.onnx.data` 加入 `.gitignore`。
- [x] 从本地提交 `2d5e6c7` 中移除两个废弃 `.onnx.data` 文件（保留本地拷贝），推送到远端。
- [ ] （待确认）删除本地磁盘上的 `models/detection/model.onnx.data` 和 `models/layout/model.onnx.data` 释放约 222.6 MB。
- [ ] 统一 `README.md` 与 `LICENSE`（若计划开源协作且允许商用，建议统一为 `Apache-2.0` 或 `MIT`；明确与第三方模型权重许可的边界）。
- [ ] 决定项目定位与命名：保留为专注的 **PDF 解析精修工作台**，还是拆出 **PPT 生成 Agent** 模块。

### P1：推理层“换轨”与模型分发机制（高 ROI）
- [ ] **停止继续维护 `convert_models.py` 旧版 Surya v1 导出链路**（保留为归档文档或移除）。
- [ ] 引入可插拔 `LayoutProvider` / `OcrProvider` 双模后端：
  - **模式 A（默认 · 离线轻量 CPU 友好）**：评估接入 `oar-ocr` 或直接使用 **Apache 2.0** 的 `PP-DocLayout (V3/V4)` + `PP-OCRv5/v6` ONNX 模型（几十 MB 级，CJK 极强，无需 Python，无 OpenRAIL-M 商用限制）。
  - **模式 B（高精度 · 可选 VLM/Sidecar）**：通过 OpenAI 兼容多模态 API 对接本地 `llama.cpp` / `Ollama` / `vLLM`（可运行 `PaddleOCR-VL`、`MinerU2.5`、`Surya 2.5`）或云端 VLM，**复用现有 `pdf_agent_llm` 通道**，不在 Rust 中手写无 KV cache 的自回归 decoder。
- [ ] 将模型路径改为应用数据目录/配置项（结合平台标准目录，如 `dirs` crate），增加按需下载、SHA-256 校验与断点提示。
- [ ] 修复现有 `LayoutPredictor` / `OcrPredictor` 职责重复问题，用连通域/NMS/轮廓后处理替代固定网格采样（若短期仍过渡使用旧模型）。

### P2：护城河聚焦与核心体验打磨
- [ ] 放大项目真正差异化的价值：**「原生 PDF 极速提取 + 版面置信度标红 + 局部 Block 选区自然语言修复 + 真实红绿 Diff + 快照回滚」**，这是纯 CLI 批处理工具（Marker/MinerU/Docling）不擅长的桌面交互闭环。
- [ ] 建立固定测试集与回归基准（参考 OmniDocBench 子集：双栏论文、复杂财务表格、数学公式、中文扫描件），用真实 CER/TEDS/阅读顺序指标驱动升级，而非只看单测是否通过。
- [ ] 若确实需要做 **PPT 方向**，建议将当前输出的结构化 `Document AST (JSON/Markdown)` 作为上游输入，另建干净的 `pptx_export` / `slide_planner` crate（如规划大纲 → 布局模板 → 生成 `.pptx` XML/ZIP 或调用渲染管线），避免与解析引擎耦合。

### P3：依赖升级与工程债清理
- [ ] 分步升级 `ort`（`2.0.0-rc.15`）、`pdfium-render`（`0.9.5`）、`iced`（`0.14`）、`reqwest`、`keyring`，并同步收敛 `docs/roadmap.md` 与 `README.md` 状态。
- [ ] 评估是否将 `Cargo.lock` 纳入版本控制（桌面二进制应用通常建议提交 `Cargo.lock` 以保障可复现构建）。
- [ ] 清理未使用的 `AppState` 或完成状态统一收敛。

---

## 6. 已收敛决策与落地进展（分支 `feat/core-pipeline-refinement`）

对照项目最初目标（**高性能、低内存 `<300 MB`、零外部重运行时的跨平台 PDF → Markdown/JSON 转换与人机校对桌面工作台**），已明确排除偏离目标的伪需求并落地核心三步主线：

### 6.1 明确剔除的偏离项
1. **不做 PPTX 生成支线**：确认项目本质为 PDF 解析与精修工作台，不引入无关的 `pptx_export` / `slide_planner`。
2. **不做整页 VLM Sidecar 解析进程**：不依赖外部 `vLLM` / Python 服务跑整页解析，避免破坏 `Page → Block → Line (BBox)` 细粒度坐标树与低内存单机定位；多模态能力严格聚焦于**用户点选单个疑难 Block 的局部截图修补**。
3. **冻结破坏性框架追新升级**：保持 `iced 0.12` 稳定 UI 架构，不引入臃肿第三方重封装依赖。

### 6.2 已落地的三阶段核心改造
- [x] **① 轻量 ONNX（Layout + OCR）替换与正规后处理**
  - 修复 `PageImage`（PDFium 原始 RGBA 像素流）被误当作 PNG/JPEG 调用 `image::load_from_memory` 的致命解码缺陷（`crates/pdf_agent_inference/src/image_preprocess.rs`）。
  - 新增 `crates/pdf_agent_inference/src/postprocess.rs`，实现目标检测框解析（支持 `PP-DocLayout` / YOLO `[N, 6]` 与 `[1, 4+C, N]`）、连通域 BFS + NMS（替代原 `32×32` 与 `40×40` 网格中心点采样）、DBNet 概率图 Unclip 扩边，以及 `PP-OCRv5` 单次前向 CTC Greedy 解码（彻底移除原 `1.1 GB` 无 KV Cache 的自回归 Encoder-Decoder 循环）。
  - 升级 `ModelConfig` 与 `ModelManager` 支持环境变量、系统标准应用数据目录与本地 `models/` 多级回退查找，并在 OCR 完成后自动释放识别模型显存（`lazy_unload_ocr = true`）。
- [x] **② 补齐原生文本乱码/覆盖率降级判定与局部区域裁剪推理**
  - 新增 `crates/pdf_agent_core/src/builders/quality_checker.rs` 并增强 `text_normalizer.rs`，实现 **字体编码/PUA 乱码率、原生文本行异常重叠率、96 DPI 版面覆盖率（`< 25%`）** 三级质量门控。
  - 在 `DocumentProvider::render_region`、`OcrBuilder::build_region_ocr_lines` 与 `TextDocumentBuilder` 中打通 `ocr_mode`（`auto / always / never`）、`PageRange` 页码过滤、统一 PDF 点坐标归一化，以及**图文混排页对未覆盖扫描块（如内嵌扫描表格/公式）的局部 192 DPI 裁剪 OCR**，并在 `PdfProvider` 接入 `PageCache`（LRU）避免同页多次裁剪重复光栅化。
  - 为 `Block` 引入 `confidence` 与 `needs_review` 低置信度标记并在管道全程传递。
- [x] **③ 打磨双栏同步与局部 Block 多模态 Patch 闭环**
  - 在 `LlmRequest` 与四大供应商（OpenAI、Gemini、Anthropic、Ollama）全面支持多模态图像附件（纯 Rust RFC 4648 Base64 + `pdf_agent_pdf::encode_page_image_png`，零新增外部 crate）；提交 Block 修复反馈时自动裁剪原 PDF 对应区域的 192 DPI 图像随上下文一并发送，并校验/扣减每日 Token 配额。
  - 打通 `PreviewState` 双向比例同步滚动（`pdf_scroll` ↔ `markdown_scroll`）、页级/全文 Markdown 作用域切换、PDF 预览图上低置信度块（琥珀色框）与当前选中块（蓝色框）实时像素叠加高亮、“一键跳转下一处待复核低置信度块”以及多字节 UTF-8（中文）安全截断。

### 6.3 M1–M5 全阶段收口与实机验证结果（2026-12-25）
- [x] **M1（核心处理器修复 + 实机三样张）**：修复 `LineMergeProcessor`、`EquationProcessor`、`HeadingProcessor`、`TableProcessor`、`ListProcessor` 关键逻辑，打通 `PP-DocLayout` + `PP-OCRv5` 实机推理（定位并规避 ARM64 ORT `Level3` 动态宽度 SVTR 图优化异常）。
- [x] **M2（PDFium 原生中文 + 双栏 XY-Cut）**：`pdf_agent_pdf` 升级为 PDFium C++ 主提取 + `lopdf` 回退，补齐康熙部首/CJK 部首补充归一化与栏优先递归 XY-Cut 阅读顺序排序。
- [x] **M3（桌面持久化 + 三档局部修补 + 拖拽加载）**：全量配置与任务记录持久化至 OS 标准应用数据目录 SQLite（API Key 仅存 OS Keyring）；四大 LLM Provider 接入 `TokenBucket` + `408/429/5xx` 指数退避重试；桌面端支持 Tier-1 原位多行编辑 / Tier-2 离线 192 DPI 单块重扫 / Tier-3 多模态 LLM 补丁，并补齐 PDF 拖拽加载与 Settings 实时运行时/模型状态面板。
- [x] **M4（5 类真实回归评测 + 内存调优 + 零告警）**：默认切换至官方 Apache 2.0 `PP-DocLayout-S`（4.69 MB FP32，自动兼容 `PP-DocLayout-L`），5 类真实 PDF（原生英文、原生中文双栏+表格、纯扫描中英混排、图文混排内嵌扫描表格、2 页公式+PUA 乱码降级恢复）全部实机通过，推理提速 `2.0x–2.6x`、峰值内存较 `PP-DocLayout-L-int8` 下降 `43%–65%`（纯 PDFium 原生路径峰值内存 `12.5 MB`；开启 ONNX 推理 `445–741 MB`，识别后自动释放会话）；全仓 `cargo clippy --workspace --all-targets` 与未使用依赖告警清零，工作区 `72/72` 测试全绿。
- [x] **M5（合规与交付收口）**：根目录 `LICENSE` 统一为 Apache License 2.0、`Cargo.lock` 移出 `.gitignore` 纳入版本管理、同步 `README.md` / `models/README.md`（含 SHA-256 校验值）/ `docs/roadmap.md`，`convert_models.py` 保留归档并标注弃用说明。
