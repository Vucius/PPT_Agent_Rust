# Phase D 执行计划：LLM Providers 集成 + 测试体系建设

> 版本 1.0 · 2026-07-26
> 前置依赖：Phase A-C 已完成

---

## 1. 目标

1. **LLM Provider 集成完善**：将已实现的 4 个 Provider（OpenAI / Gemini / Anthropic / Ollama）与 App 层完全打通，包含 UI 选择器、运行时切换和连接测试。
2. **Prompt 模板系统**：补全 `prompt/` 目录下的结构化 Prompt 模板。
3. **HTTP 重试与超时机制**：补全 `retry.rs` 和请求/响应类型。
4. **测试体系建设**：为 schema、processors、renderers、llm 建立单元测试和集成测试。

---

## 2. LLM Provider 运行时切换

### 2.1 当前状态

4 个 provider 文件已存在：
- `crates/pdf_agent_llm/src/providers/openai.rs` — ✅ 真实 HTTP 实现
- `crates/pdf_agent_llm/src/providers/gemini.rs` — ✅ 已存在
- `crates/pdf_agent_llm/src/providers/anthropic.rs` — ✅ 已存在
- `crates/pdf_agent_llm/src/providers/ollama.rs` — ✅ 已存在

### 2.2 需要补充的工作

#### [NEW] `crates/pdf_agent_llm/src/provider_factory.rs`

Provider 工厂函数，根据配置动态创建对应 LLM 服务实例：

```rust
use std::sync::Arc;
use pdf_agent_core::providers::traits::LlmService;
use crate::providers::{OpenAiLlmService, GeminiLlmService, AnthropicLlmService, OllamaLlmService};
use crate::service::MockLlmService;

pub fn create_llm_service(
    provider: &str,
    api_key: &str,
    base_url: &str,
    model_name: &str,
) -> Arc<dyn LlmService> {
    match provider {
        "openai" => Arc::new(OpenAiLlmService::new(
            api_key.to_string(),
            base_url.to_string(),
            model_name.to_string(),
        )),
        "gemini" => Arc::new(GeminiLlmService::new(
            api_key.to_string(),
            base_url.to_string(),
            model_name.to_string(),
        )),
        "anthropic" => Arc::new(AnthropicLlmService::new(
            api_key.to_string(),
            base_url.to_string(),
            model_name.to_string(),
        )),
        "ollama" => Arc::new(OllamaLlmService::new(
            base_url.to_string(),
            model_name.to_string(),
        )),
        _ => Arc::new(MockLlmService),
    }
}
```

---

#### [NEW] `crates/pdf_agent_llm/src/retry.rs`

HTTP 请求重试与指数退避机制：

```rust
use std::time::Duration;

pub struct RetryConfig {
    pub max_retries: u32,        // 默认 3
    pub initial_delay_ms: u64,   // 默认 500ms
    pub max_delay_ms: u64,       // 默认 10000ms
    pub backoff_factor: f64,     // 默认 2.0
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_retries: 3,
            initial_delay_ms: 500,
            max_delay_ms: 10000,
            backoff_factor: 2.0,
        }
    }
}

impl RetryConfig {
    /// 计算第 n 次重试的等待时间
    pub fn delay_for_attempt(&self, attempt: u32) -> Duration {
        let delay = self.initial_delay_ms as f64 * self.backoff_factor.powi(attempt as i32);
        let clamped = delay.min(self.max_delay_ms as f64);
        Duration::from_millis(clamped as u64)
    }
}

/// 判断 HTTP 状态码是否可重试
pub fn is_retryable_status(status: u16) -> bool {
    matches!(status, 408 | 429 | 500 | 502 | 503 | 504)
}

/// 带重试的异步执行器
pub async fn with_retry<F, Fut, T, E>(
    config: &RetryConfig,
    mut f: F,
) -> std::result::Result<T, E>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = std::result::Result<T, E>>,
    E: std::fmt::Display,
{
    let mut last_err = None;
    for attempt in 0..=config.max_retries {
        match f().await {
            Ok(val) => return Ok(val),
            Err(e) => {
                last_err = Some(e);
                if attempt < config.max_retries {
                    tokio::time::sleep(config.delay_for_attempt(attempt)).await;
                }
            }
        }
    }
    Err(last_err.unwrap())
}
```

---

#### [NEW] `crates/pdf_agent_llm/src/request.rs` & `response.rs`

将 `LlmRequest` 的扩展类型和 Provider 统一响应格式独立为文件：

**`request.rs`:**
```rust
use pdf_agent_core::providers::traits::LlmRequest;
use crate::retry::RetryConfig;

/// 带重试配置的增强请求
pub struct EnhancedLlmRequest {
    pub inner: LlmRequest,
    pub retry: RetryConfig,
    pub timeout_ms: u64,
}

impl Default for EnhancedLlmRequest {
    fn default() -> Self {
        Self {
            inner: LlmRequest {
                system_prompt: None,
                user_prompt: String::new(),
                temperature: Some(0.2),
                max_tokens: Some(2048),
                json_mode: false,
            },
            retry: RetryConfig::default(),
            timeout_ms: 30000,
        }
    }
}
```

**`response.rs`:**
```rust
use serde::{Deserialize, Serialize};

/// 统一的 LLM 响应元数据
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmResponseMeta {
    pub provider: String,
    pub model: String,
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub total_tokens: Option<u64>,
    pub latency_ms: u64,
}
```

---

## 3. Prompt 模板系统

#### [NEW] `crates/pdf_agent_llm/src/prompt/mod.rs`

```rust
pub mod block_fix;
pub mod table_merge;
pub mod math_fix;
pub mod text_rewrite;

pub use block_fix::build_block_fix_prompt;
pub use table_merge::build_table_merge_prompt;
pub use math_fix::build_math_fix_prompt;
pub use text_rewrite::build_text_rewrite_prompt;
```

#### [NEW] `crates/pdf_agent_llm/src/prompt/block_fix.rs`

局部 Block 修复（已在 api-contracts.md §7.1 中有规格定义）：

```rust
use pdf_agent_core::providers::traits::LlmRequest;

pub fn build_block_fix_prompt(
    prev_text: Option<&str>,
    target_text: &str,
    next_text: Option<&str>,
    user_feedback: &str,
) -> LlmRequest {
    let system_prompt = "You are an assistant correcting OCR and layout parsing errors \
        in a document block. Output only the corrected text for the target block. \
        Do not wrap in markdown code blocks unless the block itself is a code block.";

    let mut user_prompt = String::from("Context:\n");
    if let Some(prev) = prev_text {
        user_prompt.push_str(&format!("- Previous Block: {}\n", prev));
    }
    user_prompt.push_str(&format!("- Target Block: {}\n", target_text));
    if let Some(next) = next_text {
        user_prompt.push_str(&format!("- Next Block: {}\n", next));
    }
    user_prompt.push_str(&format!("\nUser Feedback: {}\n\nCorrected Target Block text:\n", user_feedback));

    LlmRequest {
        system_prompt: Some(system_prompt.to_string()),
        user_prompt,
        temperature: Some(0.2),
        max_tokens: Some(2048),
        json_mode: false,
    }
}
```

#### [NEW] `crates/pdf_agent_llm/src/prompt/table_merge.rs`

跨页表格合并验证 Prompt：

```rust
use pdf_agent_core::providers::traits::LlmRequest;

pub fn build_table_merge_prompt(
    table_a_markdown: &str,
    table_b_markdown: &str,
) -> LlmRequest {
    let system_prompt = "You are a document analysis assistant. Determine if two markdown tables \
        should be merged into one (they are on consecutive pages and represent the same table). \
        Respond with JSON: {\"should_merge\": true/false, \"merged_table\": \"...\"}";

    let user_prompt = format!(
        "Table A (end of page):\n{}\n\nTable B (start of next page):\n{}\n\n\
         Should these be merged? If yes, provide the merged markdown table.",
        table_a_markdown, table_b_markdown
    );

    LlmRequest {
        system_prompt: Some(system_prompt.to_string()),
        user_prompt,
        temperature: Some(0.1),
        max_tokens: Some(4096),
        json_mode: true,
    }
}
```

#### [NEW] `crates/pdf_agent_llm/src/prompt/math_fix.rs`

公式 OCR 修复 Prompt：

```rust
use pdf_agent_core::providers::traits::LlmRequest;

pub fn build_math_fix_prompt(
    raw_equation_text: &str,
    surrounding_context: &str,
) -> LlmRequest {
    let system_prompt = "You are a LaTeX expert. Fix OCR errors in the following equation text \
        and output valid LaTeX. Only output the corrected LaTeX, nothing else.";

    let user_prompt = format!(
        "Context: {}\n\nRaw OCR equation text: {}\n\nCorrected LaTeX:",
        surrounding_context, raw_equation_text
    );

    LlmRequest {
        system_prompt: Some(system_prompt.to_string()),
        user_prompt,
        temperature: Some(0.1),
        max_tokens: Some(512),
        json_mode: false,
    }
}
```

#### [NEW] `crates/pdf_agent_llm/src/prompt/text_rewrite.rs`

文本重写/润色 Prompt：

```rust
use pdf_agent_core::providers::traits::LlmRequest;

pub fn build_text_rewrite_prompt(
    original_text: &str,
    instruction: &str,
) -> LlmRequest {
    let system_prompt = "You are a document editing assistant. Rewrite the given text \
        according to the user's instruction. Output only the rewritten text.";

    let user_prompt = format!(
        "Original text:\n{}\n\nInstruction: {}\n\nRewritten text:",
        original_text, instruction
    );

    LlmRequest {
        system_prompt: Some(system_prompt.to_string()),
        user_prompt,
        temperature: Some(0.3),
        max_tokens: Some(2048),
        json_mode: false,
    }
}
```

---

## 4. App 层 UI 组件补全

#### [NEW] `crates/pdf_agent_app/src/components/provider_selector.rs`

LLM 提供商选择下拉框（参考 ui-interaction-spec.md §4.1）：

**功能：**
- 下拉列表展示：Mock / OpenAI / Gemini / Anthropic / Ollama
- 切换 Provider 时自动填充默认 Base URL
- 与 `PipelineConfig.llm.provider` 绑定

**消息：** `Message::LlmProviderChanged(String)`

**默认 Base URL 映射：**

| Provider    | Default Base URL                          |
|-------------|-------------------------------------------|
| `mock`      | (无)                                      |
| `openai`    | `https://api.openai.com/v1`               |
| `gemini`    | `https://generativelanguage.googleapis.com`|
| `anthropic` | `https://api.anthropic.com/v1`            |
| `ollama`    | `http://localhost:11434`                   |

---

#### [NEW] `crates/pdf_agent_app/src/components/api_key_editor.rs`

API Key 表单编辑器（参考 ui-interaction-spec.md §4.1）：

**功能：**
- 密码模式输入框（默认隐藏，点击 👁 切换明文）
- [Test] 按钮发送最小 Token 请求验证连通性
- [Delete] 按钮删除已存储的 Key
- 显示验证状态（✅ OK / ❌ Error / ⏳ Testing...）

**消息：**
- `Message::LlmKeyChanged(String)` — Key 输入变化
- `Message::TestApiKeyClicked` — 测试 Key 有效性（新增）
- `Message::TestApiKeyResult(Result<(), String>)` — 测试结果回调（新增）

---

#### [NEW] `crates/pdf_agent_app/src/state/settings_state.rs`

设置页面状态管理：

```rust
#[derive(Debug, Clone)]
pub struct SettingsState {
    pub llm_provider: String,
    pub model_name: String,
    pub base_url: String,
    pub api_key_display: String,     // UI 显示用
    pub api_key_visible: bool,       // 密码模式开关
    pub api_key_test_status: ApiKeyTestStatus,
    pub daily_limit: i64,
    pub ocr_mode: String,
    pub output_format: String,
    pub is_dirty: bool,              // 标记是否有未保存更改
}

#[derive(Debug, Clone)]
pub enum ApiKeyTestStatus {
    Idle,
    Testing,
    Success,
    Failed(String),
}
```

---

#### [NEW] `crates/pdf_agent_app/src/state/preview_state.rs`

预览面板同步状态：

```rust
#[derive(Debug, Clone)]
pub struct PreviewState {
    pub pdf_scroll_offset: f32,
    pub markdown_scroll_offset: f32,
    pub sync_enabled: bool,
    pub zoom_level: f32,             // 1.0 = 100%
}

impl Default for PreviewState {
    fn default() -> Self {
        Self {
            pdf_scroll_offset: 0.0,
            markdown_scroll_offset: 0.0,
            sync_enabled: true,
            zoom_level: 1.0,
        }
    }
}
```

---

## 5. 测试体系

### 5.1 测试目录结构

```text
tests/
├── fixtures/
│   ├── simple_text.pdf          # 纯文本 PDF（2 页）
│   ├── scanned.pdf              # 扫描版 PDF（无原生文本）
│   ├── table.pdf                # 含表格的 PDF
│   └── equation.pdf             # 含公式的 PDF
├── snapshots/
│   ├── simple_text_expected.md  # 预期 Markdown 输出
│   └── table_expected.md
└── integration/
    └── end_to_end_test.rs
```

### 5.2 单元测试计划

#### `pdf_agent_core` 单元测试

| 模块 | 测试文件 | 测试用例 | 优先级 |
|------|----------|----------|--------|
| `schema/document.rs` | `#[cfg(test)] mod tests` | `test_find_block_with_context_found` | P1 |
| | | `test_find_block_with_context_not_found` | P1 |
| | | `test_update_block_text_success` | P1 |
| | | `test_update_block_text_missing_id` | P1 |
| `schema/bbox.rs` | `#[cfg(test)] mod tests` | `test_bbox_width_height` | P1 |
| | | `test_bbox_merge` | P1 |
| | | `test_bbox_overlaps` | P1 |
| | | `test_bbox_contains` | P1 |
| `processors/line_merge_processor.rs` | `#[cfg(test)] mod tests` | `test_merge_adjacent_text_lines` | P1 |
| | | `test_no_merge_distant_lines` | P1 |
| `processors/heading_processor.rs` | `#[cfg(test)] mod tests` | `test_detect_heading_by_font_size` | P1 |
| | | `test_no_heading_for_normal_text` | P1 |
| `processors/list_processor.rs` | `#[cfg(test)] mod tests` | `test_detect_bullet_list` | P2 |
| | | `test_detect_numbered_list` | P2 |
| `processors/table_processor.rs` | `#[cfg(test)] mod tests` | `test_format_table_block` | P2 |
| `processors/order_processor.rs` | `#[cfg(test)] mod tests` | `test_reorder_blocks_by_position` | P2 |
| `renderers/markdown_renderer.rs` | `#[cfg(test)] mod tests` | `test_render_heading` | P1 |
| | | `test_render_table` | P1 |
| | | `test_render_list_items` | P1 |
| | | `test_render_mixed_document` | P1 |
| `renderers/json_renderer.rs` | `#[cfg(test)] mod tests` | `test_render_to_json` | P2 |
| `renderers/html_renderer.rs` | `#[cfg(test)] mod tests` | `test_render_to_html` | P2 |
| `pipeline/cancel_token.rs` | `#[cfg(test)] mod tests` | `test_cancel_token_lifecycle` | P1 |
| `context/service_registry.rs` | `#[cfg(test)] mod tests` | `test_register_and_get` | P1 |
| | | `test_get_unregistered_returns_none` | P1 |

#### `pdf_agent_llm` 单元测试

| 模块 | 测试用例 | 优先级 |
|------|----------|--------|
| `rate_limit/token_bucket.rs` | `test_consume_within_capacity` | P1 |
| | `test_consume_exceeds_capacity` | P1 |
| | `test_refill_over_time` | P2 |
| `retry.rs` | `test_delay_calculation` | P2 |
| | `test_is_retryable_status` | P2 |
| | `test_with_retry_success_first_try` | P2 |
| | `test_with_retry_success_after_retry` | P2 |
| `prompt/block_fix.rs` | `test_build_prompt_with_context` | P1 |
| | `test_build_prompt_without_prev_next` | P1 |

#### `pdf_agent_storage` 单元测试

| 模块 | 测试用例 | 优先级 |
|------|----------|--------|
| `db.rs` | `test_in_memory_db_creation` | P1 |
| | `test_increment_tokens_used` | P1 |
| | `test_get_tokens_used_missing_date` | P1 |
| `repositories/job_repository.rs` | `test_insert_and_query_job` | P2 |
| `repositories/document_repository.rs` | `test_insert_and_query_document` | P2 |

### 5.3 集成测试计划

#### `tests/integration/end_to_end_test.rs`

```rust
/// 端到端测试：纯文本 PDF → Markdown
/// 使用 tests/fixtures/simple_text.pdf
/// 验证：
/// 1. PdfProvider 成功打开文件
/// 2. TextDocumentBuilder 构建出非空 Document
/// 3. Processors 执行不报错
/// 4. MarkdownRenderer 输出非空字符串
/// 5. 输出与 snapshots/simple_text_expected.md 匹配
#[tokio::test]
async fn test_simple_text_pdf_to_markdown() {
    // ...
}

/// 端到端测试：含表格 PDF → Markdown
/// 验证 TableProcessor 正确识别并格式化表格
#[tokio::test]
async fn test_table_pdf_to_markdown() {
    // ...
}
```

### 5.4 测试执行命令

```bash
# 全部单元测试
cargo test --workspace

# 仅 core 模块测试
cargo test -p pdf_agent_core

# 仅 llm 模块测试
cargo test -p pdf_agent_llm

# 集成测试
cargo test --test end_to_end_test

# 快照测试（需要 fixtures）
cargo test -p pdf_agent_core -- --test-threads=1
```

---

## 6. 执行顺序

| 序号 | 任务 | 预计工作量 | 依赖 |
|------|------|-----------|------|
| D.1 | 创建 `prompt/` 模板文件（4 个） | 2h | 无 |
| D.2 | 创建 `retry.rs` + `request.rs` + `response.rs` | 3h | 无 |
| D.3 | 创建 `provider_factory.rs` | 1h | D.2 |
| D.4 | 创建 `state/settings_state.rs` + `preview_state.rs` | 2h | 无 |
| D.5 | 创建 `components/provider_selector.rs` | 2h | D.4 |
| D.6 | 创建 `components/api_key_editor.rs` | 3h | D.4 |
| D.7 | 重构 `settings_tab.rs` 接入新组件 | 2h | D.5, D.6 |
| D.8 | schema + bbox 单元测试 | 2h | 无 |
| D.9 | processors 单元测试 (6 个处理器) | 4h | 无 |
| D.10 | renderers 快照测试 | 2h | 无 |
| D.11 | llm prompt + retry 测试 | 2h | D.1, D.2 |
| D.12 | storage 测试 | 2h | 无 |
| D.13 | 集成测试框架 + fixtures | 3h | D.8-D.12 |

**总预计工作量：约 30h（4-5 个工作日）**

---

## 7. 验收标准

- [ ] `cargo check --workspace` 通过
- [ ] `cargo test --workspace` 全部通过（≥ 30 个测试用例）
- [ ] Settings 页面可切换 LLM Provider 并保存
- [ ] API Key Test 按钮能验证连通性
- [ ] Prompt 模板生成的 LlmRequest 格式正确
- [ ] retry 机制在 429/503 时正确退避重试
