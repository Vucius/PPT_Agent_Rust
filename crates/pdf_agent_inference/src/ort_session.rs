use crate::error::{InferenceError, Result};
use ort::session::Session;
use std::path::Path;

pub fn create_session(model_path: &Path) -> Result<Session> {
    if !model_path.exists() {
        return Err(InferenceError::ModelNotFound {
            path: model_path.display().to_string(),
        });
    }

    Session::builder()
        .and_then(|mut b| b.commit_from_file(model_path))
        .map_err(|e| InferenceError::OrtError(format!("{:?}", e)))
}

pub fn available_providers() -> Vec<String> {
    vec!["CPU".to_string()]
}
