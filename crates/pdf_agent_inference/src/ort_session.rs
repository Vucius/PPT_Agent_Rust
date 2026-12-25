use crate::error::{InferenceError, Result};
use ort::environment::Environment;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use std::path::Path;
use std::sync::OnceLock;

static ORT_ENV: OnceLock<std::result::Result<Environment, String>> = OnceLock::new();

fn global_environment() -> Result<&'static Environment> {
    let env_res = ORT_ENV.get_or_init(|| {
        ort::init()
            .with_name("pdf-agent-rust")
            .build()
            .map_err(|e| format!("{:?}", e))
    });
    match env_res {
        Ok(env) => Ok(env),
        Err(msg) => Err(InferenceError::OrtError(msg.clone())),
    }
}

/// Creates a low-memory ONNX Runtime session safe for dynamic-shape Paddle2ONNX models.
/// When `basic_opt` is true (fixed-shape layout models like `PP-DocLayout-S`/`M`/`L`),
/// enables `Level1` basic optimizations and `memory_pattern(true)` so layer activations reuse
/// a single compact arena buffer. When `basic_opt` is false (dynamic-width `PP-OCRv5` models),
/// disables graph optimizations and memory pattern planning to avoid ARM64 SVTR fusion bugs
/// and unbounded arena growth across varying crop widths.
pub fn create_session(model_path: &Path) -> Result<Session> {
    create_session_with_opt(model_path, false)
}

pub fn create_session_with_opt(model_path: &Path, basic_opt: bool) -> Result<Session> {
    if !model_path.exists() {
        return Err(InferenceError::ModelNotFound {
            path: model_path.display().to_string(),
        });
    }

    let env = global_environment()?;
    let threads = std::thread::available_parallelism()
        .map(|n| n.get().min(2))
        .unwrap_or(2);
    let opt_level = if basic_opt {
        GraphOptimizationLevel::Level1
    } else {
        GraphOptimizationLevel::Disable
    };

    let mut builder = Session::builder(env)
        .map_err(|e| InferenceError::OrtError(format!("{:?}", e)))?
        .with_optimization_level(opt_level)
        .map_err(|e| InferenceError::OrtError(format!("{:?}", e)))?
        .with_memory_pattern(basic_opt)
        .map_err(|e| InferenceError::OrtError(format!("{:?}", e)))?
        .with_parallel_execution(false)
        .map_err(|e| InferenceError::OrtError(format!("{:?}", e)))?
        .with_intra_threads(threads)
        .map_err(|e| InferenceError::OrtError(format!("{:?}", e)))?
        .with_inter_threads(1)
        .map_err(|e| InferenceError::OrtError(format!("{:?}", e)))?
        .with_config_entry("session.disable_prepacking", "1")
        .map_err(|e| InferenceError::OrtError(format!("{:?}", e)))?;

    builder
        .commit_from_file(model_path)
        .map_err(|e| InferenceError::OrtError(format!("{:?}", e)))
}

pub fn available_providers() -> Vec<String> {
    vec!["CPU".to_string()]
}
