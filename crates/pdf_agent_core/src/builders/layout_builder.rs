use crate::context::pipeline_context::PipelineContext;
use crate::providers::traits::{DocumentProvider, LayoutService};
use crate::schema::bbox::BBox;
use crate::schema::block::Block;

pub struct LayoutBuilder;

impl LayoutBuilder {
    pub fn build_layout(
        &self,
        provider: &dyn DocumentProvider,
        ctx: &PipelineContext,
        page_idx: usize,
    ) -> Vec<Block> {
        let Some(layout_service) = ctx.registry.get::<LayoutService>() else {
            return vec![];
        };

        let dpi = ctx.config.models.dpi_layout.max(72);
        let Ok(page_image) = provider.render_page(page_idx, dpi) else {
            return vec![];
        };
        if page_image.width == 0 || page_image.height == 0 {
            return vec![];
        }

        let Ok(mut blocks) =
            layout_service.detect_layout(&page_image.bytes, page_image.width, page_image.height)
        else {
            return vec![];
        };

        // Normalize detected pixel coordinates into unified PDF page point coordinates.
        if let Ok((page_w, page_h)) = provider.page_size(page_idx) {
            if page_w > 0.0 && page_h > 0.0 {
                let sx = page_w / page_image.width as f64;
                let sy = page_h / page_image.height as f64;
                for block in &mut blocks {
                    block.bbox = BBox::new(
                        (block.bbox.x0 * sx).clamp(0.0, page_w),
                        (block.bbox.y0 * sy).clamp(0.0, page_h),
                        (block.bbox.x1 * sx).clamp(0.0, page_w),
                        (block.bbox.y1 * sy).clamp(0.0, page_h),
                    );
                }
            }
        }

        blocks
    }
}
