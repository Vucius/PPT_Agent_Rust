use crate::providers::post_json_with_retry;
use crate::rate_limit::TokenBucket;
use crate::retry::RetryConfig;
use async_trait::async_trait;
use pdf_agent_core::error::{Error, Result};
use pdf_agent_core::providers::traits::{LlmRequest, LlmService};
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_TYPE};
use serde_json::{json, Value};
use std::sync::Mutex;

pub struct GeminiLlmService {
    api_key: String,
    base_url: String,
    model_name: String,
    client: reqwest::Client,
    retry_config: RetryConfig,
    rate_limiter: Mutex<TokenBucket>,
}

impl GeminiLlmService {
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
impl LlmService for GeminiLlmService {
    async fn complete(&self, request: LlmRequest) -> Result<String> {
        let base = self.base_url.trim_end_matches('/');
        let url = if base.contains("/v1beta") || base.contains("/v1") {
            format!(
                "{}/models/{}:generateContent?key={}",
                base, self.model_name, self.api_key
            )
        } else {
            format!(
                "{}/v1beta/models/{}:generateContent?key={}",
                base, self.model_name, self.api_key
            )
        };

        let mut parts = vec![json!({ "text": request.user_prompt })];
        for img in &request.images {
            parts.push(json!({
                "inline_data": {
                    "mime_type": img.mime_type,
                    "data": img.data_base64
                }
            }));
        }

        let mut body = json!({
            "contents": [
                {
                    "parts": parts
                }
            ]
        });

        if let Some(system) = request.system_prompt {
            body["systemInstruction"] = json!({
                "parts": [
                    {
                        "text": system
                    }
                ]
            });
        }

        let mut config = json!({});
        if let Some(temp) = request.temperature {
            config["temperature"] = json!(temp);
        }
        if let Some(tokens) = request.max_tokens {
            config["maxOutputTokens"] = json!(tokens);
        }
        if request.json_mode {
            config["responseMimeType"] = json!("application/json");
        }

        if config.as_object().is_some_and(|obj| !obj.is_empty()) {
            body["generationConfig"] = config;
        }

        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

        let json_resp = post_json_with_retry(
            &self.client,
            "Gemini",
            &url,
            &headers,
            &body,
            &self.retry_config,
            &self.rate_limiter,
        )
        .await?;

        let text = json_resp["candidates"][0]["content"]["parts"][0]["text"]
            .as_str()
            .ok_or_else(|| Error::Llm("Missing text in Gemini generateContent response".to_string()))?;

        Ok(text.to_string())
    }

    async fn complete_json(&self, request: LlmRequest) -> Result<Value> {
        let mut req = request;
        req.json_mode = true;
        let text = self.complete(req).await?;
        let val: Value = serde_json::from_str(&text)
            .map_err(|e| Error::Llm(format!("Failed to parse Gemini text response as JSON: {}", e)))?;
        Ok(val)
    }
}
