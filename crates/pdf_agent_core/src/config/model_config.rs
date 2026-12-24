use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelConfig {
    pub layout_model_path: String,
    pub ocr_model_path: String,
    pub dpi_layout: u32,
    pub dpi_preview: u32,
    pub dpi_ocr: u32,
}

impl Default for ModelConfig {
    fn default() -> Self {
        Self {
            layout_model_path: "models/layout/model.onnx".to_string(),
            ocr_model_path: "models/recognition/model.onnx".to_string(),
            dpi_layout: 96,
            dpi_preview: 150,
            dpi_ocr: 192,
        }
    }
}
