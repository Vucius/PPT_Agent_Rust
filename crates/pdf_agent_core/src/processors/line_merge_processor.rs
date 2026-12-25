use crate::context::pipeline_context::PipelineContext;
use crate::error::Result;
use crate::processors::traits::DocumentProcessor;
use crate::schema::block::Block;
use crate::schema::block_type::BlockType;
use crate::schema::document::Document;

pub struct LineMergeProcessor;

impl LineMergeProcessor {
    fn is_cjk(c: char) -> bool {
        matches!(
            c as u32,
            0x3000..=0x303F
                | 0x3400..=0x4DBF
                | 0x4E00..=0x9FFF
                | 0xF900..=0xFAFF
                | 0xFF00..=0xFFEF
        )
    }

    fn join_prose(left: &str, right: &str) -> String {
        let a = left.trim_end();
        let b = right.trim_start();
        if a.is_empty() {
            return b.to_string();
        }
        if b.is_empty() {
            return a.to_string();
        }

        // De-hyphenate wrapped English words like "docu-" + "ment" -> "document"
        if let (Some(stripped), Some(first_b)) = (a.strip_suffix('-'), b.chars().next()) {
            let prev_is_alpha = stripped
                .chars()
                .last()
                .is_some_and(|c| c.is_ascii_alphabetic());
            if prev_is_alpha && first_b.is_ascii_lowercase() {
                return format!("{}{}", stripped, b);
            }
        }

        let last_a = a.chars().last();
        let first_b = b.chars().next();
        if last_a.is_some_and(Self::is_cjk) || first_b.is_some_and(Self::is_cjk) {
            format!("{}{}", a, b)
        } else {
            format!("{} {}", a, b)
        }
    }

    fn avg_line_height(block: &Block) -> f64 {
        if block.lines.is_empty() {
            return block.bbox.height().clamp(10.0, 24.0);
        }
        let sum: f64 = block
            .lines
            .iter()
            .map(|l| l.bbox.height().max(8.0))
            .sum();
        (sum / block.lines.len() as f64).clamp(10.0, 28.0)
    }
}

impl DocumentProcessor for LineMergeProcessor {
    fn name(&self) -> &'static str {
        "LineMergeProcessor"
    }

    fn process(&self, document: &mut Document, _ctx: &PipelineContext) -> Result<()> {
        for page in &mut document.pages {
            if page.blocks.is_empty() {
                continue;
            }

            let mut merged_blocks = Vec::new();
            let mut current_block: Option<Block> = None;

            for block in std::mem::take(&mut page.blocks) {
                if let Some(mut curr) = current_block {
                    // Top-left coordinate space: `curr` is above `block` (`curr.y1 <= block.y0`)
                    let y_gap = block.bbox.y0 - curr.bbox.y1;
                    let line_h = Self::avg_line_height(&curr).max(Self::avg_line_height(&block));
                    let max_merge_gap = (line_h * 1.15).max(14.0);

                    let overlap_x = curr.bbox.x0 < block.bbox.x1 && curr.bbox.x1 > block.bbox.x0;
                    let left_indent_diff = (curr.bbox.x0 - block.bbox.x0).abs();
                    let same_column = overlap_x && left_indent_diff <= 60.0;

                    let same_mergeable_type = curr.block_type == block.block_type
                        && (curr.block_type == BlockType::Text
                            || curr.block_type == BlockType::Table);

                    if same_mergeable_type
                        && y_gap >= -6.0
                        && y_gap <= max_merge_gap
                        && (curr.block_type == BlockType::Table && overlap_x || same_column)
                    {
                        if curr.block_type == BlockType::Table {
                            let has_separator = curr.text.lines().any(|l| l.contains("---"));
                            if !has_separator && curr.text.lines().count() == 1 && curr.text.contains('|') {
                                let col_count = curr.text.matches('|').count().saturating_sub(1).max(1);
                                let mut separator = String::from("|");
                                for _ in 0..col_count {
                                    separator.push_str(" --- |");
                                }
                                curr.text = format!(
                                    "{}\n{}\n{}",
                                    curr.text.trim(),
                                    separator,
                                    block.text.trim()
                                );
                            } else {
                                curr.text = format!("{}\n{}", curr.text.trim(), block.text.trim());
                            }
                        } else {
                            curr.text = Self::join_prose(&curr.text, &block.text);
                        }
                        curr.bbox = curr.bbox.merge(&block.bbox);
                        curr.lines.extend(block.lines);
                        curr.confidence = curr.confidence.min(block.confidence);
                        curr.needs_review = curr.needs_review || block.needs_review;
                        current_block = Some(curr);
                    } else {
                        merged_blocks.push(curr);
                        current_block = Some(block);
                    }
                } else {
                    current_block = Some(block);
                }
            }

            if let Some(curr) = current_block {
                merged_blocks.push(curr);
            }

            // Unwrap soft line breaks inside multi-line prose blocks (preserving Table/Code/Equation/List)
            for block in &mut merged_blocks {
                if block.block_type == BlockType::Text && block.text.contains('\n') {
                    let mut folded = String::new();
                    for part in block.text.lines() {
                        folded = Self::join_prose(&folded, part);
                    }
                    block.text = folded;
                }
            }

            page.blocks = merged_blocks;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::PipelineConfig;
    use crate::context::ServiceRegistry;
    use crate::schema::{bbox::BBox, page::Page};

    fn text_block(id: &str, text: &str, x0: f64, y0: f64, x1: f64, y1: f64) -> Block {
        Block::new(
            id.to_string(),
            BBox::new(x0, y0, x1, y1),
            BlockType::Text,
            text.to_string(),
            vec![],
        )
    }

    #[test]
    fn test_merges_adjacent_english_and_dehyphenates() {
        let b1 = text_block("b1", "High-perfor-", 50.0, 100.0, 500.0, 114.0);
        let b2 = text_block("b2", "mance PDF engine.", 50.0, 120.0, 300.0, 134.0);
        let b3 = text_block("b3", "Next paragraph.", 50.0, 180.0, 300.0, 194.0);

        let mut doc = Document::new(
            "t.pdf".to_string(),
            vec![Page::new(0, 600.0, 800.0, vec![b1, b2, b3])],
        );
        let ctx = PipelineContext::new(PipelineConfig::default(), ServiceRegistry::new());
        LineMergeProcessor.process(&mut doc, &ctx).expect("merge ok");

        assert_eq!(doc.pages[0].blocks.len(), 2);
        assert_eq!(doc.pages[0].blocks[0].text, "High-performance PDF engine.");
        assert_eq!(doc.pages[0].blocks[1].text, "Next paragraph.");
    }

    #[test]
    fn test_merges_adjacent_cjk_without_spurious_space() {
        let b1 = text_block("b1", "本项目基于轻量化", 50.0, 100.0, 480.0, 116.0);
        let b2 = text_block("b2", "推理引擎实现解析。", 50.0, 122.0, 400.0, 138.0);

        let mut doc = Document::new(
            "cjk.pdf".to_string(),
            vec![Page::new(0, 600.0, 800.0, vec![b1, b2])],
        );
        let ctx = PipelineContext::new(PipelineConfig::default(), ServiceRegistry::new());
        LineMergeProcessor.process(&mut doc, &ctx).expect("merge ok");

        assert_eq!(doc.pages[0].blocks.len(), 1);
        assert_eq!(doc.pages[0].blocks[0].text, "本项目基于轻量化推理引擎实现解析。");
    }
}
