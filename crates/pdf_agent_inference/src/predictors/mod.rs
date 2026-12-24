pub mod layout_predictor;
pub mod ocr_predictor;
pub mod detection_predictor;
pub mod ocr_error_predictor;
pub mod recognition_predictor;

pub use detection_predictor::DetectionPredictor;
pub use layout_predictor::LayoutPredictor;
pub use ocr_error_predictor::OcrErrorPredictor;
pub use ocr_predictor::OcrPredictor;
pub use recognition_predictor::RecognitionPredictor;
