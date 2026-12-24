# Phase E 执行计划：产品打磨与发布

> 版本 1.0 · 2026-07-26
> 前置依赖：Phase D 已完成

---

## 1. 目标

将 PPT_Agent_Rust 从功能原型提升为可发布的桌面产品。涵盖：

1. **ONNX 真实模型接入** — 替换 Stub 为真实推理
2. **Inference 模块重构** — 拆分内联代码为独立子模块
3. **PDF 模块增强** — 页面缓存、文本规范化
4. **Storage 模块补全** — SQL migrations、数据模型类型
5. **Core 模块补全** — Builders 拆分、Extractors、Runtime 扩展
6. **App 体验增强** — 拖放、滚动同步、日志面板、窗口记忆
7. **跨平台构建与文档**

---

## 2. Inference 模块重构与真实模型接入

### 2.1 当前问题

`layout_predictor.rs`（176 行）和 `ocr_predictor.rs`（12KB）将 ONNX 会话管理、图像预处理、后处理全部内联。设计文档要求拆分为 `model_manager.rs`、`ort_session.rs`、`tensor.rs`、`image_preprocess.rs` 以及独立的 `types/` 目录。

### 2.2 实施方案

#### [NEW] `crates/pdf_agent_inference/src/error.rs`

```rust
use thiserror::Error;

#[derive(Error, Debug)]
pub enum InferenceError {
    #[error("Model file not found: {path}")]
    ModelNotFound { path: String },

    #[error("ONNX Runtime error: {0}")]
    OrtError(String),

    #[error("Image preprocessing error: {0}")]
    ImageError(String),

    #[error("Invalid tensor shape: expected {expected}, got {actual}")]
    ShapeError { expected: String, actual: String },
}
```

#### [NEW] `crates/pdf_agent_inference/src/model_manager.rs`

模型生命周期管理器，实现懒加载 + RAII Drop：

```rust
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use ort::session::Session;

pub struct ModelManager {
    models_dir: PathBuf,
    layout_session: Mutex<Option<Session>>,
    detection_session: Mutex<Option<Session>>,
    ocr_session: Mutex<Option<Session>>,
    recognition_session: Mutex<Option<Session>>,
}

impl ModelManager {
    pub fn new(models_dir: impl Into<PathBuf>) -> Self;

    /// 获取 Layout 模型会话（首次调用时加载）
    pub fn layout_session(&self) -> Result<std::sync::MutexGuard<Option<Session>>>;

    /// 获取 OCR 模型会话（首次调用时加载，使用后可手动释放）
    pub fn ocr_session(&self) -> Result<std::sync::MutexGuard<Option<Session>>>;

    /// 释放 OCR 模型（释放显存/内存）
    pub fn release_ocr_model(&self);

    /// 释放 Recognition 模型
    pub fn release_recognition_model(&self);

    /// 获取已加载模型的内存占用估算
    pub fn memory_usage_bytes(&self) -> u64;
}

/// 模型加载策略
/// execution_plan.md §7: Layout/Detection 启动时常驻，OCR/Recognition 按需加载
pub enum LoadStrategy {
    /// 应用启动时立即加载（Layout, Detection）
    Eager,
    /// 首次使用时加载（OCR, Recognition）
    Lazy,
}
```

#### [NEW] `crates/pdf_agent_inference/src/ort_session.rs`

ONNX Runtime 会话创建辅助：

```rust
use ort::session::Session;
use std::path::Path;

/// 创建 ONNX Runtime 会话
/// 自动检测可用的执行提供者 (DirectML > CoreML > CPU)
pub fn create_session(model_path: &Path) -> Result<Session, crate::error::InferenceError> {
    if !model_path.exists() {
        return Err(crate::error::InferenceError::ModelNotFound {
            path: model_path.display().to_string(),
        });
    }

    Session::builder()
        .and_then(|mut b| b.commit_from_file(model_path))
        .map_err(|e| crate::error::InferenceError::OrtError(format!("{:?}", e)))
}

/// 查询可用的硬件加速提供者
pub fn available_providers() -> Vec<String> {
    // DirectML (Windows), CoreML (macOS), CUDA, CPU
    vec!["CPU".to_string()] // 基础实现
}
```

#### [NEW] `crates/pdf_agent_inference/src/image_preprocess.rs`

图像预处理管道（从 layout_predictor.rs 提取）：

```rust
use image::{DynamicImage, RgbImage};
use ndarray::Array4;

/// ImageNet 归一化参数
pub const IMAGENET_MEAN: [f32; 3] = [0.485, 0.456, 0.406];
pub const IMAGENET_STD: [f32; 3] = [0.229, 0.224, 0.225];

/// 将原始字节解码为 RGB 图像
pub fn decode_image(raw_bytes: &[u8]) -> Result<RgbImage, crate::error::InferenceError> {
    image::load_from_memory(raw_bytes)
        .map(|d| d.to_rgb8())
        .map_err(|e| crate::error::InferenceError::ImageError(format!("{}", e)))
}

/// 缩放图像到指定尺寸
pub fn resize_image(img: &RgbImage, target_w: u32, target_h: u32) -> RgbImage {
    image::imageops::resize(img, target_w, target_h, image::imageops::FilterType::Triangle)
}

/// ImageNet 归一化 + 转换为 NCHW 张量
pub fn normalize_to_nchw(
    img: &RgbImage,
    target_h: u32,
    target_w: u32,
) -> Array4<f32> {
    let mut array = Array4::<f32>::zeros((1, 3, target_h as usize, target_w as usize));
    for y in 0..target_h {
        for x in 0..target_w {
            let pixel = img.get_pixel(x, y);
            array[[0, 0, y as usize, x as usize]] = ((pixel[0] as f32 / 255.0) - IMAGENET_MEAN[0]) / IMAGENET_STD[0];
            array[[0, 1, y as usize, x as usize]] = ((pixel[1] as f32 / 255.0) - IMAGENET_MEAN[1]) / IMAGENET_STD[1];
            array[[0, 2, y as usize, x as usize]] = ((pixel[2] as f32 / 255.0) - IMAGENET_MEAN[2]) / IMAGENET_STD[2];
        }
    }
    array
}
```

#### [NEW] `crates/pdf_agent_inference/src/tensor.rs`

张量工具函数：

```rust
/// 从 ONNX 输出提取 argmax 类别矩阵
pub fn argmax_2d(data: &[f32], num_classes: usize, height: usize, width: usize) -> Vec<Vec<usize>> {
    let mut result = vec![vec![0usize; width]; height];
    for y in 0..height {
        for x in 0..width {
            let mut max_val = f32::NEG_INFINITY;
            let mut max_class = 0;
            for c in 0..num_classes {
                let idx = c * height * width + y * width + x;
                if data[idx] > max_val {
                    max_val = data[idx];
                    max_class = c;
                }
            }
            result[y][x] = max_class;
        }
    }
    result
}

/// 从 argmax 矩阵中提取连通区域的边界框
pub fn extract_bounding_boxes(
    class_map: &[Vec<usize>],
    target_class: usize,
    scale_x: f64,
    scale_y: f64,
) -> Vec<(f64, f64, f64, f64)> {
    // 使用连通组件分析或网格扫描提取 bbox
    // 返回 (x0, y0, x1, y1) 列表
    vec![]
}
```

#### [NEW] `crates/pdf_agent_inference/src/types/mod.rs`

```rust
pub mod layout_box;
pub mod detection_box;
pub mod recognition_result;
```

#### [NEW] `crates/pdf_agent_inference/src/types/layout_box.rs`

```rust
use serde::{Serialize, Deserialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutBox {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub class_id: usize,
    pub class_name: String,
    pub confidence: f32,
}

/// Segformer 类别映射
pub fn class_name(class_id: usize) -> &'static str {
    match class_id {
        0 => "Blank",
        1 => "Caption",
        2 => "Footnote",
        3 => "Formula",
        4 => "List-item",
        5 => "Page-footer",
        6 => "Page-header",
        7 => "Picture",
        8 => "Section-header",
        9 => "Table",
        10 => "Text",
        11 => "Title",
        _ => "Unknown",
    }
}
```

#### [NEW] `crates/pdf_agent_inference/src/types/detection_box.rs`

```rust
use serde::{Serialize, Deserialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectionBox {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub confidence: f32,
    pub label: DetectionLabel,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DetectionLabel {
    TextLine,
    Figure,
    Table,
    Formula,
}
```

#### [NEW] `crates/pdf_agent_inference/src/types/recognition_result.rs`

```rust
use serde::{Serialize, Deserialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecognitionResult {
    pub text: String,
    pub confidence: f32,
    pub char_boxes: Vec<CharBox>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharBox {
    pub character: String,
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}
```

#### 预测器补全

| 文件 | 状态 | 说明 |
|------|------|------|
| `predictors/layout_predictor.rs` | REFACTOR | 提取预处理到 `image_preprocess.rs`，提取后处理到 `tensor.rs` |
| `predictors/ocr_predictor.rs` | REFACTOR | 同上 |
| [NEW] `predictors/detection_predictor.rs` | NEW | 目标检测（文本行/图表/公式区域检测） |
| [NEW] `predictors/ocr_error_predictor.rs` | NEW | OCR 错误检测模型（判断 native text 是否可靠） |
| [NEW] `predictors/recognition_predictor.rs` | NEW | 文字识别（给定裁剪区域，输出文字） |

---

## 3. PDF 模块增强

#### [NEW] `crates/pdf_agent_pdf/src/page_image.rs`

页面图像数据结构和格式转换：

```rust
/// 页面图像 DPI 枚举
pub enum RenderDpi {
    /// 96 DPI — Layout 检测用
    Layout = 96,
    /// 150 DPI — UI 预览用
    Preview = 150,
    /// 192 DPI — OCR 识别用
    Ocr = 192,
}

/// 从 PageImage 转换为 iced::widget::image::Handle
pub fn page_image_to_iced_handle(image: &PageImage) -> iced::widget::image::Handle {
    iced::widget::image::Handle::from_pixels(
        image.width,
        image.height,
        image.bytes.clone(),
    )
}
```

#### [NEW] `crates/pdf_agent_pdf/src/page_cache.rs`

页面渲染缓存（LRU 策略）：

```rust
use std::collections::HashMap;
use pdf_agent_core::providers::traits::PageImage;

pub struct PageCache {
    cache: HashMap<(usize, u32), PageImage>,  // (page_index, dpi) -> PageImage
    max_entries: usize,                        // 默认 5
    access_order: Vec<(usize, u32)>,
}

impl PageCache {
    pub fn new(max_entries: usize) -> Self;
    pub fn get(&mut self, page_index: usize, dpi: u32) -> Option<&PageImage>;
    pub fn insert(&mut self, page_index: usize, dpi: u32, image: PageImage);
    pub fn invalidate(&mut self, page_index: usize);
    pub fn clear(&mut self);
    pub fn memory_usage_bytes(&self) -> usize;
}
```

#### [NEW] `crates/pdf_agent_pdf/src/text_normalizer.rs`

文本规范化处理器：

```rust
/// 规范化 PDF 提取的原始文本
pub fn normalize_text(raw: &str) -> String {
    raw
        // 替换 PDF 特殊连字符
        .replace('\u{00AD}', "-")  // SOFT HYPHEN
        .replace('\u{2010}', "-")  // HYPHEN
        .replace('\u{2011}', "-")  // NON-BREAKING HYPHEN
        .replace('\u{2012}', "-")  // FIGURE DASH
        .replace('\u{2013}', "–")  // EN DASH
        .replace('\u{2014}', "—")  // EM DASH
        // 替换 PDF 特殊引号
        .replace('\u{201C}', "\"") // LEFT DOUBLE QUOTATION
        .replace('\u{201D}', "\"") // RIGHT DOUBLE QUOTATION
        .replace('\u{2018}', "'")  // LEFT SINGLE QUOTATION
        .replace('\u{2019}', "'")  // RIGHT SINGLE QUOTATION
        // 规范化空白字符
        .replace('\u{00A0}', " ")  // NO-BREAK SPACE
        .replace('\u{2003}', " ")  // EM SPACE
        .replace('\u{2002}', " ")  // EN SPACE
        // 合并连续空格
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// 检测文本是否为乱码（CID 编码未解析）
pub fn is_garbled(text: &str) -> bool {
    let total_chars = text.chars().count();
    if total_chars == 0 { return true; }
    let replacement_count = text.chars().filter(|c| *c == '\u{FFFD}').count();
    let control_count = text.chars().filter(|c| c.is_control() && *c != '\n' && *c != '\r').count();
    (replacement_count + control_count) as f64 / total_chars as f64 > 0.3
}
```

---

## 4. Storage 模块补全

#### [NEW] `migrations/0001_init.sql`

```sql
CREATE TABLE IF NOT EXISTS jobs (
    id TEXT PRIMARY KEY,
    file_path TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    progress_stage TEXT NOT NULL DEFAULT 'Idle',
    current_page INTEGER NOT NULL DEFAULT 0,
    total_pages INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    error_message TEXT
);

CREATE TABLE IF NOT EXISTS documents (
    id TEXT PRIMARY KEY,
    job_id TEXT NOT NULL,
    file_path TEXT NOT NULL,
    markdown_content TEXT NOT NULL,
    version_id INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    FOREIGN KEY(job_id) REFERENCES jobs(id)
);

CREATE TABLE IF NOT EXISTS quotas (
    date TEXT PRIMARY KEY,
    tokens_used INTEGER NOT NULL DEFAULT 0,
    limit_threshold INTEGER NOT NULL DEFAULT 50000
);
```

#### [NEW] `migrations/0002_settings.sql`

```sql
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);
```

#### [NEW] `crates/pdf_agent_storage/src/migrations.rs`

```rust
use rusqlite::Connection;

const MIGRATIONS: &[(&str, &str)] = &[
    ("0001_init", include_str!("../../migrations/0001_init.sql")),
    ("0002_settings", include_str!("../../migrations/0002_settings.sql")),
];

pub fn run_migrations(conn: &Connection) -> Result<(), Box<dyn std::error::Error>> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS _migrations (
            name TEXT PRIMARY KEY,
            applied_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
        );"
    )?;

    for (name, sql) in MIGRATIONS {
        let already_applied: bool = conn.query_row(
            "SELECT COUNT(*) > 0 FROM _migrations WHERE name = ?",
            [name],
            |row| row.get(0),
        )?;
        if !already_applied {
            conn.execute_batch(sql)?;
            conn.execute("INSERT INTO _migrations (name) VALUES (?)", [name])?;
        }
    }
    Ok(())
}
```

#### [NEW] `crates/pdf_agent_storage/src/models/job_record.rs`

```rust
use serde::{Serialize, Deserialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobRecord {
    pub id: String,
    pub file_path: String,
    pub status: String,
    pub progress_stage: String,
    pub current_page: i64,
    pub total_pages: i64,
    pub created_at: String,
    pub updated_at: String,
    pub error_message: Option<String>,
}
```

#### [NEW] `crates/pdf_agent_storage/src/models/document_record.rs`

```rust
use serde::{Serialize, Deserialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentRecord {
    pub id: String,
    pub job_id: String,
    pub file_path: String,
    pub markdown_content: String,
    pub version_id: i64,
    pub created_at: String,
}
```

#### [NEW] `crates/pdf_agent_storage/src/models/settings_record.rs`

```rust
use serde::{Serialize, Deserialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsRecord {
    pub key: String,
    pub value: String,
    pub updated_at: String,
}
```

#### [NEW] `crates/pdf_agent_storage/src/repositories/settings_repository.rs`

```rust
use crate::db::DbConnection;
use crate::models::settings_record::SettingsRecord;

impl DbConnection {
    pub fn get_setting(&self, key: &str) -> Result<Option<String>, crate::error::StorageError>;
    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), crate::error::StorageError>;
    pub fn get_all_settings(&self) -> Result<Vec<SettingsRecord>, crate::error::StorageError>;
}
```

#### [NEW] `crates/pdf_agent_storage/src/repositories/quota_repository.rs`

```rust
use crate::db::DbConnection;

impl DbConnection {
    /// 获取指定日期的 Token 使用量和限额
    pub fn get_quota(&self, date: &str) -> Result<(i64, i64), crate::error::StorageError>;
    /// 获取最近 N 天的使用趋势
    pub fn get_usage_trend(&self, days: usize) -> Result<Vec<(String, i64)>, crate::error::StorageError>;
}
```

---

## 5. Core 模块补全

### 5.1 Builders 拆分

当前 `document_builder.rs` 承载了 OCR 降级和 Layout 检测的逻辑。按设计文档拆分为：

| 文件 | 职责 | 优先级 |
|------|------|--------|
| [REFACTOR] `document_builder.rs` | 仅做顶层编排，调用其他 Builder | P2 |
| [NEW] `layout_builder.rs` | 调用 LayoutService，获取 Block 列表 | P2 |
| [NEW] `line_builder.rs` | 将 native text lines 按 Y 坐标分组归并 | P2 |
| [NEW] `ocr_builder.rs` | 判断是否需要 OCR，调用 OcrService | P2 |
| [NEW] `structure_builder.rs` | 将 Lines 分配到 Layout Blocks，处理剩余 Lines | P2 |

### 5.2 Extractors 补全

| 文件 | 职责 | 优先级 |
|------|------|--------|
| [NEW] `extractors/traits.rs` | `trait SchemaExtractor { fn extract(&self, document: &Document) -> Result<Value>; }` | P3 |
| [NEW] `extractors/schema_extractor.rs` | 从 Document AST 提取结构化 JSON Schema（用于 RAG） | P3 |

### 5.3 Runtime 扩展

| 文件 | 职责 | 优先级 |
|------|------|--------|
| [NEW] `runtime/worker_pool.rs` | 管理后台 Tokio worker 线程数量和优先级 | P3 |
| [NEW] `runtime/progress_reporter.rs` | 统一的进度上报接口（消除 send_progress 闭包） | P2 |

### 5.4 Schema 扩展

| 文件 | 职责 | 优先级 |
|------|------|--------|
| [NEW] `schema/table.rs` | Table 结构体（rows, cols, cells, merged_cells） | P2 |
| [NEW] `schema/equation.rs` | Equation 结构体（raw_text, latex, confidence） | P3 |

### 5.5 Config 拆分

| 文件 | 职责 | 优先级 |
|------|------|--------|
| [NEW] `config/app_config.rs` | 窗口大小、主题、最近文件列表 | P3 |
| [NEW] `config/model_config.rs` | 模型路径、DPI 参数、阈值 | P3 |
| [REFACTOR] `config/mod.rs` → `config/pipeline_config.rs` | 保留现有内容但改名 | P3 |

---

## 6. App 体验增强功能

### 6.1 文件拖放 (Drag & Drop)

**涉及文件：** `crates/pdf_agent_app/src/app.rs`、`screens/main_tab.rs`

**实现方案：** 使用 iced 的 `subscription::events` 监听 `Event::Window(window::Event::FileDropped(path))`

**消息：** `Message::FileDropped(PathBuf)` → 触发 `PdfLoaded` 流程

### 6.2 左右面板滚动同步

**涉及文件：** `panes/pdf_pane.rs`、`panes/markdown_pane.rs`、`state/preview_state.rs`

**实现方案：**
1. 左侧翻页 → 右侧定位到对应页的 Markdown section
2. 基于 `<!-- Page N -->` 注释标记建立页码映射
3. MVP：仅做页码级同步，不做像素级滚动同步

### 6.3 可折叠日志控制台

**涉及文件：** [NEW] `crates/pdf_agent_app/src/panes/log_pane.rs`

**实现方案：** 使用 `tracing` subscriber 将日志写入 `Arc<Mutex<Vec<LogEntry>>>`，UI 层每 200ms 拉取最新日志渲染

### 6.4 智能费用预估

**涉及文件：** `components/status_bar.rs`、[NEW] `crates/pdf_agent_core/src/pipeline/cost_estimator.rs`

**算法：**
```text
estimated_llm_calls = pages_with_ocr_failure * 0.3 + table_count * 0.5
estimated_tokens = (avg_page_chars * pages * 2) / 4
estimated_cost = estimated_tokens * price_per_token
```

### 6.5 页面范围转换

**涉及文件：** `config/mod.rs`、`pipeline/converter.rs`

**新增配置：**
```rust
pub enum PageRange {
    All,
    Current(usize),
    Custom(Vec<(usize, usize)>),  // [(start, end), ...]
}
```

**解析规则：** `"1-5, 8, 10-12"` → `[(0,4), (7,7), (9,11)]`

### 6.6 窗口大小记忆

**涉及文件：** `crates/pdf_agent_app/src/main.rs`

**实现方案：** 退出时将窗口尺寸和位置写入 `settings.toml`，启动时读取恢复

---

## 7. 跨平台构建

### 7.1 构建矩阵

| 平台 | 工具链 | 特殊依赖 | 备注 |
|------|--------|----------|------|
| Windows x86_64 | `stable-x86_64-pc-windows-msvc` | pdfium.dll | 主要目标平台 |
| macOS arm64 | `stable-aarch64-apple-darwin` | libpdfium.dylib | Apple Silicon |
| macOS x86_64 | `stable-x86_64-apple-darwin` | libpdfium.dylib | Intel Mac |
| Linux x86_64 | `stable-x86_64-unknown-linux-gnu` | libpdfium.so | CI/Server 环境 |

### 7.2 打包脚本

```bash
# Windows
cargo build --release --target x86_64-pc-windows-msvc
# 将 pdfium.dll 和 models/ 目录一并打包

# macOS
cargo build --release --target aarch64-apple-darwin
# 使用 cargo-bundle 生成 .app 包
```

---

## 8. 执行顺序

| 序号 | 任务 | 预计工作量 | 优先级 | 依赖 |
|------|------|-----------|--------|------|
| E.1 | SQL migrations + 数据模型类型 | 3h | P1 | 无 |
| E.2 | Storage repositories 补全 | 3h | P1 | E.1 |
| E.3 | Inference 模块拆分 (error, image_preprocess, tensor, ort_session) | 4h | P1 | 无 |
| E.4 | ModelManager + 懒加载 | 4h | P1 | E.3 |
| E.5 | Inference types 目录补全 | 2h | P2 | E.3 |
| E.6 | PDF page_cache + text_normalizer + page_image | 4h | P2 | 无 |
| E.7 | Core builders 拆分 | 4h | P2 | 无 |
| E.8 | Core schema 扩展 (table.rs, equation.rs) | 2h | P2 | 无 |
| E.9 | Core extractors 补全 | 3h | P3 | E.8 |
| E.10 | Core runtime 扩展 (worker_pool, progress_reporter) | 3h | P3 | 无 |
| E.11 | Core config 拆分 | 2h | P3 | 无 |
| E.12 | App 文件拖放 | 2h | P2 | 无 |
| E.13 | App 滚动同步 | 4h | P3 | 无 |
| E.14 | App 日志面板 | 3h | P3 | 无 |
| E.15 | App 费用预估 | 2h | P3 | 无 |
| E.16 | App 页面范围转换 | 2h | P2 | 无 |
| E.17 | App 窗口记忆 | 1h | P3 | E.2 |
| E.18 | README 完善 (安装/使用/截图) | 2h | P2 | 无 |
| E.19 | 跨平台构建脚本 | 4h | P3 | 全部 |

**总预计工作量：约 54h（7-8 个工作日）**

---

## 9. 验收标准

- [ ] `cargo check --workspace` 通过
- [ ] `cargo test --workspace` 全部通过
- [ ] ONNX 模型加载 → 推理 → 释放全链路可用（至少 Layout 模型）
- [ ] SQL migrations 自动执行，schema 正确创建
- [ ] 页面缓存 LRU 策略有效（内存不超限）
- [ ] 文件拖放到窗口可自动加载 PDF
- [ ] `cargo build --release` 在目标平台编译通过
- [ ] README 包含安装、运行、功能说明
