use crate::providers::post_json_with_retry;
use crate::rate_limit::TokenBucket;
use crate::retry::RetryConfig;
use async_trait::async_trait;
use pdf_agent_core::error::{Error, Result};
use pdf_agent_core::providers::traits::{LlmRequest, LlmService};
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, CONTENT_TYPE};
use serde_json::{json, Value};
use std::sync::Mutex;

pub struct OpenAiLlmService {
    api_key: String,
    base_url: String,
    model_name: String,
    client: reqwest::Client,
    retry_config: RetryConfig,
    rate_limiter: Mutex<TokenBucket>,
}

impl OpenAiLlmService {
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
impl LlmService for OpenAiLlmService {
    async fn complete(&self, request: LlmRequest) -> Result<String> {
        let url = format!("{}/chat/completions", self.base_url.trim_end_matches('/'));

        let mut messages = Vec::new();
        if let Some(system) = request.system_prompt {
            messages.push(json!({
                "role": "system",
                "content": system
            }));
        }

        if request.images.is_empty() {
            messages.push(json!({
                "role": "user",
                "content": request.user_prompt
            }));
        } else {
            let mut content_parts = vec![json!({
                "type": "text",
                "text": request.user_prompt
            })];
            for img in &request.images {
                content_parts.push(json!({
                    "type": "image_url",
                    "image_url": {
                        "url": format!("data:{};base64,{}", img.mime_type, img.data_base64)
                    }
                }));
            }
            messages.push(json!({
                "role": "user",
                "content": content_parts
            }));
        }

        let mut body = json!({
            "model": self.model_name,
            "messages": messages,
        });

        if let Some(temp) = request.temperature {
            body["temperature"] = json!(temp);
        }
        if let Some(tokens) = request.max_tokens {
            body["max_tokens"] = json!(tokens);
        }
        if request.json_mode {
            body["response_format"] = json!({ "type": "json_object" });
        }

        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_str(&format!("Bearer {}", self.api_key))
                .map_err(|e| Error::Llm(format!("Invalid auth header: {}", e)))?,
        );

        let json_resp = post_json_with_retry(
            &self.client,
            "OpenAI",
            &url,
            &headers,
            &body,
            &self.retry_config,
            &self.rate_limiter,
        )
        .await?;

        let text = json_resp["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| Error::Llm("Missing content in completion response".to_string()))?;

        Ok(text.to_string())
    }

    async fn complete_json(&self, request: LlmRequest) -> Result<Value> {
        let mut req = request;
        req.json_mode = true;
        let text = self.complete(req).await?;
        let val: Value = serde_json::from_str(&text)
            .map_err(|e| Error::Llm(format!("Failed to parse LLM text response as JSON: {}", e)))?;
        Ok(val)
    }
}
