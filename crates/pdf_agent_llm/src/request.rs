use crate::retry::RetryConfig;
use pdf_agent_core::providers::traits::{LlmImage, LlmRequest};

/// Pure-Rust RFC 4648 standard Base64 encoder (avoids adding external crate dependencies).
pub fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    if input.is_empty() {
        return String::new();
    }

    let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
    let mut chunks = input.chunks_exact(3);

    for chunk in &mut chunks {
        let n = ((chunk[0] as u32) << 16) | ((chunk[1] as u32) << 8) | (chunk[2] as u32);
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        out.push(TABLE[(n & 0x3F) as usize] as char);
    }

    let rem = chunks.remainder();
    if rem.len() == 1 {
        let n = (rem[0] as u32) << 16;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push('=');
        out.push('=');
    } else if rem.len() == 2 {
        let n = ((rem[0] as u32) << 16) | ((rem[1] as u32) << 8);
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        out.push('=');
    }

    out
}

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
                images: Vec::new(),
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

    pub fn with_png_bytes(mut self, png_bytes: &[u8]) -> Self {
        self.inner.images.push(LlmImage {
            mime_type: "image/png".to_string(),
            data_base64: encode_base64(png_bytes),
        });
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rfc4648_base64_vectors() {
        assert_eq!(encode_base64(b""), "");
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"fo"), "Zm8=");
        assert_eq!(encode_base64(b"foo"), "Zm9v");
        assert_eq!(encode_base64(b"foob"), "Zm9vYg==");
        assert_eq!(encode_base64(b"fooba"), "Zm9vYmE=");
        assert_eq!(encode_base64(b"foobar"), "Zm9vYmFy");
    }
}
