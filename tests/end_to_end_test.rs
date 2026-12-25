use pdf_agent_core::config::PipelineConfig;
use pdf_agent_core::context::{PipelineContext, ServiceRegistry};
use pdf_agent_core::pipeline::cancel_token::CancelToken;
use pdf_agent_core::pipeline::converter::PdfConverter;
use pdf_agent_core::providers::traits::DocumentProvider;
use pdf_agent_core::schema::bbox::BBox;
use pdf_agent_core::schema::line::Line;
use pdf_agent_core::schema::span::Span;

struct MockDocumentProvider {
    pages_text: Vec<Vec<String>>,
}

impl MockDocumentProvider {
    fn new(pages_text: Vec<Vec<String>>) -> Self {
        Self { pages_text }
    }
}

impl DocumentProvider for MockDocumentProvider {
    fn page_count(&self) -> pdf_agent_core::Result<usize> {
        Ok(self.pages_text.len())
    }

    fn page_size(&self, _page_index: usize) -> pdf_agent_core::Result<(f64, f64)> {
        Ok((612.0, 792.0))
    }

    fn render_page(&self, _page_index: usize, _dpi: u32) -> pdf_agent_core::Result<pdf_agent_core::providers::traits::PageImage> {
        Ok(pdf_agent_core::providers::traits::PageImage {
            width: 100,
            height: 100,
            bytes: vec![255; 100 * 100 * 4],
        })
    }

    fn extract_native_text(&self, page_index: usize) -> pdf_agent_core::Result<Vec<Line>> {
        let texts = &self.pages_text[page_index];
        let lines = texts
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let y = (i as f64) * 20.0 + 10.0;
                let span = Span::new(t.clone(), "Helvetica".to_string(), 12.0, BBox::new(10.0, y, 200.0, y + 15.0), vec![]);
                Line::new(vec![span], BBox::new(10.0, y, 200.0, y + 15.0))
            })
            .collect();
        Ok(lines)
    }
}

#[tokio::test]
async fn test_end_to_end_mock_conversion() {
    let provider = MockDocumentProvider::new(vec![
        vec!["# Document Title".to_string(), "This is paragraph 1.".to_string()],
        vec!["- Bullet 1".to_string(), "- Bullet 2".to_string()],
    ]);

    let config = PipelineConfig::default();
    let registry = ServiceRegistry::new();
    let ctx = PipelineContext::new(config, registry);
    let cancel_token = CancelToken::new();
    let converter = PdfConverter::new();

    let (markdown, document) = converter
        .convert("job_e2e_test", &provider, &ctx, &cancel_token, None)
        .await
        .unwrap();

    assert_eq!(document.pages.len(), 2);
    assert!(!markdown.is_empty());
}
