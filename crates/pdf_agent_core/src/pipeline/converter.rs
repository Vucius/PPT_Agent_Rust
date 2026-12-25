use crate::builders::document_builder::TextDocumentBuilder;
use crate::context::pipeline_context::PipelineContext;
use crate::error::{Error, Result};
use crate::pipeline::cancel_token::CancelToken;
use crate::pipeline::job_event::{JobEvent, JobProgress};
use crate::pipeline::stage::PipelineStage;
use crate::processors::block_relabel_processor::BlockRelabelProcessor;
use crate::processors::debug_processor::DebugProcessor;
use crate::processors::equation_processor::EquationProcessor;
use crate::processors::heading_processor::HeadingProcessor;
use crate::processors::line_merge_processor::LineMergeProcessor;
use crate::processors::list_processor::ListProcessor;
use crate::processors::llm_simple_meta_processor::LlmSimpleMetaProcessor;
use crate::processors::order_processor::OrderProcessor;
use crate::processors::table_merge_processor::TableMergeProcessor;
use crate::processors::table_processor::TableProcessor;
use crate::processors::toc_processor::TocProcessor;
use crate::processors::traits::DocumentProcessor;
use crate::providers::traits::DocumentProvider;
use crate::renderers::html_renderer::HtmlRenderer;
use crate::renderers::json_renderer::JsonRenderer;
use crate::renderers::markdown_renderer::MarkdownRenderer;
use crate::renderers::traits::DocumentRenderer;
use tokio::sync::mpsc::UnboundedSender;

pub struct PdfConverter {
    processors: Vec<Box<dyn DocumentProcessor>>,
}

impl PdfConverter {
    pub fn new() -> Self {
        Self {
            processors: vec![
                Box::new(DebugProcessor),
                Box::new(OrderProcessor),
                Box::new(TableProcessor),
                Box::new(TableMergeProcessor),
                Box::new(HeadingProcessor),
                Box::new(TocProcessor),
                Box::new(EquationProcessor),
                Box::new(ListProcessor),
                Box::new(LineMergeProcessor),
                Box::new(BlockRelabelProcessor),
                Box::new(LlmSimpleMetaProcessor),
            ],
        }
    }

    pub async fn convert(
        &self,
        job_id: &str,
        provider: &dyn DocumentProvider,
        ctx: &PipelineContext,
        cancel_token: &CancelToken,
        event_sender: Option<UnboundedSender<JobEvent>>,
    ) -> Result<(String, crate::schema::document::Document)> {
        let start_time = std::time::Instant::now();
        let total_pages = provider.page_count()?;

        let send_progress = |stage: PipelineStage, current_page: usize| {
            if let Some(ref sender) = event_sender {
                let progress = JobProgress {
                    job_id: job_id.to_string(),
                    stage,
                    current_page,
                    total_pages,
                    elapsed_seconds: start_time.elapsed().as_secs_f32(),
                };
                let _ = sender.send(JobEvent::Progress(progress));
            }
        };

        if cancel_token.is_cancelled() {
            return Err(Error::Cancelled);
        }

        // 1. Loading PDF, Layout Analysis, and Hybrid Native/OCR Extraction with per-page progress
        send_progress(PipelineStage::LoadingPdf, 0);
        let builder = TextDocumentBuilder;
        let mut document =
            builder.build_with_progress(provider, ctx, Some(cancel_token), |stage, page_num| {
                send_progress(stage, page_num);
            })?;

        if cancel_token.is_cancelled() {
            return Err(Error::Cancelled);
        }

        // 2. Running Processors
        send_progress(PipelineStage::RunningProcessors, total_pages);
        for processor in &self.processors {
            if cancel_token.is_cancelled() {
                return Err(Error::Cancelled);
            }
            processor.process(&mut document, ctx)?;
        }

        // 3. Rendering according to configured output_format ("markdown" | "json" | "html")
        send_progress(PipelineStage::Rendering, total_pages);
        if cancel_token.is_cancelled() {
            return Err(Error::Cancelled);
        }

        let output = match ctx.config.output_format.trim().to_ascii_lowercase().as_str() {
            "json" => {
                let val = JsonRenderer.render(&document, ctx)?;
                serde_json::to_string_pretty(&val)?
            }
            "html" => HtmlRenderer.render(&document, ctx)?,
            _ => MarkdownRenderer.render(&document, ctx)?,
        };

        Ok((output, document))
    }
}

impl Default for PdfConverter {
    fn default() -> Self {
        Self::new()
    }
}
