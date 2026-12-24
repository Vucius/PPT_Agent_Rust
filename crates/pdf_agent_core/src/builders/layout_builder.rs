use crate::context::pipeline_context::PipelineContext;
use crate::providers::traits::{DocumentProvider, LayoutService};
use crate::schema::block::Block;

pub struct LayoutBuilder;

impl LayoutBuilder {
    pub fn build_layout(
        &self,
        provider: &dyn DocumentProvider,
        ctx: &PipelineContext,
        page_idx: usize,
    ) -> Vec<Block> {
        if let Some(layout_service) = ctx.registry.get::<LayoutService>() {
            if let Ok(page_image) = provider.render_page(page_idx, 96) {
                if let Ok(blocks) = layout_service.detect_layout(&page_image.bytes, page_image.width, page_image.height) {
                    return blocks;
                }
            }
        }
        vec![]
    }
}
