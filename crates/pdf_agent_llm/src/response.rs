use serde::{Deserialize, Serialize};

/// Unified metadata for LLM responses
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmResponseMeta {
    pub provider: String,
    pub model: String,
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub total_tokens: Option<u64>,
    pub latency_ms: u64,
}

impl Default for LlmResponseMeta {
    fn default() -> Self {
        Self {
            provider: "unknown".to_string(),
            model: "unknown".to_string(),
            prompt_tokens: None,
            completion_tokens: None,
            total_tokens: None,
            latency_ms: 0,
        }
    }
}
