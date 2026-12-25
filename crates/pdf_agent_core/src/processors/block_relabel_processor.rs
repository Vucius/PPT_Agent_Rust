use crate::context::pipeline_context::PipelineContext;
use crate::error::Result;
use crate::processors::traits::DocumentProcessor;
use crate::schema::block_type::BlockType;
use crate::schema::document::Document;

pub struct BlockRelabelProcessor;

impl DocumentProcessor for BlockRelabelProcessor {
    fn name(&self) -> &'static str {
        "BlockRelabelProcessor"
    }

    fn process(&self, document: &mut Document, _ctx: &PipelineContext) -> Result<()> {
        for page in &mut document.pages {
            for block in &mut page.blocks {
                let text = block.text.trim();

                // Primarily focus on refining blocks currently labeled as generic Text.
                if block.block_type == BlockType::Text {
                    if text.is_empty() {
                        continue;
                    }

                    // Placeholder hook for caption/heuristic or LLM-assisted relabeling.
                    let _ = text.starts_with("Fig.") || text.starts_with("Figure");
                }
            }
        }
        Ok(())
    }
}
