use crate::image_preprocess::{crop_region_rgb, decode_page_image};
use crate::model_manager::ModelManager;
use crate::predictors::{DetectionPredictor, RecognitionPredictor};
use pdf_agent_core::config::ModelConfig;
use pdf_agent_core::providers::traits::OcrProvider;
use pdf_agent_core::schema::bbox::BBox;
use pdf_agent_core::schema::char::Char;
use pdf_agent_core::schema::line::Line;
use pdf_agent_core::schema::span::Span;
use std::sync::Arc;

/// Unified lightweight OCR predictor composing DBNet text-line detection (`DetectionPredictor`)
/// and single-pass CTC recognition (`RecognitionPredictor`) over a shared `ModelManager`.
pub struct OcrPredictor {
    manager: Arc<ModelManager>,
    detector: DetectionPredictor,
    recognizer: RecognitionPredictor,
}

impl OcrPredictor {
    pub fn new() -> Self {
        Self::with_config(ModelConfig::default())
    }

    pub fn with_config(config: ModelConfig) -> Self {
        let manager = Arc::new(ModelManager::from_config(config));
        Self::with_manager(manager)
    }

    pub fn with_manager(manager: Arc<ModelManager>) -> Self {
        let detector = DetectionPredictor::with_manager(manager.clone());
        let recognizer = RecognitionPredictor::with_manager(manager.clone());
        Self {
            manager,
            detector,
            recognizer,
        }
    }
}

impl Default for OcrPredictor {
    fn default() -> Self {
        Self::new()
    }
}

impl OcrProvider for OcrPredictor {
    fn recognize_text(
        &self,
        page_image: &[u8],
        width: u32,
        height: u32,
    ) -> pdf_agent_core::Result<Vec<Line>> {
        let img = match decode_page_image(page_image, width, height) {
            Ok(rgb) => rgb,
            Err(_) => return Ok(vec![]),
        };

        let target_w = width.max(1) as f64;
        let target_h = height.max(1) as f64;

        // Release layout session before loading OCR sessions so Layout, Detection, and
        // Recognition never overlap in RAM.
        if self.manager.config().lazy_unload_ocr {
            self.manager.release_layout_session();
        }

        let mut det_boxes = self.detector.detect_rgb(&img, target_w, target_h);
        // Release DBNet detection session before loading recognition weights to reduce peak RSS.
        if self.manager.config().lazy_unload_ocr {
            self.manager.release_detection_session();
        }
        // When `recognize_text` is invoked on an already-cropped single line or small region
        // where DBNet yields no sub-boxes (or detection model is absent), fall back to recognizing
        // the region directly if its aspect ratio looks like a line/snippet.
        if det_boxes.is_empty() && img.height() <= 96 && img.width() > img.height() {
            det_boxes.push(crate::types::detection_box::DetectionBox {
                x0: 0.0,
                y0: 0.0,
                x1: target_w,
                y1: target_h,
                confidence: 0.85,
                label: crate::types::detection_box::DetectionLabel::TextLine,
            });
        }

        let mut lines = Vec::with_capacity(det_boxes.len());
        for dbox in det_boxes {
            let line_bbox = BBox::new(dbox.x0, dbox.y0, dbox.x1, dbox.y1);
            let Some((crop, clamped_bbox)) =
                crop_region_rgb(&img, &line_bbox, target_w, target_h, 2)
            else {
                continue;
            };

            let rec = self.recognizer.recognize_rgb_crop(&crop, &clamped_bbox);
            let trimmed = rec.text.trim();
            if trimmed.is_empty() {
                continue;
            }

            let chars: Vec<Char> = rec
                .char_boxes
                .into_iter()
                .map(|cb| Char::new(cb.character, BBox::new(cb.x0, cb.y0, cb.x1, cb.y1)))
                .collect();

            let est_font_size = (clamped_bbox.height() * 0.75).clamp(8.0, 36.0);
            let font_tag = format!("OCR(conf={:.2})", rec.confidence * dbox.confidence);
            let span = Span::new(
                trimmed.to_string(),
                font_tag,
                est_font_size,
                clamped_bbox,
                chars,
            );
            lines.push(Line::new(vec![span], clamped_bbox));
        }

        // Release heavy recognition weights immediately after OCR pass to preserve low RAM footprint
        if self.manager.config().lazy_unload_ocr {
            self.recognizer.release_session();
        }

        Ok(lines)
    }
}
