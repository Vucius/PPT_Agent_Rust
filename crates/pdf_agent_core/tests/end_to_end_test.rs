use pdf_agent_core::config::PipelineConfig;
use pdf_agent_core::context::{PipelineContext, ServiceRegistry};
use pdf_agent_core::pipeline::cancel_token::CancelToken;
use pdf_agent_core::pipeline::converter::PdfConverter;
use pdf_agent_core::providers::traits::{DocumentProvider, PageImage};
use pdf_agent_core::schema::bbox::BBox;
use pdf_agent_core::schema::line::Line;
use pdf_agent_core::schema::span::Span;

struct MockDocumentProvider {
    pages_text: Vec<Vec<(String, f64)>>,
}

impl MockDocumentProvider {
    fn new(pages_text: Vec<Vec<(String, f64)>>) -> Self {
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

    fn render_page(&self, _page_index: usize, _dpi: u32) -> pdf_agent_core::Result<PageImage> {
        Ok(PageImage {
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
            .map(|(i, (t, font_size))| {
                let y = (i as f64) * 32.0 + 40.0;
                let bbox = BBox::new(50.0, y, 450.0, y + *font_size + 4.0);
                let span = Span::new(t.clone(), "Helvetica".to_string(), *font_size, bbox, vec![]);
                Line::new(vec![span], bbox)
            })
            .collect();
        Ok(lines)
    }
}

#[tokio::test]
async fn test_end_to_end_markdown_json_html_formats() {
    let provider = MockDocumentProvider::new(vec![
        vec![
            ("Annual Architecture Report".to_string(), 20.0),
            ("This is paragraph 1 with clean native text.".to_string(), 11.0),
            ("$$ E = mc^2 $$".to_string(), 11.0),
        ],
        vec![
            ("- Bullet 1".to_string(), 11.0),
            ("- Bullet 2".to_string(), 11.0),
        ],
    ]);

    let converter = PdfConverter::new();
    let cancel_token = CancelToken::new();

    // Markdown output
    let ctx_md = PipelineContext::new(PipelineConfig::default(), ServiceRegistry::new());
    let (md, doc) = converter
        .convert("job_md", &provider, &ctx_md, &cancel_token, None)
        .await
        .expect("md ok");
    assert_eq!(doc.pages.len(), 2);
    assert!(md.contains("# Annual Architecture Report"));
    // Verify equation is NOT double-wrapped with `$$\n$$ ...`
    assert!(md.contains("$$\nE = mc^2\n$$"));
    assert!(!md.contains("$$\n$$"));
    assert!(md.contains("* Bullet 1"));

    // HTML output
    let cfg_html = PipelineConfig {
        output_format: "html".to_string(),
        ..Default::default()
    };
    let ctx_html = PipelineContext::new(cfg_html, ServiceRegistry::new());
    let (html, _) = converter
        .convert("job_html", &provider, &ctx_html, &cancel_token, None)
        .await
        .expect("html ok");
    assert!(html.contains("<!DOCTYPE html>"));
    assert!(html.contains("<h1>Annual Architecture Report</h1>"));

    // JSON output + PageRange filtering
    let cfg_json = PipelineConfig {
        output_format: "json".to_string(),
        page_range_spec: "2".to_string(),
        ..Default::default()
    };
    let ctx_json = PipelineContext::new(cfg_json, ServiceRegistry::new());
    let (json_out, doc_p2) = converter
        .convert("job_json", &provider, &ctx_json, &cancel_token, None)
        .await
        .expect("json ok");
    assert_eq!(doc_p2.pages.len(), 1);
    assert_eq!(doc_p2.pages[0].index, 1);
    assert!(json_out.contains("Bullet 1"));
}

#[tokio::test]
async fn test_end_to_end_cancellation_aborts_cleanly() {
    let provider = MockDocumentProvider::new(vec![vec![("Line 1".to_string(), 12.0)]]);
    let ctx = PipelineContext::new(PipelineConfig::default(), ServiceRegistry::new());
    let cancel_token = CancelToken::new();
    cancel_token.cancel();

    let res = PdfConverter::new()
        .convert("job_cancel", &provider, &ctx, &cancel_token, None)
        .await;
    assert!(res.is_err());
}
