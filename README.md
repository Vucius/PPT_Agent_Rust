# PPT_Agent_Rust

A high-performance, low-memory PDF document parsing and conversion desktop application written in Rust. Built on a layered pipeline architecture inspired by [Marker](https://github.com/VikParuchuri/marker), it converts PDF files into clean Markdown/JSON/HTML output with optional OCR and LLM-powered correction.

## Features

- **PDF → Markdown / JSON / HTML Conversion** — Extract native text from PDF files and produce well-formatted Markdown, JSON AST, or HTML
- **Side-by-Side Preview** — Compare original PDF rendering with converted output
- **OCR Fallback** — Automatically detect scanned pages and fall back to ONNX-based OCR recognition
- **Layout Detection** — ONNX-based page layout analysis for tables, headings, equations, and images (Segformer 1024×1024)
- **11 Modular Processors** — Debug, Order, TableMerge, Table, Heading, Toc, Equation, List, LineMerge, BlockRelabel, LlmSimpleMeta
- **LLM-Powered Correction** — Select any block and submit natural-language feedback; the app sends context to an LLM and generates a correction patch
- **4 LLM Providers** — OpenAI, Gemini, Anthropic, Ollama, and Mock with automatic default endpoint matching
- **Exponential Backoff Retries** — Resilient HTTP request retries for rate limits (429) and server errors (500/503)
- **Diff Preview** — Review LLM corrections with a before/after diff view before applying
- **Version History** — Full undo/redo with snapshot-based version management
- **Secure API Key Storage** — API keys stored in the OS native keyring (Windows Credential Manager / macOS Keychain)
- **Token Quota Management** — Daily token usage tracking with configurable limits
- **SQLite Migrations** — Automatic database migration runner for jobs, documents, quotas, and settings
- **LRU Page Cache & Text Normalizer** — High performance page rendering cache and PDF character normalization

## Architecture

The project uses a **Cargo Workspace** with 7 crates following a strict dependency hierarchy:

```text
pdf_agent_app       — iced desktop GUI shell
pdf_agent_core      — Core document conversion pipeline engine
pdf_agent_pdf       — PDF reading, rendering, LRU cache, and native text extraction
pdf_agent_inference  — Local ONNX Runtime inference (Layout + OCR + Predictors)
pdf_agent_llm       — LLM API adapters (OpenAI, Gemini, Anthropic, Ollama, Prompt Templates, Retries)
pdf_agent_storage   — SQLite database + OS keyring integration + SQL Migrations
pdf_agent_cli       — Command-line debugging interface
```

**Core Design Principle**: *"PDF conversion engine + desktop shell"*, not *"desktop project with PDF features"*.

```text
iced   → interaction
core   → pipeline flow
pdf    → file I/O
inference → models
llm    → enhancement
storage → state
cli    → debugging
```

## Prerequisites

- **Rust** ≥ 1.75 (edition 2021)
- **PDFium** dynamic library — required by `pdfium-render` for PDF rendering
  - Windows: `pdfium.dll` in PATH or alongside the executable
  - macOS: `libpdfium.dylib`
  - Linux: `libpdfium.so`
- **ONNX Runtime** — required for real Layout/OCR model inference

## Quick Start

### Build

```bash
# Clone the repository
git clone <repo-url>
cd PPT_Agent_Rust

# Build all workspace members
cargo build

# Build in release mode
cargo build --release
```

### Run the Desktop App

```bash
cargo run -p pdf_agent_app
```

### Run the CLI

```bash
cargo run -p pdf_agent_cli -- --input sample.pdf --output output.md
```

### Run Workspace Tests

```bash
cargo test --workspace
```

## Project Structure

```text
PPT_Agent_Rust/
├── Cargo.toml                  # Workspace configuration
├── README.md                   # Project overview & documentation
├── LICENSE                     # Apache 2.0
├── execution_plan.md           # Technical execution plan
├── marker_analysis.md          # Marker Python architecture analysis
├── AGENTS.md                   # Agent workspace context and rules
│
├── docs/
│   ├── roadmap.md              # Development roadmap v2.0
│   ├── phase-d-execution-plan.md # Phase D detailed execution plan
│   ├── phase-e-execution-plan.md # Phase E detailed execution plan
│   ├── ui-interaction-spec.md  # UI/UX interaction specification
│   ├── client-detailed-design.md # Client detailed design document
│   ├── api-contracts.md        # Interface definitions & API contracts
│   ├── architecture.md         # Architecture overview
│   ├── pipeline.md             # Pipeline details
│   └── data-model.md           # Data model schema
│
├── crates/
│   ├── pdf_agent_app/          # iced desktop GUI
│   ├── pdf_agent_core/         # Core pipeline engine
│   ├── pdf_agent_pdf/          # PDF physical layer
│   ├── pdf_agent_inference/    # ONNX inference & predictors
│   ├── pdf_agent_llm/          # LLM service adapters & prompt templates
│   ├── pdf_agent_storage/      # SQLite + Keyring + migrations
│   └── pdf_agent_cli/          # CLI tool
│
├── models/                     # Local ONNX model files
├── migrations/                 # SQLite schema migrations (0001_init.sql, 0002_settings.sql)
├── assets/                     # Icons, fonts, samples
└── tests/                      # Integration test fixtures & end-to-end tests
```

## Document Pipeline

The conversion pipeline follows a `Provider → Builder → Processors → Renderer` flow:

```text
1. PdfProvider reads PDF → extracts native text + renders page images
2. TextDocumentBuilder constructs Document AST (Document → Page → Block → Line → Span → Char) via LayoutBuilder, LineBuilder, OcrBuilder, StructureBuilder
3. 11 Processors refine the AST:
   ├── DebugProcessor            — initial state debugging
   ├── OrderProcessor            — reading order reordering
   ├── TableMergeProcessor       — cross-page table merging
   ├── TableProcessor            — detect and format tables
   ├── HeadingProcessor          — infer heading levels from font size
   ├── TocProcessor              — table of contents generation
   ├── EquationProcessor         — LaTeX equation unwrapping
   ├── ListProcessor             — detect and merge list items
   ├── LineMergeProcessor        — merge adjacent continuation lines
   ├── BlockRelabelProcessor     — secondary block classification
   └── LlmSimpleMetaProcessor    — LLM meta batch processing
4. Renderer (Markdown / JSON / HTML) produces final output
```

## Configuration

### LLM Settings

The app supports multiple LLM providers. Configure via the Settings tab:

| Setting       | Default                        | Description                     |
| ------------- | ------------------------------ | ------------------------------- |
| Provider      | `mock`                         | mock / openai / gemini / anthropic / ollama |
| Model         | `gpt-4o-mini`                  | Model name                      |
| Base URL      | `https://api.openai.com/v1`    | API endpoint                    |
| Daily Limit   | `50000`                        | Max tokens per day              |

### OCR Mode

| Mode     | Behavior                                              |
| -------- | ----------------------------------------------------- |
| `auto`   | Try native text first; fall back to OCR if empty      |
| `always` | Force OCR on all pages                                |
| `never`  | Native text only; skip OCR entirely                   |

## Development Status

| Phase | Description                          | Status      |
| ----- | ------------------------------------ | ----------- |
| 1     | PDF native text → Markdown           | ✅ Complete |
| 2     | Page rendering + side-by-side preview | ✅ Complete |
| 3     | Document AST + core processors       | ✅ Complete |
| 4     | OCR inference + Layout detection     | ✅ Complete |
| 5     | LLM patch + Diff + version history   | ✅ Complete |
| A     | App layer componentization refactor  | ✅ Complete |
| B     | Real Diff rendering + file export    | ✅ Complete |
| C     | Processor & Renderer expansion       | ✅ Complete |
| D     | LLM provider expansion + tests       | ✅ Complete |
| E     | Product polish + packaging           | ✅ Complete |

See [docs/roadmap.md](docs/roadmap.md) for the full development roadmap.

## License

Licensed under the Apache License, Version 2.0. See [LICENSE](LICENSE) for details.
