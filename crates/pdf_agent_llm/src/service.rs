use async_trait::async_trait;
use pdf_agent_core::error::Result;
use pdf_agent_core::providers::traits::{LlmRequest, LlmService};
use serde_json::Value;

pub struct MockLlmService;

#[async_trait]
impl LlmService for MockLlmService {
    async fn complete(&self, request: LlmRequest) -> Result<String> {
        if request.json_mode {
            Ok(r#"{"patched_markdown": "This is a mocked patched result."}"#.to_string())
        } else {
            Ok("This is a mocked LLM completion response.".to_string())
        }
    }

    async fn complete_json(&self, request: LlmRequest) -> Result<Value> {
        let text = self.complete(request).await?;
        let val = serde_json::from_str(&text).unwrap();
        Ok(val)
    }
}
