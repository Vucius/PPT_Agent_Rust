use crate::context::pipeline_context::PipelineContext;
use crate::error::Result;
use crate::processors::traits::DocumentProcessor;
use crate::schema::block_type::BlockType;
use crate::schema::document::Document;

pub struct HeadingProcessor;

impl HeadingProcessor {
    /// Computes the character-weighted median font size across the document
    /// so long body paragraphs dominate over short large headings.
    fn compute_median_body_font_size(document: &Document) -> f64 {
        let mut weighted: Vec<(f64, usize)> = document
            .pages
            .iter()
            .flat_map(|p| p.blocks.iter())
            .flat_map(|b| b.lines.iter())
            .flat_map(|l| l.spans.iter())
            .filter(|s| s.font_size > 4.0 && s.font_size < 72.0)
            .map(|s| (s.font_size, s.text.chars().count().max(1)))
            .collect();

        if weighted.is_empty() {
            return 11.0;
        }
        weighted.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let total_weight: usize = weighted.iter().map(|(_, w)| *w).sum();
        let half = total_weight / 2;
        let mut acc = 0usize;
        for (size, w) in weighted {
            acc += w;
            if acc >= half {
                return size;
            }
        }
        11.0
    }

    fn ends_like_sentence(text: &str) -> bool {
        matches!(
            text.chars().last(),
            Some('.' | '。' | ';' | '；' | ',' | '，' | '!' | '！')
        )
    }
}

impl DocumentProcessor for HeadingProcessor {
    fn name(&self) -> &'static str {
        "HeadingProcessor"
    }

    fn process(&self, document: &mut Document, _ctx: &PipelineContext) -> Result<()> {
        let body_median = Self::compute_median_body_font_size(document);

        for page in &mut document.pages {
            for block in &mut page.blocks {
                if block.block_type != BlockType::Text {
                    continue;
                }

                let mut total_size = 0.0;
                let mut count = 0usize;
                let mut has_bold = false;

                for line in &block.lines {
                    for span in &line.spans {
                        total_size += span.font_size;
                        count += 1;

                        let font_name_lower = span.font_name.to_lowercase();
                        if font_name_lower.contains("bold")
                            || font_name_lower.contains("bd")
                            || font_name_lower.contains("heavy")
                            || font_name_lower.contains("black")
                            || font_name_lower.contains("medium")
                            || font_name_lower.contains("semibold")
                        {
                            has_bold = true;
                        }
                    }
                }

                let avg_font_size = if count > 0 {
                    total_size / count as f64
                } else {
                    body_median
                };

                let trimmed_text = block.text.trim();
                let char_count = trimmed_text.chars().count();
                let is_short = char_count > 0 && char_count <= 60;
                let is_single_line = block.lines.len() <= 1 && !trimmed_text.contains('\n');

                if is_short && is_single_line && !Self::ends_like_sentence(trimmed_text) {
                    if avg_font_size >= (body_median * 1.45).max(16.0) {
                        block.block_type = BlockType::Heading1;
                    } else if avg_font_size >= (body_median * 1.20).max(13.0) {
                        block.block_type = BlockType::Heading2;
                    } else if avg_font_size >= body_median * 0.98 && has_bold {
                        block.block_type = BlockType::Heading3;
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::PipelineConfig;
    use crate::context::ServiceRegistry;
    use crate::schema::{bbox::BBox, block::Block, line::Line, page::Page, span::Span};

    fn make_text_block(id: &str, text: &str, font: &str, size: f64) -> Block {
        let bbox = BBox::new(50.0, 50.0, 400.0, 50.0 + size);
        let span = Span::new(text.to_string(), font.to_string(), size, bbox, vec![]);
        let line = Line::new(vec![span], bbox);
        Block::new(id.to_string(), bbox, BlockType::Text, text.to_string(), vec![line])
    }

    #[test]
    fn test_chinese_and_english_relative_headings() {
        let h1 = make_text_block("h1", "2026年度技术报告", "PingFang-Bold", 20.0);
        let p1 = make_text_block("p1", "这是一段正常正文段落内容，以句号结尾。", "PingFang", 11.0);
        let p2 = make_text_block("p2", "第二段正常正文内容用于建立正文中位字号。", "PingFang", 11.0);
        let h3 = make_text_block("h3", "1.1 核心架构设计", "PingFang-Bold", 12.0);

        let mut doc = Document::new(
            "cn.pdf".to_string(),
            vec![Page::new(0, 600.0, 800.0, vec![h1, p1, p2, h3])],
        );
        let ctx = PipelineContext::new(PipelineConfig::default(), ServiceRegistry::new());
        HeadingProcessor.process(&mut doc, &ctx).expect("heading ok");

        assert_eq!(doc.pages[0].blocks[0].block_type, BlockType::Heading1);
        assert_eq!(doc.pages[0].blocks[1].block_type, BlockType::Text);
        assert_eq!(doc.pages[0].blocks[3].block_type, BlockType::Heading3);
    }
}
