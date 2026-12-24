use crate::context::pipeline_context::PipelineContext;
use crate::providers::traits::{DocumentProvider, OcrService};
use crate::schema::line::Line;

pub struct OcrBuilder;

impl OcrBuilder {
    pub fn build_ocr_lines(
        &self,
        provider: &dyn DocumentProvider,
        ctx: &PipelineContext,
        page_idx: usize,
    ) -> Vec<Line> {
        if let Some(ocr_service) = ctx.registry.get::<OcrService>() {
            if let Ok(page_image) = provider.render_page(page_idx, 192) {
                if let Ok(ocr_lines) = ocr_service.recognize_text(&page_image.bytes, page_image.width, page_image.height) {
                    return ocr_lines;
                }
            }
        }
        vec![]
    }
}
