use crate::builders::layout_builder::LayoutBuilder;
use crate::builders::line_builder::LineBuilder;
use crate::builders::ocr_builder::OcrBuilder;
use crate::builders::structure_builder::StructureBuilder;
use crate::context::pipeline_context::PipelineContext;
use crate::error::Result;
use crate::providers::traits::DocumentProvider;
use crate::schema::document::Document;
use crate::schema::page::Page;

pub trait DocumentBuilder {
    fn build(&self, provider: &dyn DocumentProvider, ctx: &PipelineContext) -> Result<Document>;
}

pub struct TextDocumentBuilder;

impl DocumentBuilder for TextDocumentBuilder {
    fn build(&self, provider: &dyn DocumentProvider, ctx: &PipelineContext) -> Result<Document> {
        let page_count = provider.page_count()?;
        let mut pages = Vec::with_capacity(page_count);

        let layout_builder = LayoutBuilder;
        let line_builder = LineBuilder;
        let ocr_builder = OcrBuilder;
        let structure_builder = StructureBuilder;

        for page_idx in 0..page_count {
            let (width, height) = provider.page_size(page_idx)?;
            let mut lines = provider.extract_native_text(page_idx)?;

            // 1. OCR Fallback if no native text
            if lines.is_empty() {
                lines = ocr_builder.build_ocr_lines(provider, ctx, page_idx);
            }

            lines = line_builder.group_lines(lines);

            // 2. Layout Detection
            let layout_blocks = layout_builder.build_layout(provider, ctx, page_idx);

            // 3. Structure building
            let blocks = structure_builder.build_structure(page_idx, layout_blocks, lines);

            pages.push(Page::new(page_idx, width, height, blocks));
        }

        Ok(Document::new("extracted_document".to_string(), pages))
    }
}
