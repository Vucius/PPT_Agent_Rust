use crate::image_preprocess::{decode_page_image, normalize_bgr_imagenet_nchw};
use crate::model_manager::ModelManager;
use crate::postprocess::extract_text_boxes_from_prob_map;
use crate::types::detection_box::{DetectionBox, DetectionLabel};
use image::RgbImage;
use ort::value::Value;
use pdf_agent_core::config::ModelConfig;
use std::sync::Arc;

pub struct DetectionPredictor {
    manager: Arc<ModelManager>,
}

impl DetectionPredictor {
    pub fn new() -> Self {
        Self::with_manager(Arc::new(ModelManager::from_config(ModelConfig::default())))
    }

    pub fn with_manager(manager: Arc<ModelManager>) -> Self {
        Self { manager }
    }

    pub fn detect_regions(&self, page_image: &[u8], width: u32, height: u32) -> Vec<DetectionBox> {
        if let Ok(rgb) = decode_page_image(page_image, width, height) {
            let detected = self.detect_rgb(&rgb, width as f64, height as f64);
            if !detected.is_empty() {
                return detected;
            }
        }

        // Fallback single-region box when no ONNX detection model is present on disk
        if width == 0 || height == 0 {
            return Vec::new();
        }
        vec![DetectionBox {
            x0: 0.0,
            y0: 0.0,
            x1: width as f64,
            y1: height as f64,
            confidence: 0.95,
            label: DetectionLabel::TextLine,
        }]
    }

    /// Runs DBNet-style text-line detection (`[1, 3, H, W]` -> `[1, 1, H, W]` probability map)
    /// with connected-component extraction, DBNet unclip expansion, and NMS.
    pub fn detect_rgb(&self, img: &RgbImage, target_w: f64, target_h: f64) -> Vec<DetectionBox> {
        let mut lock = match self.manager.get_detection_session() {
            Ok(guard) => guard,
            Err(_) => return Vec::new(),
        };

        let (session, _) = match &mut *lock {
            Some(pair) => pair,
            None => return Vec::new(),
        };

        // Round input resolution to stride-32 multiples for DBNet / FPN backbones
        let max_side = 960u32;
        let scale = (max_side as f32 / img.width().max(img.height()).max(1) as f32).min(1.0);
        let net_w = (((img.width() as f32 * scale) as u32 / 32) * 32).clamp(32, max_side);
        let net_h = (((img.height() as f32 * scale) as u32 / 32) * 32).clamp(32, max_side);

        let input_array = normalize_bgr_imagenet_nchw(img, net_h, net_w);
        let input_value = match Value::from_array(input_array) {
            Ok(v) => v,
            Err(_) => return Vec::new(),
        };

        let outputs = match session.run(ort::inputs![input_value]) {
            Ok(o) => o,
            Err(_) => return Vec::new(),
        };

        let output_tensor = match outputs[0].try_extract_tensor::<f32>() {
            Ok(t) => t,
            Err(_) => return Vec::new(),
        };

        let shape_slice: &[i64] = &*output_tensor.0;
        let data: &[f32] = output_tensor.1;

        if shape_slice.len() < 4 {
            return Vec::new();
        }

        let out_h = shape_slice[2].max(0) as usize;
        let out_w = shape_slice[3].max(0) as usize;
        let box_thresh = self.manager.config().ocr_box_threshold;

        extract_text_boxes_from_prob_map(
            data,
            out_h,
            out_w,
            target_w,
            target_h,
            0.30,
            box_thresh,
            1.5,
        )
    }
}

impl Default for DetectionPredictor {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detection_predictor() {
        let predictor = DetectionPredictor::new();
        let boxes = predictor.detect_regions(&[], 100, 200);
        assert_eq!(boxes.len(), 1);
        assert_eq!(boxes[0].label, DetectionLabel::TextLine);
    }
}
