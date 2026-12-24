#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiKeyTestStatus {
    Idle,
    Testing,
    Success,
    Failed(String),
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct SettingsState {
    pub llm_provider: String,
    pub model_name: String,
    pub base_url: String,
    pub api_key_display: String,
    pub api_key_visible: bool,
    pub api_key_test_status: ApiKeyTestStatus,
    pub daily_limit: i64,
    pub ocr_mode: String,
    pub output_format: String,
    pub is_dirty: bool,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            llm_provider: "mock".to_string(),
            model_name: "gpt-4o-mini".to_string(),
            base_url: "https://api.openai.com/v1".to_string(),
            api_key_display: String::new(),
            api_key_visible: false,
            api_key_test_status: ApiKeyTestStatus::Idle,
            daily_limit: 50000,
            ocr_mode: "auto".to_string(),
            output_format: "markdown".to_string(),
            is_dirty: false,
        }
    }
}
