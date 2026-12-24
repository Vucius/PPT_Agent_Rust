# PPT_Agent_Rust Development Roadmap

> 版本 2.0 · 2026-07-26
> 基于 execution_plan.md §25、实际代码审计、Phase D/E 执行计划

---

## 里程碑总览

```mermaid
gantt
    title PPT_Agent_Rust 开发路线图
    dateFormat YYYY-MM-DD
    axisFormat %m/%d

    section Phase 1 — 基础骨架
    PDF 原生文本转 Markdown            :done, p1, 2026-01-01, 30d

    section Phase 2 — 页面渲染
    pdfium 渲染 + 左右面板              :done, p2, after p1, 21d

    section Phase 3 — 文档树
    Document AST + 核心处理器           :done, p3, after p2, 28d

    section Phase 4 — OCR 推理
    ONNX Layout/OCR + 双 DPI 管道       :done, p4, after p3, 35d

    section Phase 5 — LLM 修复
    LLM Patch + Diff + 版本历史          :done, p5, after p4, 28d

    section Phase A — App 重构
    App 层组件化拆分                    :done, pa, 2026-07-15, 14d

    section Phase B — Diff + 导出
    similar Diff 渲染 + 文件导出         :done, pb, after pa, 10d

    section Phase C — 处理器扩展
    Processors + Renderers 补全          :done, pc, after pb, 14d

    section Phase D — LLM + 测试
    LLM Providers 集成 + 测试体系        :active, pd, after pc, 14d

    section Phase E — 产品打磨
    推理重构 + 存储补全 + 体验增强        :pe, after pd, 14d
```

---

## Phase 1：纯 PDF 原生文本转 Markdown ✅ 已完成

**目标**：用户导入 PDF，直接提取原生字符文本，生成最基础的 Markdown。

| 交付物 | 状态 |
|--------|------|
| `pdf_agent_app` 骨架 (main.rs, app.rs, message.rs) | ✅ |
| `pdf_agent_core` 纯文本 Pipeline (TextDocumentBuilder → MarkdownRenderer) | ✅ |
| `pdf_agent_pdf` 文件读取 (lopdf native text extraction) | ✅ |
| `pdf_agent_storage` 数据存储 (SQLite schema, DbConnection) | ✅ |
| 根目录 Cargo Workspace 配置 | ✅ |

---

## Phase 2：页面渲染和比对预览 ✅ 已完成

**目标**：引入 pdfium-render 绘制 PDF 图像，实现 iced 左右面板和页码切换。

| 交付物 | 状态 |
|--------|------|
| `pdfium_backend.rs` + `page_render.rs` | ✅ |
| 左侧 PDF 渲染面板 (main_tab.rs) | ✅ |
| 右侧 Markdown 显示面板 | ✅ |
| 页码切换 (Prev / Next) | ✅ |
| 页面图片异步加载 (tokio::spawn_blocking) | ✅ |

---

## Phase 3：文档树和核心处理器 ✅ 已完成

**目标**：实现完整的 Document → Page → Block 文档树和核心处理器。

| 交付物 | 状态 |
|--------|------|
| `schema/` 完整数据模型 (Document, Page, Block, Line, Span, Char, BBox, BlockType) | ✅ |
| `LineMergeProcessor` — 相邻文本行合并 | ✅ |
| `ListProcessor` — 列表项检测与归并 | ✅ |
| `TableProcessor` — 表格块格式化 | ✅ |
| `HeadingProcessor` — 标题级别推断 | ✅ |

---

## Phase 4：OCR 推理与 Layout 检测 ✅ 已完成

**目标**：引入 pdf_agent_inference 模块，ONNX 模型接口和 OCR 降级逻辑。

| 交付物 | 状态 |
|--------|------|
| `pdf_agent_inference` crate 骨架 | ✅ |
| `LayoutPredictor` (已升级为真实 ONNX Segformer 推理) | ✅ |
| `OcrPredictor` (OcrProvider trait 实现) | ✅ |
| `OcrService` / `LayoutService` 包装服务 | ✅ |
| `TextDocumentBuilder` 中的 OCR 降级逻辑 | ✅ |
| UI + CLI 端注册与校验 | ✅ |

> ℹ️ `LayoutPredictor` 已包含真实 ONNX 推理实现（Segformer 1024×1024、ImageNet 归一化、32×32 网格后处理）。但代码内联程度高，需在 Phase E 中重构。

---

## Phase 5：LLM 局部 Patch 修复与额度配额 ✅ 已完成

**目标**：引入 pdf_agent_llm，完成反馈修复机制、Diff 预览与版本历史。

| 交付物 | 状态 |
|--------|------|
| `pdf_agent_llm` crate (MockLlmService, OpenAiLlmService) | ✅ |
| `TokenBucket` 令牌桶限流器 | ✅ |
| `LlmServiceWrapper` + ServiceRegistry 注入 | ✅ |
| `Document::find_block_with_context()` 局部上下文查找 | ✅ |
| `Document::update_block_text()` 局部更新 | ✅ |
| Block 交互式选择 UI | ✅ |
| 反馈输入框 + SubmitFeedbackClicked | ✅ |
| 版本历史 Vec + Undo/Redo | ✅ |
| Diff 模式标志 + AcceptPatch/RejectPatch | ✅ |
| `KeyringStore` 安全密钥存储 | ✅ |
| `DbConnection::increment_tokens_used` 配额记录 | ✅ |
| Settings 页面 (LLM 配置 + OCR 模式) | ✅ |

---

## Phase A：App 层组件化重构 ✅ 已完成

**目标**：将 app.rs 26KB 单体文件按 execution_plan §20 拆分为组件化目录结构。

| 任务 | 状态 |
|------|------|
| 提取 `commands/` (file / conversion / llm / settings) | ✅ |
| 提取 `subscriptions/job_events.rs` | ✅ |
| 创建 `panes/` (pdf_pane / markdown_pane / diff_pane) | ✅ |
| 填充 `components/` (toolbar / feedback_box / progress_view / status_bar) | ✅ |
| 提取 `update_handler.rs` | ✅ |
| 精简 `app.rs` 至 ~120 行骨架 | ✅ |

**验收**：`cargo check` 通过 ✅，`app.rs` ~115 行 ✅

---

## Phase B：Diff 预览真实实现 + 文件导出 ✅ 已完成

**目标**：实现真正的红绿 Diff 对比视图和文件导出功能。

| 任务 | 状态 |
|------|------|
| `panes/diff_pane.rs` 集成 `similar` 库行级 diff | ✅ |
| Diff 视图红绿行背景色渲染 | ✅ |
| 导出 Markdown / JSON 到文件 (rfd SaveFileDialog) | ✅ |
| 打开输出文件夹 (opener crate) | ✅ |
| 底部工具栏导出按钮组 | ✅ |

---

## Phase C：处理器与渲染器扩展 ✅ 已完成

**目标**：补全 execution_plan 规划的 Processors 和 Renderers。

| 任务 | 状态 |
|------|------|
| `JsonRenderer` | ✅ |
| `HtmlRenderer` | ✅ |
| `OrderProcessor` (阅读顺序重排) | ✅ |
| `BlockRelabelProcessor` (Block 类型二次判定) | ✅ |
| `EquationProcessor` (公式块 + LaTeX unwrap) | ✅ |
| `TocProcessor` (目录生成) | ✅ |
| `TableMergeProcessor` (跨页表格合并) | ✅ |
| `LlmSimpleMetaProcessor` (LLM 元批处理器) | ✅ |
| `DebugProcessor` (调试输出) | ✅ |

---

## Phase D：LLM Providers 集成 + 测试体系 🔄 进行中

> 📄 详细执行计划：[phase-d-execution-plan.md](phase-d-execution-plan.md)

**目标**：将 LLM providers 完全集成到 App，建立 Prompt 模板和测试体系。

| 任务 | 状态 | 备注 |
|------|------|------|
| `providers/openai.rs` 真实 HTTP 实现 | ✅ | |
| `providers/gemini.rs` | ✅ | |
| `providers/anthropic.rs` | ✅ | |
| `providers/ollama.rs` | ✅ | |
| `provider_factory.rs` (运行时切换) | ☐ | |
| `retry.rs` (指数退避重试) | ☐ | |
| `request.rs` / `response.rs` | ☐ | |
| `prompt/block_fix.rs` | ☐ | |
| `prompt/table_merge.rs` | ☐ | |
| `prompt/math_fix.rs` | ☐ | |
| `prompt/text_rewrite.rs` | ☐ | |
| `components/provider_selector.rs` | ☐ | |
| `components/api_key_editor.rs` | ☐ | |
| `state/settings_state.rs` | ☐ | |
| `state/preview_state.rs` | ☐ | |
| 单元测试: schema 模块 | ☐ | |
| 单元测试: processors (每个至少 2 case) | ☐ | |
| 单元测试: renderers (Markdown 快照) | ☐ | |
| 单元测试: llm (prompt + retry) | ☐ | |
| 单元测试: storage (db + repos) | ☐ | |
| 集成测试: 端到端 PDF → Markdown | ☐ | |

---

## Phase E：产品打磨与发布 ☐ 未开始

> 📄 详细执行计划：[phase-e-execution-plan.md](phase-e-execution-plan.md)

**目标**：模块重构、存储补全、体验增强、跨平台构建。

| 任务 | 优先级 | 状态 |
|------|--------|------|
| SQL migrations 实现 | P1 | ☐ |
| Storage models/ 类型定义 | P1 | ☐ |
| Storage repositories 补全 (settings / quota) | P1 | ☐ |
| Inference 模块拆分 (model_manager / image_preprocess / tensor / ort_session) | P1 | ☐ |
| Inference types/ 目录补全 | P2 | ☐ |
| PDF page_cache + text_normalizer + page_image | P2 | ☐ |
| Core builders 拆分 (layout / line / ocr / structure) | P2 | ☐ |
| Core schema 扩展 (table.rs / equation.rs) | P2 | ☐ |
| Core extractors 补全 (traits + schema_extractor) | P3 | ☐ |
| Core runtime 扩展 (worker_pool / progress_reporter) | P3 | ☐ |
| Core config 拆分 (app / pipeline / model) | P3 | ☐ |
| App 文件拖放 | P2 | ☐ |
| App 左右面板滚动同步 | P3 | ☐ |
| App 可折叠日志面板 | P3 | ☐ |
| App 智能费用预估 | P3 | ☐ |
| App 页面范围转换 | P2 | ☐ |
| App 窗口大小记忆 | P3 | ☐ |
| README 完善 | P2 | ☐ |
| 跨平台构建脚本 | P3 | ☐ |

---

## 技术债清单

| 债务 | 严重度 | 所属阶段 |
|------|--------|---------|
| ~~`app.rs` 单体文件 26KB~~ → 已精简至 ~115 行 | ✅ 已清除 | Phase A |
| ~~`components/` 目录为空~~ → 含 toolbar / feedback_box / progress_view / status_bar | ✅ 已清除 | Phase A |
| ~~`panes/` 目录不存在~~ → 含 pdf_pane / markdown_pane / diff_pane | ✅ 已清除 | Phase A |
| ~~Diff 预览为纯文本展示~~ → 已集成 `similar` 库 + 红绿行背景色 | ✅ 已清除 | Phase B |
| ~~`docs/` 空壳~~ → 7 篇设计文档 + 2 篇执行计划已完成 | ✅ 已清除 | — |
| `AppState` 被定义但未使用，状态平铺在 `App` struct | 🔴 高 | Phase D |
| LLM `prompt/` 目录为空 | 🟡 中 | Phase D |
| LLM 缺 `retry.rs` / `request.rs` / `response.rs` | 🟡 中 | Phase D |
| Inference 代码内联程度高，未按设计拆分 | 🟡 中 | Phase E |
| `migrations/` 空目录，Schema 管理缺失 | 🟡 中 | Phase E |
| `storage/models/` 空目录 | 🟡 中 | Phase E |
| `extractors/` 空目录 | 🟢 低 | Phase E |
| 无任何测试代码 | 🟡 中 | Phase D |
| `README.md` 内容不完善 | 🟢 低 | Phase E |