use pdf_agent_core::providers::traits::LlmRequest;

pub fn build_math_fix_prompt(
    raw_equation_text: &str,
    surrounding_context: &str,
) -> LlmRequest {
    let system_prompt = "You are a LaTeX expert. Fix OCR errors in the following equation text \
        and output valid LaTeX. Only output the corrected LaTeX, nothing else.";

    let user_prompt = format!(
        "Context: {}\n\nRaw OCR equation text: {}\n\nCorrected LaTeX:",
        surrounding_context, raw_equation_text
    );

    LlmRequest {
        system_prompt: Some(system_prompt.to_string()),
        user_prompt,
        temperature: Some(0.1),
        max_tokens: Some(512),
        json_mode: false,
        images: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_math_fix_prompt() {
        let req = build_math_fix_prompt("E = nnc^2", "Physics paper section 1");
        assert!(req.system_prompt.is_some());
        assert!(req.user_prompt.contains("Physics paper section 1"));
        assert!(req.user_prompt.contains("E = nnc^2"));
        assert_eq!(req.json_mode, false);
    }
}
