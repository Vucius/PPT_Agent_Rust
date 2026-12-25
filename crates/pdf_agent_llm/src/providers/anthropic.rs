use crate::providers::post_json_with_retry;
use crate::rate_limit::TokenBucket;
use crate::retry::RetryConfig;
use async_trait::async_trait;
use pdf_agent_core::error::{Error, Result};
use pdf_agent_core::providers::traits::{LlmRequest, LlmService};
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_TYPE};
use serde_json::{json, Value};
use std::sync::Mutex;

pub struct AnthropicLlmService {
    api_key: String,
    base_url: String,
    model_name: String,
    client: reqwest::Client,
    retry_config: RetryConfig,
    rate_limiter: Mutex<TokenBucket>,
}

impl AnthropicLlmService {
    pub fn new(api_key: String, base_url: String, model_name: String) -> Self {
        Self {
            api_key,
            base_url,
            model_name,
            client: reqwest::Client::new(),
            retry_config: RetryConfig::default(),
            rate_limiter: Mutex::new(TokenBucket::new(10.0, 2.0)),
        }
    }

    pub fn with_retry_config(mut self, retry_config: RetryConfig) -> Self {
        self.retry_config = retry_config;
        self
    }
}

#[async_trait]
impl LlmService for AnthropicLlmService {
    async fn complete(&self, request: LlmRequest) -> Result<String> {
        let base = self.base_url.trim_end_matches('/');
        let url = if base.ends_with("/messages") {
            base.to_string()
        } else {
            format!("{}/messages", base)
        };

        let user_content = if request.images.is_empty() {
            json!(request.user_prompt)
        } else {
            let mut blocks = Vec::with_capacity(request.images.len() + 1);
            for img in &request.images {
                blocks.push(json!({
                    "type": "image",
                    "source": {
                        "type": "base64",
                        "media_type": img.mime_type,
                        "data": img.data_base64
                    }
                }));
            }
            blocks.push(json!({
                "type": "text",
                "text": request.user_prompt
            }));
            json!(blocks)
        };

        let mut body = json!({
            "model": self.model_name,
            "max_tokens": request.max_tokens.unwrap_or(2048),
            "messages": [
                {
                    "role": "user",
                    "content": user_content
                }
            ]
        });

        if let Some(system) = request.system_prompt {
            body["system"] = json!(system);
        }

        if let Some(temp) = request.temperature {
            body["temperature"] = json!(temp);
        }

        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert(
            "x-api-key",
            HeaderValue::from_str(&self.api_key)
                .map_err(|e| Error::Llm(format!("Invalid API Key header: {}", e)))?,
        );
        headers.insert(
            "anthropic-version",
            HeaderValue::from_static("2023-06-01"),
        );

        let json_resp = post_json_with_retry(
            &self.client,
            "Anthropic",
            &url,
            &headers,
            &body,
            &self.retry_config,
            &self.rate_limiter,
        )
        .await?;

        let text = json_resp["content"][0]["text"]
            .as_str()
            .ok_or_else(|| Error::Llm("Missing text in Claude messages response".to_string()))?;

        Ok(text.to_string())
    }

    async fn complete_json(&self, request: LlmRequest) -> Result<Value> {
        let mut req = request;
        if req.system_prompt.is_none() {
            req.system_prompt = Some("Respond ONLY with a valid JSON object. Do not include markdown block wrappers.".to_string());
        } else if let Some(ref mut sys) = req.system_prompt {
            sys.push_str("\nRespond ONLY with a valid JSON object. Do not include markdown block wrappers.");
        }
        let text = self.complete(req).await?;
        let trimmed = text.trim();
        let clean_json = if trimmed.starts_with("```") {
            let lines: Vec<&str> = trimmed.lines().collect();
            let start = 1.min(lines.len());
            let end = lines.len().saturating_sub(1).max(start);
            lines[start..end].join("\n")
        } else {
            trimmed.to_string()
        };

        let val: Value = serde_json::from_str(&clean_json)
            .map_err(|e| Error::Llm(format!("Failed to parse Anthropic response as JSON. Original response:\n{}\nError: {}", text, e)))?;
        Ok(val)
    }
}
