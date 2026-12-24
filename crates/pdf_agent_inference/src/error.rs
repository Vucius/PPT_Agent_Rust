use thiserror::Error;

#[derive(Error, Debug)]
pub enum InferenceError {
    #[error("Model file not found: {path}")]
    ModelNotFound { path: String },

    #[error("ONNX Runtime error: {0}")]
    OrtError(String),

    #[error("Image preprocessing error: {0}")]
    ImageError(String),

    #[error("Invalid tensor shape: expected {expected}, got {actual}")]
    ShapeError { expected: String, actual: String },
}

pub type Result<T> = std::result::Result<T, InferenceError>;
