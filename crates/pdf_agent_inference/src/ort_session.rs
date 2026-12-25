use crate::error::{InferenceError, Result};
use ort::environment::Environment;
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

pub fn create_session(model_path: &Path) -> Result<Session> {
    if !model_path.exists() {
        return Err(InferenceError::ModelNotFound {
            path: model_path.display().to_string(),
        });
    }

    let env = global_environment()?;
    Session::builder(env)
        .and_then(|mut b| b.commit_from_file(model_path))
        .map_err(|e| InferenceError::OrtError(format!("{:?}", e)))
}

pub fn available_providers() -> Vec<String> {
    vec!["CPU".to_string()]
}
