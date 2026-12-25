# PPT_Agent_Rust Development Roadmap

> 版本 3.0 · 2026-12-25
> 基于实际代码库与 M1–M5 精修路线实机验收状态同步

---

## 里程碑总览

```mermaid
flowchart LR
    P1["Phase 1-3\nPDF 原生管道 + AST"] --> P4["Phase 4-5\nONNX 推理 + LLM Patch"]
    P4 --> PA["Phase A-E\n组件化 GUI + Diff + 扩展"]
    PA --> M1["M1\n核心处理器修复 + 实机三样张"]
    M1 --> M2["M2\nPDFium 原生中文 + 双栏 XY-Cut"]
    M2 --> M3["M3\n桌面持久化 + 三档局部修补 + 拖拽"]
    M3 --> M4["M4\n5类真实回归评测 + 内存调优 + 零告警"]
    M4 --> M5["M5\nApache-2.0 统一 + Cargo.lock + 文档收敛"]
```

---

## 基础阶段（Phase 1 – Phase E）✅ 已完成

| 阶段 | 核心目标 | 状态 |
| --- | --- | --- |
| Phase 1 | PDF 原生文本 → Markdown 基础骨架与 Workspace 拆分 | ✅ |
| Phase 2 | PDFium 渲染与左右双栏预览面板 | ✅ |
| Phase 3 | `Document → Page → Block → Line → Span → Char` AST 与核心处理器 | ✅ |
| Phase 4 | ONNX Runtime 推理接入（已于 M1 全面重构为轻量 Apache 2.0 管线） | ✅ |
| Phase 5 | 局部 Block 选择、LLM Patch、红绿 Diff 与版本回滚 | ✅ |
| Phase A | `pdf_agent_app` 组件化拆分（`commands / panes / components / update_handler`） | ✅ |
| Phase B | `similar` 行级红绿 Diff 与 Markdown / JSON 文件导出 | ✅ |
| Phase C | 11 个模块化 Processors 与 Markdown / JSON / HTML 渲染器 | ✅ |
| Phase D | 四大 LLM Provider、Prompt 模板、`TokenBucket` 限流 + 指数退避重试与单测 | ✅ |
| Phase E | SQLite 迁移、OS Keyring、LRU 缓存、拖拽加载、页码范围与跨平台模型目录解析 | ✅ |

---

## 精修阶段（M1 – M5 · `feat/core-pipeline-refinement`）✅ 已完成

### M1：轻量 ONNX 替换、核心处理器修复与三类实机样张跑通 ✅
- 修复 `PageImage` 原始 RGBA 解码缺陷、移除 `1.1 GB` 无 KV Cache 自回归解码循环，切换为 **Apache 2.0 轻量 ONNX**（`PP-DocLayout-S` / `PP-DocLayout-L` + `PP-OCRv5_mobile_det` + `PP-OCRv5_mobile_rec` + 18,383 词表）。
- 实现正规后处理（IoU/Containment NMS、DBNet 连通域 + Unclip、单次前向 CTC Greedy 解码）及 ARM64 ORT 图优化策略（`PP-OCRv5` 动态宽度规避 SVTR 融合缺陷）。
- 修复 `LineMergeProcessor`（坐标系符号、`CJK` 无空格拼接、英文连字符复原）、`EquationProcessor`（防止 `$$` 双重包裹）、`HeadingProcessor`（字符加权中位字号）、`TableProcessor`（行列聚类重建 GFM 表格）与 `ListProcessor`（多项目符号拆分）。
- 打通 `QualityChecker` 三门控降级判定（PUA/CMap 乱码率、文本行异常重叠、96 DPI 版面覆盖率）及图文混排页未覆盖区域 192 DPI 局部裁剪 OCR。

### M2：原生中文提取升级与双栏表格精准还原 ✅
- `pdf_agent_pdf` 升级为 **PDFium C++ 主提取（完整支持 CIDFont / ToUnicode CMap / 中文字符框 / 缩放字号与字重）+ `lopdf` 回退**，并加入康熙部首（`U+2F00..=U+2FDF`）与 CJK 部首补充（`U+2E80..=U+2EFF`）兼容字形归一化。
- `OrderProcessor` 升级为栏优先递归 XY-Cut，精准还原中英文双栏学术论文与通栏标题/表格阅读顺序。
- `StructureBuilder` 支持同行 `x0` 左到右排序与纯原生块置信度区分，消除干净原生文本的误报待复核高亮。

### M3：桌面端闭环与工程持久化 ✅
- 全量配置（OCR 模式、输出格式、页码范围、LLM 参数、自定义模型目录）持久化至 OS 标准应用数据目录 SQLite `settings` 表；API Key 仍严格仅存入 OS Keyring；转换任务与文档记录自动写入 `jobs` / `documents` 表。
- OpenAI / Gemini / Anthropic / Ollama 四家 Provider 全部接入统一 `post_json_with_retry`（`TokenBucket` 限流 + `408/429/5xx` 指数退避重试 + `400/401/403/404` 快速失败），并通过本地回环 HTTP 测试验证。
- 桌面端补齐**三档局部 Block 修补闭环**：
  - **Tier-1（原位手动编辑）**：零延迟、零费用，支持多行 `text_editor` 编辑与 Undo/Redo；
  - **Tier-2（本地 192 DPI 单块重扫）**：离线零 Token，裁剪选中 Block 走本地 `PP-OCRv5` 并进入红绿 Diff 预览；
  - **Tier-3（多模态 LLM 选区修补）**：附带 192 DPI 局部截图 + 上下文与快捷指令。
- 支持窗口拖放 `.pdf` 文件自动加载，Settings 页新增实时本地运行时与模型就绪状态面板（PDFium + 4 项 ONNX 资产自检）。

### M4：五类真实 PDF 回归评测与代码质量清零 ✅
- 建立覆盖 5 类典型场景的真实 PDF 回归基准（原生英文、原生中文双栏+表格、纯扫描中英混排、图文混排内嵌扫描表格、LaTeX 公式+PUA 乱码降级恢复）。
- 布局默认模型切换为官方 Apache 2.0 `PP-DocLayout-S`（4.69 MB FP32，PicoDet-S 480×480），同时自动兼容 3 输入 `PP-DocLayout-L`（640×640），较 int8 RT-DETR-L 推理提速约 2.3x–3x、峰值内存下降 >60%；并接入阶段性会话卸载（Layout → Det → Rec 错峰驻留）。
- 清理全部未使用 Cargo 依赖与全部 `cargo clippy --workspace --all-targets` 告警（0 warnings）。

### M5：合规统一、可复现锁文件与文档收敛 ✅
- 根目录 `LICENSE` 与 `README.md` 统一为 **Apache License 2.0**。
- `Cargo.lock` 移出 `.gitignore` 纳入版本管理，保障跨平台可复现构建。
- 同步更新 `README.md`、`models/README.md`（含精确 SHA-256 校验值）、`docs/roadmap.md` 与 `docs/direction-review-and-improvement-plan.md`；旧 `convert_models.py` 标记为历史归档不删除。
