use pdf_agent_core::providers::traits::LlmRequest;

pub fn build_table_merge_prompt(
    table_a_markdown: &str,
    table_b_markdown: &str,
) -> LlmRequest {
    let system_prompt = "You are a document analysis assistant. Determine if two markdown tables \
        should be merged into one (they are on consecutive pages and represent the same table). \
        Respond with JSON: {\"should_merge\": true/false, \"merged_table\": \"...\"}";

    let user_prompt = format!(
        "Table A (end of page):\n{}\n\nTable B (start of next page):\n{}\n\n\
         Should these be merged? If yes, provide the merged markdown table.",
        table_a_markdown, table_b_markdown
    );

    LlmRequest {
        system_prompt: Some(system_prompt.to_string()),
        user_prompt,
        temperature: Some(0.1),
        max_tokens: Some(4096),
        json_mode: true,
        images: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_table_merge_prompt() {
        let req = build_table_merge_prompt("| A | B |", "| C | D |");
        assert!(req.system_prompt.is_some());
        assert!(req.user_prompt.contains("Table A (end of page):\n| A | B |"));
        assert!(req.user_prompt.contains("Table B (start of next page):\n| C | D |"));
        assert_eq!(req.json_mode, true);
    }
}
