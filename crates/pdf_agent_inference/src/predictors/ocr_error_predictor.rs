pub struct OcrErrorPredictor;

impl OcrErrorPredictor {
    pub fn new() -> Self {
        Self
    }

    pub fn is_text_reliable(&self, text: &str) -> bool {
        !pdf_agent_pdf::is_garbled(text)
    }
}

impl Default for OcrErrorPredictor {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ocr_error_predictor() {
        let predictor = OcrErrorPredictor::new();
        assert!(predictor.is_text_reliable("Hello World"));
    }
}
