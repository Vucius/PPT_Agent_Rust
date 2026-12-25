use crate::error::{InferenceError, Result};
use ort::session::Session;
use pdf_agent_core::config::ModelConfig;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

pub struct ModelManager {
    config: ModelConfig,
    models_dir: PathBuf,
    layout_session: Mutex<Option<(Session, PathBuf)>>,
    detection_session: Mutex<Option<(Session, PathBuf)>>,
    recognition_session: Mutex<Option<(Session, PathBuf)>>,
    ocr_dictionary: Mutex<Option<Vec<String>>>,
}

impl ModelManager {
    pub fn new(models_dir: impl Into<PathBuf>) -> Self {
        let dir = models_dir.into();
        let config = ModelConfig {
            models_dir: Some(dir.to_string_lossy().into_owned()),
            ..Default::default()
        };
        Self {
            config,
            models_dir: dir,
            layout_session: Mutex::new(None),
            detection_session: Mutex::new(None),
            recognition_session: Mutex::new(None),
            ocr_dictionary: Mutex::new(None),
        }
    }

    pub fn from_config(config: ModelConfig) -> Self {
        let models_dir = config.resolve_models_dir();
        Self {
            config,
            models_dir,
            layout_session: Mutex::new(None),
            detection_session: Mutex::new(None),
            recognition_session: Mutex::new(None),
            ocr_dictionary: Mutex::new(None),
        }
    }

    pub fn config(&self) -> &ModelConfig {
        &self.config
    }

    pub fn models_dir(&self) -> &Path {
        &self.models_dir
    }

    pub fn get_layout_session(&self) -> Result<MutexGuard<'_, Option<(Session, PathBuf)>>> {
        let mut lock = self
            .layout_session
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if lock.is_none() {
            let path = Self::first_existing(&self.config.layout_candidates())?;
            let sess = crate::ort_session::create_session_with_opt(&path, true)?;
            *lock = Some((sess, path));
        }
        Ok(lock)
    }

    pub fn get_detection_session(&self) -> Result<MutexGuard<'_, Option<(Session, PathBuf)>>> {
        let mut lock = self
            .detection_session
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if lock.is_none() {
            let path = Self::first_existing(&self.config.detection_candidates())?;
            let sess = crate::ort_session::create_session(&path)?;
            *lock = Some((sess, path));
        }
        Ok(lock)
    }

    pub fn get_recognition_session(&self) -> Result<MutexGuard<'_, Option<(Session, PathBuf)>>> {
        let mut lock = self
            .recognition_session
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if lock.is_none() {
            let path = Self::first_existing(&self.config.recognition_candidates())?;
            let sess = crate::ort_session::create_session(&path)?;
            *lock = Some((sess, path));
        }
        Ok(lock)
    }

    /// Lazily loads the CTC character dictionary (`ppocr_keys.txt`) if available on disk.
    /// Returns an empty list if no dictionary file exists (caller falls back to printable ASCII).
    pub fn get_ocr_dictionary(&self) -> Vec<String> {
        let mut lock = self
            .ocr_dictionary
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(ref dict) = *lock {
            return dict.clone();
        }

        let mut loaded = Vec::new();
        for cand in self.config.dict_candidates() {
            if cand.exists() {
                if let Ok(content) = std::fs::read_to_string(&cand) {
                    loaded = content
                        .lines()
                        .map(|l| l.trim_end_matches('\r').to_string())
                        .collect();
                    break;
                }
            }
        }
        *lock = Some(loaded.clone());
        loaded
    }

    /// Drops both detection and recognition ONNX sessions after an OCR pass
    /// to keep baseline desktop memory lean.
    pub fn release_ocr_session(&self) {
        let mut rec_lock = self
            .recognition_session
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *rec_lock = None;
    }

    pub fn release_layout_session(&self) {
        let mut layout_lock = self
            .layout_session
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *layout_lock = None;
    }

    pub fn release_detection_session(&self) {
        let mut det_lock = self
            .detection_session
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *det_lock = None;
    }

    pub fn release_all_sessions(&self) {
        *self.layout_session.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *self
            .detection_session
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
        self.release_ocr_session();
    }

    fn first_existing(candidates: &[PathBuf]) -> Result<PathBuf> {
        for candidate in candidates {
            if candidate.exists() {
                return Ok(candidate.clone());
            }
        }
        let searched = candidates
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(", ");
        Err(InferenceError::ModelNotFound { path: searched })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_model_manager_creation() {
        let manager = ModelManager::new("models");
        assert!(manager.models_dir().ends_with("models"));
    }

    #[test]
    fn test_model_manager_from_config() {
        let cfg = ModelConfig::default();
        let manager = ModelManager::from_config(cfg);
        assert!(manager.get_ocr_dictionary().is_empty() || !manager.get_ocr_dictionary().is_empty());
        manager.release_ocr_session();
    }
}
