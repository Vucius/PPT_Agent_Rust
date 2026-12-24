use crate::types::recognition_result::RecognitionResult;

pub struct RecognitionPredictor;

impl RecognitionPredictor {
    pub fn new() -> Self {
        Self
    }

    pub fn recognize_crop(&self, _crop_image: &[u8]) -> RecognitionResult {
        RecognitionResult {
            text: String::new(),
            confidence: 1.0,
            char_boxes: vec![],
        }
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
