use crate::image_preprocess::{decode_image, normalize_ctc_line_nchw};
use crate::model_manager::ModelManager;
use crate::postprocess::ctc_greedy_decode;
use crate::types::recognition_result::RecognitionResult;
use image::RgbImage;
use ort::value::Value;
use pdf_agent_core::config::ModelConfig;
use pdf_agent_core::schema::bbox::BBox;
use std::sync::Arc;

pub struct RecognitionPredictor {
    manager: Arc<ModelManager>,
}

impl RecognitionPredictor {
    pub fn new() -> Self {
        Self::with_manager(Arc::new(ModelManager::from_config(ModelConfig::default())))
    }

    pub fn with_manager(manager: Arc<ModelManager>) -> Self {
        Self { manager }
    }

    pub fn recognize_crop(&self, crop_image: &[u8]) -> RecognitionResult {
        if crop_image.is_empty() {
            return RecognitionResult {
                text: String::new(),
                confidence: 1.0,
                char_boxes: vec![],
            };
        }

        match decode_image(crop_image) {
            Ok(rgb) => {
                let bbox = BBox::new(0.0, 0.0, rgb.width() as f64, rgb.height() as f64);
                self.recognize_rgb_crop(&rgb, &bbox)
            }
            Err(_) => RecognitionResult {
                text: String::new(),
                confidence: 0.0,
                char_boxes: vec![],
            },
        }
    }

    /// Runs single-pass lightweight CTC recognition (e.g., PP-OCRv5 `[1, 3, 48, W]` -> `[1, T, V]`),
    /// avoiding heavy autoregressive encoder-decoder loops without KV cache.
    pub fn recognize_rgb_crop(&self, crop: &RgbImage, line_bbox: &BBox) -> RecognitionResult {
        if crop.width() == 0 || crop.height() == 0 {
            return RecognitionResult {
                text: String::new(),
                confidence: 0.0,
                char_boxes: vec![],
            };
        }

        let dict = self.manager.get_ocr_dictionary();

        let mut lock = match self.manager.get_recognition_session() {
            Ok(guard) => guard,
            Err(_) => {
                return RecognitionResult {
                    text: String::new(),
                    confidence: 0.0,
                    char_boxes: vec![],
                }
            }
        };

        let (session, _) = match &mut *lock {
            Some(pair) => pair,
            None => {
                return RecognitionResult {
                    text: String::new(),
                    confidence: 0.0,
                    char_boxes: vec![],
                }
            }
        };

        let input_array = normalize_ctc_line_nchw(crop, 48, 1600);
        let input_value = match Value::from_array(input_array) {
            Ok(v) => v,
            Err(_) => {
                return RecognitionResult {
                    text: String::new(),
                    confidence: 0.0,
                    char_boxes: vec![],
                }
            }
        };

        let outputs = match session.run(ort::inputs![input_value]) {
            Ok(o) => o,
            Err(_) => {
                return RecognitionResult {
                    text: String::new(),
                    confidence: 0.0,
                    char_boxes: vec![],
                }
            }
        };

        let output_tensor = match outputs[0].try_extract_tensor::<f32>() {
            Ok(t) => t,
            Err(_) => {
                return RecognitionResult {
                    text: String::new(),
                    confidence: 0.0,
                    char_boxes: vec![],
                }
            }
        };

        let shape_slice: &[i64] = &*output_tensor.0;
        let data: &[f32] = output_tensor.1;

        if shape_slice.len() < 3 {
            return RecognitionResult {
                text: String::new(),
                confidence: 0.0,
                char_boxes: vec![],
            };
        }

        let time_steps = shape_slice[1].max(0) as usize;
        let vocab_size = shape_slice[2].max(0) as usize;

        ctc_greedy_decode(data, time_steps, vocab_size, &dict, line_bbox)
    }

    pub fn release_session(&self) {
        self.manager.release_ocr_session();
    }
}

impl Default for RecognitionPredictor {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_recognition_predictor() {
        let predictor = RecognitionPredictor::new();
        let res = predictor.recognize_crop(&[]);
        assert_eq!(res.confidence, 1.0);
    }
}
