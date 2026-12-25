use crate::context::pipeline_context::PipelineContext;
use crate::error::Result;
use crate::processors::traits::DocumentProcessor;
use crate::schema::block::Block;
use crate::schema::block_type::BlockType;
use crate::schema::document::Document;

pub struct ListProcessor;

impl ListProcessor {
    /// Returns the clean list-item body if `line_text` starts with a bullet or numbered prefix.
    fn strip_list_prefix(line_text: &str) -> Option<String> {
        let trimmed = line_text.trim_start();
        for bullet in &["* ", "- ", "• ", "+ ", "◦ ", "▪ "] {
            if let Some(rest) = trimmed.strip_prefix(bullet) {
                return Some(rest.trim().to_string());
            }
        }

        // Check numbered list patterns (e.g., "1. ", "12. ", "1、")
        let chars: Vec<char> = trimmed.chars().collect();
        if !chars.is_empty() && chars[0].is_ascii_digit() {
            let mut i = 0;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            if i < chars.len() && chars[i] == '.' && i + 1 < chars.len() && chars[i + 1].is_whitespace() {
                let prefix_len = trimmed
                    .char_indices()
                    .nth(i + 2)
                    .map(|(idx, _)| idx)
                    .unwrap_or(trimmed.len());
                return Some(trimmed[prefix_len..].trim().to_string());
            }
        }
        None
    }
}

impl DocumentProcessor for ListProcessor {
    fn name(&self) -> &'static str {
        "ListProcessor"
    }

    fn process(&self, document: &mut Document, _ctx: &PipelineContext) -> Result<()> {
        for page in &mut document.pages {
            let mut expanded: Vec<Block> = Vec::with_capacity(page.blocks.len());

            for mut block in std::mem::take(&mut page.blocks) {
                if block.block_type != BlockType::Text {
                    expanded.push(block);
                    continue;
                }

                let text_lines: Vec<&str> = block
                    .text
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .collect();

                if text_lines.len() > 1 && text_lines.iter().all(|l| Self::strip_list_prefix(l).is_some()) {
                    // Split a multi-bullet layout block into individual clean `ListItem` blocks
                    for (idx, line_str) in text_lines.iter().enumerate() {
                        if let Some(clean) = Self::strip_list_prefix(line_str) {
                            let line_opt = block.lines.get(idx).cloned();
                            let bbox = line_opt.as_ref().map(|l| l.bbox).unwrap_or(block.bbox);
                            let item_block = Block::new(
                                format!("{}_li{}", block.id, idx),
                                bbox,
                                BlockType::ListItem,
                                clean,
                                line_opt.into_iter().collect(),
                            )
                            .with_confidence(block.confidence)
                            .with_needs_review(block.needs_review);
                            expanded.push(item_block);
                        }
                    }
                } else if text_lines.len() == 1 {
                    if let Some(clean) = Self::strip_list_prefix(text_lines[0]) {
                        block.block_type = BlockType::ListItem;
                        block.text = clean;
                    }
                    expanded.push(block);
                } else {
                    expanded.push(block);
                }
            }

            page.blocks = expanded;
        }
        Ok(())
    }
}
