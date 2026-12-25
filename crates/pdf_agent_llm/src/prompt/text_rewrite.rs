use pdf_agent_core::providers::traits::LlmRequest;

pub fn build_text_rewrite_prompt(
    original_text: &str,
    instruction: &str,
) -> LlmRequest {
    let system_prompt = "You are a document editing assistant. Rewrite the given text \
        according to the user's instruction. Output only the rewritten text.";

    let user_prompt = format!(
        "Original text:\n{}\n\nInstruction: {}\n\nRewritten text:",
        original_text, instruction
    );

    LlmRequest {
        system_prompt: Some(system_prompt.to_string()),
        user_prompt,
        temperature: Some(0.3),
        max_tokens: Some(2048),
        json_mode: false,
        images: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_text_rewrite_prompt() {
        let req = build_text_rewrite_prompt("Some text", "Make it more formal");
        assert!(req.system_prompt.is_some());
        assert!(req.user_prompt.contains("Some text"));
        assert!(req.user_prompt.contains("Make it more formal"));
        assert_eq!(req.temperature, Some(0.3));
    }
}
