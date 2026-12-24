use crate::types::detection_box::{DetectionBox, DetectionLabel};

pub struct DetectionPredictor;

impl DetectionPredictor {
    pub fn new() -> Self {
        Self
    }

    pub fn detect_regions(&self, _page_image: &[u8], width: u32, height: u32) -> Vec<DetectionBox> {
        // High level region detector stub
        vec![
            DetectionBox {
                x0: 0.0,
                y0: 0.0,
                x1: width as f64,
                y1: height as f64,
                confidence: 0.95,
                label: DetectionLabel::TextLine,
            }
        ]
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
