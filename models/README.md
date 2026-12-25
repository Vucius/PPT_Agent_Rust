# Local ONNX Models & PDFium Runtime Setup

Do **not** commit binary `.onnx`, `.onnx.data`, or platform PDFium libraries (`.dylib` / `.dll` / `.so`) into Git.

> **Deprecation Note**: Legacy `convert_models.py` (which exported Surya v1 1.1 GB encoder-decoder weights) is kept only for historical reference and is no longer used. The active pipeline uses official **Apache 2.0** lightweight ONNX models (~25 MB total).

## 1. Model Directory Resolution Order

`ModelConfig::resolve_models_dir()` locates model files in the following priority order:

1. Explicit `ModelConfig::models_dir` setting (configurable in Desktop Settings → Models Directory)
2. `PDF_AGENT_MODELS_DIR` (or `PPT_AGENT_MODELS_DIR`) environment variable
3. OS standard application data directory (if present):
   - **macOS**: `~/Library/Application Support/pdf-agent-rust/models`
   - **Windows**: `%LOCALAPPDATA%\pdf-agent-rust\models`
   - **Linux**: `$XDG_DATA_HOME/pdf-agent-rust/models` or `~/.local/share/pdf-agent-rust/models`
4. Workspace `./models` fallback

## 2. Recommended Apache 2.0 Lightweight Models (~25.1 MB Total)

| Component | Default Relative Path | Size | Upstream Source (Apache 2.0) | SHA-256 |
| --- | --- | --- | --- | --- |
| Layout Detection (Default · Fast) | `layout/pp_doclayout_s.onnx` | 4.69 MB | `m92/pp-doclayout-s-onnx` (`inference.onnx`, 480×480 PicoDet-S) | `5e1c67a1624fcb6073762f7b0f1950144e21b97e7bb74312b41849c961e8ea96` |
| Layout Detection (Optional · High-Acc) | `layout/pp_doclayout.onnx` | 32.03 MB | `Ralutet/PP-DocLayout-L-onnx-int8` (640×640 RT-DETR-L) | — |
| Text-Line Detection | `detection/pp_ocrv5_det.onnx` | 4.60 MB | `PaddlePaddle/PP-OCRv5_mobile_det_onnx` (`inference.onnx`, DBNet) | `a431985659dc921974177a95adcfbb90fd9e51989a5e04d70d0b75f597b6e61d` |
| CTC Text Recognition | `recognition/pp_ocrv5_rec.onnx` | 15.77 MB | `PaddlePaddle/PP-OCRv5_mobile_rec_onnx` (`inference.onnx`, SVTR-LCNet) | `da72dc72ca4dc220df0dfde68c1dedc31c58d3e76a25871122e5056227d50092` |
| Character Dictionary | `recognition/ppocr_keys.txt` | 73 KB | Extracted from `PP-OCRv5_mobile_rec_onnx/inference.yml` (`character_dict`, 18,383 tokens) | `d1979e9f794c464c0d2e0b70a7fe14dd978e9dc644c0e71f14158cdf8342af1b` |

### Input / Output Conventions

- **`PP-DocLayout-S` / `M`** (2-input PicoDet-GFL): `image` `[1, 3, 480, 480]` (or `640×640`) ImageNet RGB + `scale_factor` `[1, 2]` → `[N, 6]` (`class_id, score, x0, y0, x1, y1`)
- **`PP-DocLayout-L`** (3-input RT-DETR): `im_shape` `[1, 2]` + `image` `[1, 3, 640, 640]` `[0, 1]` RGB + `scale_factor` `[1, 2]` → `[N, 6]`
- **`PP-OCRv5_mobile_det`**: `[1, 3, H, W]` (stride 32, BGR ImageNet) → `[1, 1, H, W]` DBNet probability map
- **`PP-OCRv5_mobile_rec`**: `[1, 3, 48, W]` (BGR `[-1, 1]`, dynamic width) → `[1, T, 18385]` single-pass CTC logits (`0` = blank, `1..=18383` = `ppocr_keys.txt`, `18384` = space)

Sessions are staggered and unloaded on demand when `lazy_unload_ocr = true` so Layout, Detection, and Recognition weights do not overlap in RAM.

## 3. PDFium Native Library Placement

`pdf_agent_pdf` automatically discovers PDFium in this order:
1. `PDFIUM_DYNAMIC_LIB_PATH` environment variable (file or directory)
2. Same directory as the executable / current working directory (`./`)
3. OS standard application data library directory:
   - **macOS**: `~/Library/Application Support/pdf-agent-rust/lib/libpdfium.dylib`
   - **Windows**: `%LOCALAPPDATA%\pdf-agent-rust\lib\pdfium.dll`
   - **Linux**: `~/.local/share/pdf-agent-rust/lib/libpdfium.so`
4. System library search paths (`/opt/homebrew/lib`, `/usr/local/lib`, etc.)

You can verify live readiness of PDFium and all 4 ONNX assets directly inside the Desktop App **Settings → Local Runtime & Models Status** panel.
