use crate::error::{InferenceError, Result};
use ort::session::Session;
use std::path::PathBuf;
use std::sync::Mutex;

pub struct ModelManager {
    models_dir: PathBuf,
    layout_session: Mutex<Option<Session>>,
    ocr_session: Mutex<Option<Session>>,
}

impl ModelManager {
    pub fn new(models_dir: impl Into<PathBuf>) -> Self {
        Self {
            models_dir: models_dir.into(),
            layout_session: Mutex::new(None),
            ocr_session: Mutex::new(None),
        }
    }

    pub fn get_layout_session(&self) -> Result<std::sync::MutexGuard<'_, Option<Session>>> {
        let mut lock = self.layout_session.lock().unwrap();
        if lock.is_none() {
            let path = self.models_dir.join("layout/model.onnx");
            if path.exists() {
                let sess = crate::ort_session::create_session(&path)?;
                *lock = Some(sess);
            } else {
                return Err(InferenceError::ModelNotFound {
                    path: path.display().to_string(),
                });
            }
        }
        Ok(lock)
    }

    pub fn release_ocr_session(&self) {
        let mut lock = self.ocr_session.lock().unwrap();
        *lock = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_model_manager_creation() {
        let manager = ModelManager::new("models");
        assert!(manager.models_dir.ends_with("models"));
    }
}
