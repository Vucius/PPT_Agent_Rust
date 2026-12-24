use pdf_agent_core::providers::traits::LlmRequest;
use crate::retry::RetryConfig;

/// Enhanced request wrapper including timeout and retry policy
#[derive(Debug, Clone)]
pub struct EnhancedLlmRequest {
    pub inner: LlmRequest,
    pub retry: RetryConfig,
    pub timeout_ms: u64,
}

impl Default for EnhancedLlmRequest {
    fn default() -> Self {
        Self {
            inner: LlmRequest {
                system_prompt: None,
                user_prompt: String::new(),
                temperature: Some(0.2),
                max_tokens: Some(2048),
                json_mode: false,
            },
            retry: RetryConfig::default(),
            timeout_ms: 30000,
        }
    }
}

impl EnhancedLlmRequest {
    pub fn new(user_prompt: impl Into<String>) -> Self {
        let mut req = Self::default();
        req.inner.user_prompt = user_prompt.into();
        req
    }

    pub fn with_system_prompt(mut self, system_prompt: impl Into<String>) -> Self {
        self.inner.system_prompt = Some(system_prompt.into());
        self
    }

    pub fn with_json_mode(mut self, json_mode: bool) -> Self {
        self.inner.json_mode = json_mode;
        self
    }

    pub fn with_temperature(mut self, temperature: f32) -> Self {
        self.inner.temperature = Some(temperature);
        self
    }
}
