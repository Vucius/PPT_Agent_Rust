use async_trait::async_trait;
use pdf_agent_core::error::{Error, Result};
use pdf_agent_core::providers::traits::{LlmRequest, LlmService};
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_TYPE};
use serde_json::{json, Value};

pub struct GeminiLlmService {
    api_key: String,
    base_url: String,
    model_name: String,
    client: reqwest::Client,
}

impl GeminiLlmService {
    pub fn new(api_key: String, base_url: String, model_name: String) -> Self {
        Self {
            api_key,
            base_url,
            model_name,
            client: reqwest::Client::new(),
        }
    }
}

#[async_trait]
impl LlmService for GeminiLlmService {
    async fn complete(&self, request: LlmRequest) -> Result<String> {
        // Build the URL for Gemini API
        // e.g. base_url = "https://generativelanguage.googleapis.com"
        // or a proxy URL. We append /v1beta/models/{model}:generateContent
        let base = self.base_url.trim_end_matches('/');
        let url = if base.contains("/v1beta") || base.contains("/v1") {
            format!("{}/models/{}:generateContent?key={}", base, self.model_name, self.api_key)
        } else {
            format!("{}/v1beta/models/{}:generateContent?key={}", base, self.model_name, self.api_key)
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

        // Add system prompt if present
        if let Some(system) = request.system_prompt {
            body["systemInstruction"] = json!({
                "parts": [
                    {
                        "text": system
                    }
                ]
            });
        }

        // Build generation config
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

        if config.as_object().map_or(false, |obj| !obj.is_empty()) {
            body["generationConfig"] = config;
        }

        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

        let res = self.client.post(&url)
            .headers(headers)
            .json(&body)
            .send()
            .await
            .map_err(|e| Error::Llm(format!("HTTP request failed: {}", e)))?;

        if !res.status().is_success() {
            let status = res.status();
            let err_text = res.text().await.unwrap_or_default();
            return Err(Error::Llm(format!("Gemini API error response ({}): {}", status, err_text)));
        }

        let json_resp: Value = res.json().await
            .map_err(|e| Error::Llm(format!("Failed to parse response JSON: {}", e)))?;

        // Extract text response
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
