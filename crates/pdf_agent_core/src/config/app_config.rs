use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub theme: String,
    pub window_width: u32,
    pub window_height: u32,
    pub recent_files: Vec<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: "dark".to_string(),
            window_width: 1280,
            window_height: 800,
            recent_files: Vec::new(),
        }
    }
}
