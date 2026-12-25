pub mod anthropic;
pub mod gemini;
pub mod ollama;
pub mod openai;

pub use anthropic::AnthropicLlmService;
pub use gemini::GeminiLlmService;
pub use ollama::OllamaLlmService;
pub use openai::OpenAiLlmService;

use crate::rate_limit::TokenBucket;
use crate::retry::{is_retryable_status, RetryConfig};
use pdf_agent_core::error::{Error, Result};
use reqwest::header::HeaderMap;
use serde_json::Value;
use std::sync::Mutex;
use std::time::Duration;

/// Shared resilient JSON POST helper combining TokenBucket rate-limiting with
/// exponential backoff retries on transient HTTP statuses (408/429/500/502/503/504)
/// and transport failures, while failing fast on 4xx client errors (400/401/403/404).
pub(crate) async fn post_json_with_retry(
    client: &reqwest::Client,
    provider_label: &str,
    url: &str,
    headers: &HeaderMap,
    body: &Value,
    retry_cfg: &RetryConfig,
    bucket: &Mutex<TokenBucket>,
) -> Result<Value> {
    let mut last_err: Option<Error> = None;

    for attempt in 0..=retry_cfg.max_retries {
        // Rate limit via TokenBucket (wait briefly if momentarily exhausted)
        loop {
            let allowed = {
                let mut guard = bucket.lock().unwrap_or_else(|e| e.into_inner());
                guard.consume(1.0)
            };
            if allowed {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        let send_res = client
            .post(url)
            .headers(headers.clone())
            .timeout(Duration::from_secs(60))
            .json(body)
            .send()
            .await;

        match send_res {
            Ok(res) => {
                let status = res.status();
                if status.is_success() {
                    return res.json::<Value>().await.map_err(|e| {
                        Error::Llm(format!(
                            "{} failed to parse response JSON: {}",
                            provider_label, e
                        ))
                    });
                }

                let err_text = res.text().await.unwrap_or_default();
                let err = Error::Llm(format!(
                    "{} API error response ({}): {}",
                    provider_label, status, err_text
                ));

                if is_retryable_status(status.as_u16()) && attempt < retry_cfg.max_retries {
                    last_err = Some(err);
                    tokio::time::sleep(retry_cfg.delay_for_attempt(attempt)).await;
                    continue;
                }
                return Err(err);
            }
            Err(e) => {
                let err = Error::Llm(format!("{} HTTP request failed: {}", provider_label, e));
                if attempt < retry_cfg.max_retries {
                    last_err = Some(err);
                    tokio::time::sleep(retry_cfg.delay_for_attempt(attempt)).await;
                    continue;
                }
                return Err(err);
            }
        }
    }

    Err(last_err.unwrap_or_else(|| Error::Llm(format!("{} request exhausted retries", provider_label))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_agent_core::providers::traits::{LlmImage, LlmRequest, LlmService};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn read_http_request(socket: &mut tokio::net::TcpStream) -> String {
        let mut data = Vec::with_capacity(4096);
        let mut buf = [0u8; 2048];
        let mut expected_total: Option<usize> = None;

        loop {
            match tokio::time::timeout(Duration::from_millis(500), socket.read(&mut buf)).await {
                Ok(Ok(0)) | Err(_) => break,
                Ok(Ok(n)) => {
                    data.extend_from_slice(&buf[..n]);
                    if expected_total.is_none() {
                        if let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                            let header_end = pos + 4;
                            let header_str = String::from_utf8_lossy(&data[..header_end]);
                            let content_len = header_str
                                .lines()
                                .find_map(|line| {
                                    let lower = line.to_ascii_lowercase();
                                    lower
                                        .strip_prefix("content-length:")
                                        .and_then(|v| v.trim().parse::<usize>().ok())
                                })
                                .unwrap_or(0);
                            expected_total = Some(header_end + content_len);
                        }
                    }
                    if let Some(total) = expected_total {
                        if data.len() >= total {
                            break;
                        }
                    }
                }
                Ok(Err(_)) => break,
            }
        }
        String::from_utf8_lossy(&data).to_string()
    }

    #[tokio::test]
    async fn test_openai_multimodal_retries_on_429_and_503() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let hit_count = Arc::new(AtomicUsize::new(0));
        let received_body = Arc::new(Mutex::new(String::new()));

        let hits = hit_count.clone();
        let body_capture = received_body.clone();
        let server = tokio::spawn(async move {
            for _ in 0..3 {
                let (mut socket, _) = listener.accept().await.expect("accept");
                let req_str = read_http_request(&mut socket).await;
                *body_capture.lock().unwrap_or_else(|e| e.into_inner()) = req_str;

                let attempt = hits.fetch_add(1, Ordering::SeqCst);
                let response = if attempt == 0 {
                    "HTTP/1.1 429 Too Many Requests\r\nContent-Length: 10\r\nConnection: close\r\n\r\nrate limit"
                } else if attempt == 1 {
                    "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 4\r\nConnection: close\r\n\r\nbusy"
                } else {
                    let ok_json = r#"{"choices":[{"message":{"content":"| Fixed | Table |"}}]}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        ok_json.len(),
                        ok_json
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    continue;
                };
                let _ = socket.write_all(response.as_bytes()).await;
            }
        });

        let svc = OpenAiLlmService::new(
            "test-key".to_string(),
            format!("http://{}", addr),
            "gpt-4o-mini".to_string(),
        )
        .with_retry_config(RetryConfig {
            max_retries: 3,
            initial_delay_ms: 5,
            max_delay_ms: 20,
            backoff_factor: 2.0,
        });

        let req = LlmRequest {
            system_prompt: Some("Fix table".to_string()),
            user_prompt: "Correct column 2".to_string(),
            temperature: Some(0.1),
            max_tokens: Some(128),
            json_mode: false,
            images: vec![LlmImage {
                mime_type: "image/png".to_string(),
                data_base64: "Zm9v".to_string(),
            }],
        };

        let reply = svc.complete(req).await.expect("should succeed after retries");
        let _ = server.await;

        assert_eq!(reply, "| Fixed | Table |");
        assert_eq!(hit_count.load(Ordering::SeqCst), 3);
        let captured = received_body.lock().unwrap_or_else(|e| e.into_inner()).clone();
        assert!(captured.contains("image_url"));
        assert!(captured.contains("data:image/png;base64,Zm9v"));
    }

    #[tokio::test]
    async fn test_openai_fails_fast_on_401_without_retrying() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let hit_count = Arc::new(AtomicUsize::new(0));
        let hits = hit_count.clone();

        let server = tokio::spawn(async move {
            if let Ok((mut socket, _)) = listener.accept().await {
                let mut buf = vec![0u8; 4096];
                let _ = socket.read(&mut buf).await;
                hits.fetch_add(1, Ordering::SeqCst);
                let resp = "HTTP/1.1 401 Unauthorized\r\nContent-Length: 7\r\nConnection: close\r\n\r\nbad key";
                let _ = socket.write_all(resp.as_bytes()).await;
            }
        });

        let svc = OpenAiLlmService::new(
            "bad-key".to_string(),
            format!("http://{}", addr),
            "gpt-4o-mini".to_string(),
        )
        .with_retry_config(RetryConfig {
            max_retries: 3,
            initial_delay_ms: 5,
            max_delay_ms: 20,
            backoff_factor: 2.0,
        });

        let res = svc
            .complete(LlmRequest {
                user_prompt: "hello".to_string(),
                ..Default::default()
            })
            .await;
        let _ = server.await;

        assert!(res.is_err());
        assert_eq!(hit_count.load(Ordering::SeqCst), 1);
    }
}
