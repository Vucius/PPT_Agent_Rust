use crate::builders::layout_builder::LayoutBuilder;
use crate::builders::line_builder::LineBuilder;
use crate::builders::ocr_builder::OcrBuilder;
use crate::builders::quality_checker::QualityChecker;
use crate::builders::structure_builder::StructureBuilder;
use crate::config::PageRange;
use crate::context::pipeline_context::PipelineContext;
use crate::error::{Error, Result};
use crate::pipeline::cancel_token::CancelToken;
use crate::pipeline::stage::PipelineStage;
use crate::providers::traits::DocumentProvider;
use crate::schema::document::Document;
use crate::schema::page::Page;

pub trait DocumentBuilder {
    fn build(&self, provider: &dyn DocumentProvider, ctx: &PipelineContext) -> Result<Document>;
}

pub struct TextDocumentBuilder;

impl TextDocumentBuilder {
    /// Builds the `Document` AST while emitting real per-page stage progress
    /// and honoring cooperative cancellation between pages.
    pub fn build_with_progress<F>(
        &self,
        provider: &dyn DocumentProvider,
        ctx: &PipelineContext,
        cancel_token: Option<&CancelToken>,
        mut on_progress: F,
    ) -> Result<Document>
    where
        F: FnMut(PipelineStage, usize),
    {
        let page_count = provider.page_count()?;
        let page_range = PageRange::parse(&ctx.config.page_range_spec);
        let ocr_mode = ctx.config.ocr_mode.trim().to_ascii_lowercase();
        let low_conf_thresh = ctx.config.models.low_confidence_threshold;

        let mut pages = Vec::with_capacity(page_count);

        let layout_builder = LayoutBuilder;
        let line_builder = LineBuilder;
        let ocr_builder = OcrBuilder;
        let structure_builder = StructureBuilder;

        for page_idx in 0..page_count {
            if cancel_token.is_some_and(|t| t.is_cancelled()) {
                return Err(Error::Cancelled);
            }
            if !page_range.includes(page_idx, page_count) {
                continue;
            }

            let display_page = page_idx + 1;
            on_progress(PipelineStage::LayoutAnalysis, display_page);
            let (width, height) = provider.page_size(page_idx)?;

            // 1. Detect page layout at 96 DPI (normalized to PDF page point coordinates)
            let layout_blocks = layout_builder.build_layout(provider, ctx, page_idx);

            // 2. Two-phase hybrid text extraction respecting `ocr_mode` ("never" | "always" | "auto")
            let mut lines = match ocr_mode.as_str() {
                "never" => provider.extract_native_text(page_idx)?,
                "always" => {
                    on_progress(PipelineStage::Ocr, display_page);
                    let ocr_lines = ocr_builder.build_ocr_lines(provider, ctx, page_idx);
                    if ocr_lines.is_empty() {
                        provider.extract_native_text(page_idx)?
                    } else {
                        ocr_lines
                    }
                }
                _ => {
                    let native_lines = provider.extract_native_text(page_idx)?;
                    let report = QualityChecker::assess_page(&native_lines, &layout_blocks);

                    if report.degrade_full_page {
                        on_progress(PipelineStage::Ocr, display_page);
                        let ocr_lines = ocr_builder.build_ocr_lines(provider, ctx, page_idx);
                        if ocr_lines.is_empty() {
                            native_lines
                        } else {
                            ocr_lines
                        }
                    } else if !report.uncovered_block_indices.is_empty() {
                        on_progress(PipelineStage::Ocr, display_page);
                        let mut merged_lines = native_lines;
                        for &b_idx in &report.uncovered_block_indices {
                            if let Some(target_block) = layout_blocks.get(b_idx) {
                                let region_ocr = ocr_builder.build_region_ocr_lines(
                                    provider,
                                    ctx,
                                    page_idx,
                                    target_block.bbox,
                                );
                                if !region_ocr.is_empty() {
                                    merged_lines.retain(|l| {
                                        !(QualityChecker::line_belongs_to_box(
                                            &l.bbox,
                                            &target_block.bbox,
                                        ) && QualityChecker::is_line_garbled(l))
                                    });
                                    merged_lines.extend(region_ocr);
                                }
                            }
                        }
                        merged_lines
                    } else {
                        native_lines
                    }
                }
            };

            lines = line_builder.group_lines(lines);

            // 3. Assemble structured Document AST with confidence propagation
            let blocks = structure_builder.build_structure_with_threshold(
                page_idx,
                layout_blocks,
                lines,
                low_conf_thresh,
            );

            pages.push(Page::new(page_idx, width, height, blocks));
        }

        Ok(Document::new("extracted_document".to_string(), pages))
    }
}

impl DocumentBuilder for TextDocumentBuilder {
    fn build(&self, provider: &dyn DocumentProvider, ctx: &PipelineContext) -> Result<Document> {
        self.build_with_progress(provider, ctx, None, |_, _| {})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::PipelineConfig;
    use crate::context::ServiceRegistry;
    use crate::providers::traits::{LayoutProvider, LayoutService, OcrProvider, OcrService, PageImage};
    use crate::schema::bbox::BBox;
    use crate::schema::block::Block;
    use crate::schema::block_type::BlockType;
    use crate::schema::line::Line;
    use crate::schema::span::Span;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    struct HybridTestProvider {
        native_lines: Vec<Line>,
    }

    impl DocumentProvider for HybridTestProvider {
        fn page_count(&self) -> Result<usize> {
            Ok(1)
        }
        fn page_size(&self, _page_index: usize) -> Result<(f64, f64)> {
            Ok((600.0, 800.0))
        }
        fn render_page(&self, _page_index: usize, dpi: u32) -> Result<PageImage> {
            let w = ((600.0 * dpi as f64) / 72.0) as u32;
            let h = ((800.0 * dpi as f64) / 72.0) as u32;
            Ok(PageImage {
                width: w,
                height: h,
                bytes: vec![255u8; (w as usize) * (h as usize) * 4],
            })
        }
        fn extract_native_text(&self, _page_index: usize) -> Result<Vec<Line>> {
            Ok(self.native_lines.clone())
        }
    }

    struct StubLayoutProvider;
    impl LayoutProvider for StubLayoutProvider {
        fn detect_layout(&self, _img: &[u8], width: u32, height: u32) -> Result<Vec<Block>> {
            // Return one covered Text block at top and one uncovered scanned Table block below
            let sx = width as f64 / 600.0;
            let sy = height as f64 / 800.0;
            Ok(vec![
                Block::new(
                    "l0".to_string(),
                    BBox::new(30.0 * sx, 30.0 * sy, 500.0 * sx, 100.0 * sy),
                    BlockType::Text,
                    String::new(),
                    vec![],
                )
                .with_confidence(0.95),
                Block::new(
                    "l1".to_string(),
                    BBox::new(30.0 * sx, 200.0 * sy, 500.0 * sx, 400.0 * sy),
                    BlockType::Table,
                    String::new(),
                    vec![],
                )
                .with_confidence(0.68)
                .with_needs_review(true),
            ])
        }
    }

    struct CountingOcrProvider {
        calls: Arc<AtomicUsize>,
    }
    impl OcrProvider for CountingOcrProvider {
        fn recognize_text(&self, _img: &[u8], width: u32, height: u32) -> Result<Vec<Line>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let bbox = BBox::new(10.0, 10.0, (width as f64 - 10.0).max(20.0), (height as f64 * 0.3).max(20.0));
            let span = Span::new(
                "| Col A | Col B |".to_string(),
                "OCR(conf=0.71)".to_string(),
                12.0,
                bbox,
                vec![],
            );
            Ok(vec![Line::new(vec![span], bbox)])
        }
    }

    #[test]
    fn test_hybrid_regional_crop_ocr_and_low_confidence_flag() {
        let native_bbox = BBox::new(40.0, 45.0, 450.0, 65.0);
        let native_line = Line::new(
            vec![Span::new(
                "Clean native paragraph text.".to_string(),
                "Helvetica".to_string(),
                12.0,
                native_bbox,
                vec![],
            )],
            native_bbox,
        );
        let provider = HybridTestProvider {
            native_lines: vec![native_line],
        };

        let ocr_calls = Arc::new(AtomicUsize::new(0));
        let mut registry = ServiceRegistry::new();
        registry.register(Arc::new(LayoutService::new(Arc::new(StubLayoutProvider))));
        registry.register(Arc::new(OcrService::new(Arc::new(CountingOcrProvider {
            calls: ocr_calls.clone(),
        }))));

        let ctx = PipelineContext::new(PipelineConfig::default(), registry);
        let doc = TextDocumentBuilder.build(&provider, &ctx).expect("build ok");

        assert_eq!(ocr_calls.load(Ordering::SeqCst), 1);
        assert_eq!(doc.pages.len(), 1);
        assert_eq!(doc.pages[0].blocks.len(), 2);
        assert_eq!(doc.pages[0].blocks[0].text, "Clean native paragraph text.");
        assert!(!doc.pages[0].blocks[0].needs_review);
        assert_eq!(doc.pages[0].blocks[1].block_type, BlockType::Table);
        assert_eq!(doc.pages[0].blocks[1].text, "| Col A | Col B |");
        assert!(doc.pages[0].blocks[1].needs_review);
    }
}
