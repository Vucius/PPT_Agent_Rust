use async_trait::async_trait;
use pdf_agent_core::error::{Error, Result};
use pdf_agent_core::providers::traits::{LlmRequest, LlmService};
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_TYPE};
use serde_json::{json, Value};

pub struct OllamaLlmService {
    base_url: String,
    model_name: String,
    client: reqwest::Client,
}

impl OllamaLlmService {
    pub fn new(base_url: String, model_name: String) -> Self {
        Self {
            base_url,
            model_name,
            client: reqwest::Client::new(),
        }
    }
}

#[async_trait]
impl LlmService for OllamaLlmService {
    async fn complete(&self, request: LlmRequest) -> Result<String> {
        let base = self.base_url.trim_end_matches('/');
        let url = if base.ends_with("/api/chat") {
            base.to_string()
        } else {
            format!("{}/api/chat", base)
        };

        let mut messages = Vec::new();
        if let Some(system) = request.system_prompt {
            messages.push(json!({
                "role": "system",
                "content": system
            }));
        }
        let mut user_msg = json!({
            "role": "user",
            "content": request.user_prompt
        });
        if !request.images.is_empty() {
            let imgs: Vec<&str> = request
                .images
                .iter()
                .map(|img| img.data_base64.as_str())
                .collect();
            user_msg["images"] = json!(imgs);
        }
        messages.push(user_msg);

        let mut body = json!({
            "model": self.model_name,
            "messages": messages,
            "stream": false,
        });

        // Set parameters under options
        let mut options = json!({});
        if let Some(temp) = request.temperature {
            options["temperature"] = json!(temp);
        }
        if let Some(tokens) = request.max_tokens {
            options["num_predict"] = json!(tokens);
        }

        if options.as_object().map_or(false, |obj| !obj.is_empty()) {
            body["options"] = options;
        }

        if request.json_mode {
            body["format"] = json!("json");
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
            return Err(Error::Llm(format!("Ollama API error response ({}): {}", status, err_text)));
        }

        let json_resp: Value = res.json().await
            .map_err(|e| Error::Llm(format!("Failed to parse response JSON: {}", e)))?;

        // Extract text response
        let text = json_resp["message"]["content"]
            .as_str()
            .ok_or_else(|| Error::Llm("Missing content in Ollama response".to_string()))?;

        Ok(text.to_string())
    }

    async fn complete_json(&self, request: LlmRequest) -> Result<Value> {
        let mut req = request;
        req.json_mode = true;
        let text = self.complete(req).await?;
        let val: Value = serde_json::from_str(&text)
            .map_err(|e| Error::Llm(format!("Failed to parse Ollama text response as JSON: {}", e)))?;
        Ok(val)
    }
}
