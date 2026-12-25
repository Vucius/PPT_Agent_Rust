# PPT_Agent_Rust

A high-performance, zero-Python cross-platform desktop **PDF → Markdown / JSON / HTML conversion & human-in-the-loop proofreading workbench** written in Rust. Built on a layered pipeline inspired by [Marker](https://github.com/VikParuchuri/marker) with an `iced 0.12` native desktop UI, it pairs native PDF extraction (PDFium C++ primary + `lopdf` fallback) with lightweight **Apache 2.0** ONNX models (`PP-DocLayout-S` + `PP-OCRv5_mobile`) and optional local block-level multimodal LLM patching.

## Features

- **Hybrid Native + Regional OCR Pipeline** — Extracts native text with full CIDFont / ToUnicode CMap / CJK support via PDFium C++ (`lopdf` fallback) and normalizes Kangxi/CJK compatibility radicals; a 3-gate `QualityChecker` (PUA/garbled ratio, line overlap, 96-DPI layout coverage) triggers full-page or **regional 192-DPI crop OCR** only where needed.
- **Lightweight Apache 2.0 ONNX Stack (~25.1 MB Total)** — Auto-discovers `PP-DocLayout-S` (4.69 MB FP32 PicoDet-S, also compatible with `PP-DocLayout-M`/`L`), `PP-OCRv5_mobile_det` (4.60 MB DBNet), `PP-OCRv5_mobile_rec` (15.77 MB SVTR CTC), and 18,383-token CJK+EN dictionary with staggered session unloading (`lazy_unload_ocr`).
- **11 Modular AST Processors + 3 Output Formats** — Column-first recursive XY-Cut reading order (`OrderProcessor`), GFM table reconstruction (`TableProcessor`), cross-page table merge, relative font-size heading detection, equation unwrapping, multi-bullet list splitting, CJK/de-hyphenated line merge, and Markdown / JSON / HTML export.
- **Synchronized Dual-Pane Workbench** — Drag-and-drop PDF loading, bidirectional PDF ↔ Markdown proportional scroll sync, page vs. full-doc Markdown scope toggle, live PDF bounding-box highlights (amber for `needs_review`, blue for selected block), and one-click "Jump to Next Review Block".
- **3-Tier Local Block Correction Loop**:
  1. **Tier-1 Direct Manual Edit** — Zero-latency, zero-cost multiline in-place block editing (`text_editor`) with Undo/Redo.
  2. **Tier-2 Local 192-DPI Re-OCR** — Offline, zero-token single-block crop re-recognition feeding directly into red-green Diff preview.
  3. **Tier-3 Multimodal LLM Patch** — Crops the selected block at 192 DPI with neighboring text context and sends to OpenAI, Gemini, Anthropic, or Ollama with `TokenBucket` rate-limiting, exponential backoff retry (408/429/5xx), daily token quota enforcement, and line-level red-green Diff (`similar`) + 20-step Undo/Redo history.
- **OS-Standard Persistence & Security** — Persists settings, quotas, and job/document history in the OS application data directory (`SQLite`), while storing API keys exclusively in the native OS keyring (macOS Keychain / Windows Credential Manager / Secret Service).

## Architecture

The project uses a **Cargo Workspace** with 7 crates following a strict dependency hierarchy:

```text
pdf_agent_app       — iced 0.12 desktop GUI shell (dual-pane sync, 3-tier block repair, drag-and-drop)
pdf_agent_core      — Core document AST, 3-gate quality checker, 11 processors, MD/JSON/HTML renderers
pdf_agent_pdf       — PDFium C++ primary + lopdf fallback extraction, LRU PageCache, region crop & PNG encoding
pdf_agent_inference — Local ONNX Runtime inference (PP-DocLayout-S/M/L, DBNet, PP-OCRv5 CTC, NMS/unclip postprocess)
pdf_agent_llm       — Multimodal LLM adapters (OpenAI, Gemini, Anthropic, Ollama, Mock) + TokenBucket + Retry
pdf_agent_storage   — SQLite persistence (settings, jobs, documents, quotas) + OS Keyring + SQL migrations
pdf_agent_cli       — Command-line batch & diagnostic conversion tool
```

**Core Design Principle**: *"PDF conversion engine + desktop shell"*, not *"desktop project with PDF features"*.

## Prerequisites

- **Rust** ≥ 1.85 (edition 2021; `Cargo.lock` tracked for reproducible builds)
- **PDFium** dynamic library (auto-discovered from `PDFIUM_DYNAMIC_LIB_PATH`, executable dir, `./`, OS app support `lib/`, or system paths):
  - macOS: `~/Library/Application Support/pdf-agent-rust/lib/libpdfium.dylib`
  - Windows: `%LOCALAPPDATA%\pdf-agent-rust\lib\pdfium.dll`
  - Linux: `~/.local/share/pdf-agent-rust/lib/libpdfium.so`
- **Lightweight ONNX Models** (~25.1 MB total, Apache 2.0) — see [models/README.md](models/README.md) for exact directory layout, upstream repos, and SHA-256 checksums.

## Quick Start

### Build & Test

```bash
# Run clippy & full workspace tests (72 unit + integration tests)
cargo clippy --workspace --all-targets
cargo test --workspace

# Build optimized release binaries
cargo build --release --workspace
```

### Run the Desktop App

```bash
cargo run --release -p pdf_agent_app
```

### Run the CLI

```bash
# Auto mode (native extraction + regional/full-page OCR fallback)
cargo run --release -p pdf_agent_cli -- --input sample.pdf --output output.md --ocr-mode auto --format markdown

# Supported flags: --ocr-mode <auto|always|never> --format <markdown|json|html> --verbose
```

## Verified Benchmark Snapshot (Apple Silicon `arm64`, Release Build)

Measured with `/usr/bin/time -l ./target/release/pdf_agent_cli` across 5 real PDF archetypes using the default auto-discovered Apache 2.0 model stack (`PP-DocLayout-S` 4.69 MB + `PP-OCRv5_mobile` 20.37 MB):

| Sample Archetype | Mode | Wall Time | Peak Memory Footprint | Highlights |
| --- | --- | --- | --- | --- |
| Native English (PDFium only, no ONNX) | `never` | `0.01–0.04s` | `12.5 MB` | Pure native extraction & rendering baseline |
| Native English + Layout (`native_sample.pdf`) | `auto` | `1.64–2.90s` | `445 MB` | Headings + bullet list, 0 OCR triggered |
| Native Chinese 2-Col + Table (`native_chinese_2col.pdf`) | `auto` | `1.53s` | `446 MB` | CIDFont + Kangxi norm + XY-Cut reading order + GFM table |
| Hybrid Native + Scanned Table (`hybrid_sample.pdf`) | `auto` | `2.04s` | `525 MB` | Gate-3 regional 192-DPI crop OCR reconstructs GFM table |
| 100% Scanned Bilingual (`scanned_sample.pdf`) | `auto` | `2.29s` | `725 MB` | Full CN+EN OCR with lazy session release |
| 2-Page Math + PUA Garbled Fallback (`math_and_garbled_sample.pdf`) | `auto` | `2.58s` | `741 MB` | Clean `$$` LaTeX display math + Gate-1 PUA OCR recovery |

> Note: Switching default layout detection from `PP-DocLayout-L-onnx-int8` (32 MB) to `PP-DocLayout-S` (4.69 MB FP32) achieved **2.0x–2.6x speedup** and **43%–65% lower peak memory footprint**. During active ONNX inference on macOS, `libonnxruntime` incurs a ~440 MB baseline runtime/activation peak; OCR sessions are unloaded immediately after inference when `lazy_unload_ocr = true`.

## Project Structure

```text
PPT_Agent_Rust/
├── Cargo.toml                  # Workspace configuration
├── Cargo.lock                  # Reproducible dependency lockfile
├── README.md                   # Project overview & documentation
├── LICENSE                     # Apache License 2.0
├── AGENTS.md                   # Agent workspace context and rules
├── docs/
│   ├── roadmap.md              # Development roadmap v3.0 (Phase 1-E & M1-M5)
│   ├── direction-review-and-improvement-plan.md
│   ├── ui-interaction-spec.md  # UI/UX interaction specification
│   ├── client-detailed-design.md
│   ├── api-contracts.md
│   ├── architecture.md
│   ├── pipeline.md
│   └── data-model.md
├── crates/
│   ├── pdf_agent_app/          # iced 0.12 desktop GUI
│   ├── pdf_agent_core/         # Core pipeline engine + integration tests
│   ├── pdf_agent_pdf/          # PDFium C++ + lopdf physical layer
│   ├── pdf_agent_inference/    # ONNX Runtime inference & postprocessing
│   ├── pdf_agent_llm/          # Multimodal LLM adapters, retry & prompts
│   ├── pdf_agent_storage/      # SQLite + Keyring + migrations
│   └── pdf_agent_cli/          # CLI tool
├── models/README.md            # Model directory conventions & SHA-256 checksums
└── migrations/                 # SQLite schema migrations
```

## Configuration

Configure via the **Settings** tab (persisted to OS standard SQLite storage; API keys saved exclusively in OS Keyring):

| Setting | Default | Description |
| --- | --- | --- |
| OCR Mode | `auto` | `auto` (3-gate hybrid) / `always` (full OCR) / `never` (native only) |
| Output Format | `markdown` | `markdown` / `json` / `html` |
| Page Range | `all` | `all` or custom ranges such as `1-3, 5` |
| Models Directory | Auto | Optional override for local ONNX models directory |
| LLM Provider | `mock` | `mock` / `openai` / `gemini` / `anthropic` / `ollama` |
| Daily Token Limit | `50000` | Daily token quota threshold for Tier-3 LLM patching |

See [docs/roadmap.md](docs/roadmap.md) for the full development roadmap.

## License

Licensed under the Apache License, Version 2.0. See [LICENSE](LICENSE) for details.
