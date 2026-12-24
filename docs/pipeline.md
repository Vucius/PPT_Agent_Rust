# Pipeline

> This document is a summary reference. For the complete pipeline design, see [client-detailed-design.md](client-detailed-design.md) §4 and [api-contracts.md](api-contracts.md) §2-§4.

## Conversion Pipeline Overview

```text
Provider → Builder → Processors (serial chain) → Renderer → Output
```

### Stages

| Stage              | Component             | Description                            |
| ------------------ | --------------------- | -------------------------------------- |
| 1. LoadingPdf      | TextDocumentBuilder   | Read PDF, extract native text, build Document AST |
| 2. LayoutAnalysis  | LayoutPredictor       | Detect page layout blocks via ONNX     |
| 3. Ocr             | OcrPredictor          | Recognize text in scanned regions      |
| 4. RunningProcessors | Processor chain     | Table → Heading → List → LineMerge    |
| 5. Rendering       | MarkdownRenderer      | Convert AST to Markdown string         |

### OCR Decision Logic

```text
1. Try extract_native_text(page)
2. If lines.is_empty() → check ServiceRegistry for OcrService
3. If OcrService available → render_page(page, 150dpi) → recognize_text()
4. Use whichever lines are available to build Blocks
```

### Processor Execution Order (Phase C 全部完成)

执行顺序与 `PdfConverter::new()` 中注册一致：

| 序号 | Processor                | 职责                        |
| ---- | ----------------------- | -------------------------- |
| 1    | `DebugProcessor`        | 初始状态调试输出              |
| 2    | `OrderProcessor`        | 阅读顺序重排                 |
| 3    | `TableMergeProcessor`   | 跨页表格合并 + LLM 验证       |
| 4    | `TableProcessor`        | 表格块格式化                 |
| 5    | `HeadingProcessor`      | 标题级别推断                 |
| 6    | `TocProcessor`          | 目录生成                    |
| 7    | `EquationProcessor`     | 公式块 LaTeX 解包            |
| 8    | `ListProcessor`         | 列表项检测与归并              |
| 9    | `LineMergeProcessor`    | 相邻文本行合并               |
| 10   | `BlockRelabelProcessor` | Block 类型二次判定            |
| 11   | `LlmSimpleMetaProcessor`| LLM 元批处理器              |

### Related Documents

- [client-detailed-design.md](client-detailed-design.md) §4 — Engine detailed design
- [api-contracts.md](api-contracts.md) §2.5-§2.7 — Builder/Processor/Renderer traits
- [api-contracts.md](api-contracts.md) §4.2 — PdfConverter API
- [phase-d-execution-plan.md](phase-d-execution-plan.md) — LLM 集成 + 测试体系
- [phase-e-execution-plan.md](phase-e-execution-plan.md) — 产品打磨 + 模块重构