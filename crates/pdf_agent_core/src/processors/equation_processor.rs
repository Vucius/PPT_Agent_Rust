use crate::context::pipeline_context::PipelineContext;
use crate::error::Result;
use crate::processors::traits::DocumentProcessor;
use crate::schema::block_type::BlockType;
use crate::schema::document::Document;

pub struct EquationProcessor;

impl EquationProcessor {
    fn strip_math_delimiters(raw: &str) -> (String, bool) {
        let trimmed = raw.trim();
        if let Some(inner) = trimmed
            .strip_prefix("$$")
            .and_then(|s| s.strip_suffix("$$"))
        {
            return (inner.trim().to_string(), true);
        }
        if let Some(inner) = trimmed
            .strip_prefix("\\[")
            .and_then(|s| s.strip_suffix("\\]"))
        {
            return (inner.trim().to_string(), true);
        }
        if let Some(inner) = trimmed
            .strip_prefix("<math>")
            .and_then(|s| s.strip_suffix("</math>"))
        {
            return (inner.trim().to_string(), true);
        }
        (trimmed.to_string(), false)
    }

    /// Marker-style `unwrap_math` check: verifies whether the cleaned equation contains
    /// genuine LaTeX or mathematical operators; plain prose mislabeled as Formula is unwrapped.
    fn contains_math_signal(text: &str) -> bool {
        text.chars().any(|c| {
            matches!(
                c,
                '^' | '_' | '\\' | '{' | '}' | '=' | '∑' | '∫' | '√' | '≤' | '≥' | '≠' | '±'
                    | '×' | '÷' | '∞' | '≈' | '∈' | '∀' | '∃' | '∂' | '∇' | 'α'..='ω'
                    | 'Α'..='Ω'
            )
        })
    }

    fn clean_plain_latex_escapes(text: &str) -> String {
        text.replace("\\%", "%")
            .replace("\\$", "$")
            .replace("\\_", "_")
            .replace("\\\\", " ")
            .trim()
            .to_string()
    }
}

impl DocumentProcessor for EquationProcessor {
    fn name(&self) -> &'static str {
        "EquationProcessor"
    }

    fn process(&self, document: &mut Document, _ctx: &PipelineContext) -> Result<()> {
        for page in &mut document.pages {
            for block in &mut page.blocks {
                let (inner, had_fences) = Self::strip_math_delimiters(&block.text);
                if inner.is_empty() {
                    continue;
                }

                if had_fences {
                    if Self::contains_math_signal(&inner) {
                        block.block_type = BlockType::Equation;
                        block.text = inner;
                    } else {
                        block.block_type = BlockType::Text;
                        block.text = Self::clean_plain_latex_escapes(&inner);
                    }
                } else if block.block_type == BlockType::Equation {
                    if Self::contains_math_signal(&inner) {
                        block.text = inner;
                    } else {
                        // Unwrap false-positive layout/OCR formula blocks into plain text
                        block.block_type = BlockType::Text;
                        block.text = Self::clean_plain_latex_escapes(&inner);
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
    use crate::context::pipeline_context::PipelineContext;
    use crate::schema::{bbox::BBox, block::Block, page::Page};

    fn make_block(id: &str, text: &str) -> Block {
        Block::new(
            id.to_string(),
            BBox::new(0.0, 0.0, 10.0, 10.0),
            BlockType::Text,
            text.to_string(),
            vec![],
        )
    }

    #[test]
    fn test_equation_processor() {
        let b1 = make_block("1", "$$ x^2 + y^2 = r^2 $$");
        let b2 = make_block("2", "\\[ E = mc^2 \\]");
        let b3 = make_block("3", "This is normal text $$ inline $$ test.");
        let b4 = Block::new(
            "4".to_string(),
            BBox::new(0.0, 0.0, 10.0, 10.0),
            BlockType::Equation,
            "<math>Just a plain sentence</math>".to_string(),
            vec![],
        );

        let page = Page::new(0, 800.0, 600.0, vec![b1, b2, b3, b4]);
        let mut doc = Document::new("test.pdf".to_string(), vec![page]);
        let ctx = PipelineContext::new(
            crate::config::PipelineConfig::default(),
            crate::context::ServiceRegistry::new(),
        );

        let processor = EquationProcessor;
        processor.process(&mut doc, &ctx).expect("eq ok");

        assert_eq!(doc.pages[0].blocks[0].block_type, BlockType::Equation);
        assert_eq!(doc.pages[0].blocks[0].text, "x^2 + y^2 = r^2");
        assert_eq!(doc.pages[0].blocks[1].block_type, BlockType::Equation);
        assert_eq!(doc.pages[0].blocks[1].text, "E = mc^2");
        assert_eq!(doc.pages[0].blocks[2].block_type, BlockType::Text);
        // Plain text inside <math> should be unwrapped back to Text
        assert_eq!(doc.pages[0].blocks[3].block_type, BlockType::Text);
        assert_eq!(doc.pages[0].blocks[3].text, "Just a plain sentence");
    }
}
