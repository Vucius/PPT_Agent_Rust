use pdf_agent_core::providers::traits::LlmRequest;

pub fn build_block_fix_prompt(
    prev_text: Option<&str>,
    target_text: &str,
    next_text: Option<&str>,
    user_feedback: &str,
) -> LlmRequest {
    let system_prompt = "You are an assistant correcting OCR and layout parsing errors \
        in a document block. Output only the corrected text for the target block. \
        Do not wrap in markdown code blocks unless the block itself is a code block.";

    let mut user_prompt = String::from("Context:\n");
    if let Some(prev) = prev_text {
        user_prompt.push_str(&format!("- Previous Block: {}\n", prev));
    }
    user_prompt.push_str(&format!("- Target Block: {}\n", target_text));
    if let Some(next) = next_text {
        user_prompt.push_str(&format!("- Next Block: {}\n", next));
    }
    user_prompt.push_str(&format!("\nUser Feedback: {}\n\nCorrected Target Block text:\n", user_feedback));

    LlmRequest {
        system_prompt: Some(system_prompt.to_string()),
        user_prompt,
        temperature: Some(0.2),
        max_tokens: Some(2048),
        json_mode: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_block_fix_prompt() {
        let req = build_block_fix_prompt(
            Some("Previous text"),
            "Target text with error",
            Some("Next text"),
            "Fix typo in target",
        );
        assert!(req.system_prompt.is_some());
        assert!(req.user_prompt.contains("Previous Block: Previous text"));
        assert!(req.user_prompt.contains("Target Block: Target text with error"));
        assert!(req.user_prompt.contains("Next Block: Next text"));
        assert!(req.user_prompt.contains("User Feedback: Fix typo in target"));
        assert_eq!(req.temperature, Some(0.2));
        assert_eq!(req.json_mode, false);
    }
}
