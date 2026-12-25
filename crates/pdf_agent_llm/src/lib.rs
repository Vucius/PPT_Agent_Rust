pub mod service;
pub mod rate_limit;
pub mod providers;
pub mod prompt;
pub mod retry;
pub mod request;
pub mod response;

pub use service::MockLlmService;
pub use providers::{OpenAiLlmService, GeminiLlmService, AnthropicLlmService, OllamaLlmService};
pub use rate_limit::TokenBucket;
pub use retry::{RetryConfig, with_retry, is_retryable_status};
pub use request::{encode_base64, EnhancedLlmRequest};
pub use response::LlmResponseMeta;

use std::sync::Arc;
use pdf_agent_core::providers::traits::LlmService;

pub fn create_llm_service(
    provider: &str,
    api_key: String,
    base_url: String,
    model_name: String,
) -> Arc<dyn LlmService> {
    match provider.to_lowercase().as_str() {
        "mock" => Arc::new(MockLlmService),
        "openai" => Arc::new(OpenAiLlmService::new(api_key, base_url, model_name)),
        "gemini" => Arc::new(GeminiLlmService::new(api_key, base_url, model_name)),
        "anthropic" => Arc::new(AnthropicLlmService::new(api_key, base_url, model_name)),
        "ollama" => Arc::new(OllamaLlmService::new(base_url, model_name)),
        _ => Arc::new(MockLlmService), // Fallback
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn test_create_llm_service() {
        // Bind an isolated loopback server returning 400 Bad Request (non-retryable)
        // so tests never touch external networks or hang on exponential backoff.
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let server = tokio::spawn(async move {
            for _ in 0..4 {
                if let Ok((mut socket, _)) = listener.accept().await {
                    let mut buf = [0u8; 2048];
                    let _ = socket.read(&mut buf).await;
                    let resp = "HTTP/1.1 400 Bad Request\r\nContent-Length: 4\r\nConnection: close\r\n\r\ntest";
                    let _ = socket.write_all(resp.as_bytes()).await;
                }
            }
        });

        let providers = vec!["mock", "openai", "gemini", "anthropic", "ollama", "unknown"];
        let base_url = format!("http://{}", addr);
        for provider in providers {
            let service = create_llm_service(
                provider,
                "api-key-test".to_string(),
                base_url.clone(),
                "model-test".to_string(),
            );
            // Verify we got a service (just running this ensures it doesn't panic)
            let res = service.complete(pdf_agent_core::providers::traits::LlmRequest {
                system_prompt: None,
                user_prompt: "hello".to_string(),
                temperature: None,
                max_tokens: None,
                json_mode: false,
                images: Vec::new(),
            }).await;
            assert!(res.is_err() || provider == "mock" || provider == "unknown");
        }
        let _ = server.await;
    }
}
