use pdf_agent_core::providers::traits::{LlmImage, LlmRequest};
use pdf_agent_core::schema::block_type::BlockType;

pub fn build_block_fix_prompt(
    prev_text: Option<&str>,
    target_text: &str,
    next_text: Option<&str>,
    user_feedback: &str,
) -> LlmRequest {
    build_multimodal_block_fix_prompt(
        BlockType::Text,
        prev_text,
        target_text,
        next_text,
        user_feedback,
        None,
    )
}

pub fn build_multimodal_block_fix_prompt(
    block_type: BlockType,
    prev_text: Option<&str>,
    target_text: &str,
    next_text: Option<&str>,
    user_feedback: &str,
    crop_image: Option<LlmImage>,
) -> LlmRequest {
    let type_guidance = match block_type {
        BlockType::Table => {
            " Preserve exact column alignment and output a clean GitHub-Flavored Markdown pipe table."
        }
        BlockType::Equation => {
            " Output clean, valid LaTeX math content without surrounding $$ fences."
        }
        BlockType::Code => " Preserve exact indentation and code syntax without outer fences.",
        _ => " Do not wrap in markdown code blocks unless the block itself is a code block.",
    };

    let vision_guidance = if crop_image.is_some() {
        " An original high-DPI crop image of the target PDF region is attached as visual ground truth; verify every character, symbol, and column against the image."
    } else {
        ""
    };

    let system_prompt = format!(
        "You are an assistant correcting OCR and layout parsing errors in a document block (type: {:?}). Output only the corrected text for the target block.{}{}",
        block_type, type_guidance, vision_guidance
    );

    let mut user_prompt = String::from("Context:\n");
    if let Some(prev) = prev_text {
        user_prompt.push_str(&format!("- Previous Block: {}\n", prev));
    }
    user_prompt.push_str(&format!("- Target Block: {}\n", target_text));
    if let Some(next) = next_text {
        user_prompt.push_str(&format!("- Next Block: {}\n", next));
    }
    user_prompt.push_str(&format!(
        "\nUser Feedback: {}\n\nCorrected Target Block text:\n",
        user_feedback
    ));

    let images = crop_image.into_iter().collect();

    LlmRequest {
        system_prompt: Some(system_prompt),
        user_prompt,
        temperature: Some(0.2),
        max_tokens: Some(2048),
        json_mode: false,
        images,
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
        assert!(!req.json_mode);
        assert!(req.images.is_empty());
    }

    #[test]
    fn test_build_multimodal_block_fix_prompt_with_image() {
        let img = LlmImage {
            mime_type: "image/png".to_string(),
            data_base64: "Zm9v".to_string(),
        };
        let req = build_multimodal_block_fix_prompt(
            BlockType::Table,
            None,
            "| bad |",
            None,
            "Fix second column",
            Some(img),
        );
        assert_eq!(req.images.len(), 1);
        assert!(req
            .system_prompt
            .as_deref()
            .unwrap_or("")
            .contains("pipe table"));
    }
}
