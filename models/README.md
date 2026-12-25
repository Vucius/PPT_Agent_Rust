# Local ONNX Models

Do **not** commit binary `.onnx` or `.onnx.data` weights into Git.

## Model Directory Resolution Order

`ModelConfig::resolve_models_dir()` locates model files in the following priority order:

1. Explicit `ModelConfig::models_dir` setting
2. `PDF_AGENT_MODELS_DIR` (or `PPT_AGENT_MODELS_DIR`) environment variable
3. OS standard application data directory (if present):
   - macOS: `~/Library/Application Support/pdf-agent-rust/models`
   - Windows: `%LOCALAPPDATA%\pdf-agent-rust\models`
   - Linux: `$XDG_DATA_HOME/pdf-agent-rust/models` or `~/.local/share/pdf-agent-rust/models`
4. Workspace `./models` fallback

## Expected Lightweight ONNX Layout (Apache 2.0 Recommended)

| Component | Recommended File | Legacy Fallback | Input / Output Convention |
| --- | --- | --- | --- |
| Layout Detection | `layout/pp_doclayout.onnx` | `layout/model.onnx` | `[1, 3, 640, 640]` → `[N, 6]` / `[1, N, 6]` / `[1, 4+C, N]` (or `[1, C, H, W]` segmap) |
| Text-Line Detection | `detection/pp_ocrv5_det.onnx` | `detection/model.onnx` | `[1, 3, H, W]` (stride 32) → `[1, 1, H, W]` DBNet probability map |
| CTC Text Recognition | `recognition/pp_ocrv5_rec.onnx` | `recognition/model.onnx` | `[1, 3, 48, W]` (`[-1, 1]`) → `[1, T, V]` single-pass CTC logits/probs |
| Character Dictionary | `recognition/ppocr_keys.txt` | `recognition/keys.txt` | One UTF-8 character token per line (index `0` reserved for CTC blank) |

Recognition weights are loaded lazily only when native PDF extraction degrades to full-page or regional 192-DPI crop OCR, and dropped immediately after recognition when `lazy_unload_ocr = true`.
