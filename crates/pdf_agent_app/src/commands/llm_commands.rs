use crate::message::Message;
use iced::Command;
use pdf_agent_core::config::PipelineConfig;
use pdf_agent_core::providers::traits::{DocumentProvider, LlmImage};
use pdf_agent_core::schema::bbox::BBox;
use pdf_agent_core::schema::document::Document;
use std::path::PathBuf;

pub fn submit_feedback_cmd(
    file_path: Option<PathBuf>,
    document: Document,
    block_id: String,
    feedback: String,
    config: PipelineConfig,
    api_key: String,
) -> Command<Message> {
    let Some((page_idx, _page, prev, target, next)) = document.find_block_location(&block_id)
    else {
        return Command::none();
    };

    let mut document_clone = document.clone();
    let prev_text = prev.map(|b| b.text.clone());
    let target_text = target.text.clone();
    let next_text = next.map(|b| b.text.clone());
    let target_type = target.block_type;
    let target_bbox = target.bbox;

    Command::perform(
        async move {
            let today = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| format!("day_{}", d.as_secs() / 86400))
                .unwrap_or_else(|_| "today".to_string());

            let mut current_used = 0i64;
            if let Ok(db) = pdf_agent_storage::DbConnection::open("pdf_agent.db") {
                current_used = db.get_tokens_used(&today).unwrap_or(0);
                if config.llm.daily_limit > 0 && current_used >= config.llm.daily_limit {
                    return Err(format!(
                        "Daily token quota reached ({} / {}). Adjust limit in Settings.",
                        current_used, config.llm.daily_limit
                    ));
                }
            }

            // Render & crop the selected Block region at high DPI (192 DPI) for multimodal grounding
            let crop_attachment = if let Some(pdf_path) = file_path {
                let dpi = config.models.dpi_ocr.max(150);
                crop_block_as_llm_image(pdf_path, page_idx, target_bbox, dpi).await
            } else {
                None
            };
            let has_image = crop_attachment.is_some();

            let request = pdf_agent_llm::prompt::block_fix::build_multimodal_block_fix_prompt(
                target_type,
                prev_text.as_deref(),
                &target_text,
                next_text.as_deref(),
                &feedback,
                crop_attachment,
            );

            let prompt_chars = request.user_prompt.len()
                + request
                    .system_prompt
                    .as_ref()
                    .map(|s| s.len())
                    .unwrap_or(0);

            let llm_service = pdf_agent_llm::create_llm_service(
                &config.llm.provider,
                api_key,
                config.llm.base_url.clone(),
                config.llm.model_name.clone(),
            );

            let raw_reply = llm_service
                .complete(request)
                .await
                .map_err(|e| e.to_string())?;
            let cleaned_reply = raw_reply.trim();

            document_clone.update_block_text(&block_id, cleaned_reply);

            let renderer = pdf_agent_core::renderers::markdown_renderer::MarkdownRenderer;
            let ctx = pdf_agent_core::context::PipelineContext::new(
                config.clone(),
                pdf_agent_core::context::ServiceRegistry::new(),
            );
            use pdf_agent_core::renderers::traits::DocumentRenderer;
            let new_markdown = renderer
                .render(&document_clone, &ctx)
                .map_err(|e| e.to_string())?;

            let vision_tokens = if has_image { 256 } else { 0 };
            let estimated_tokens =
                ((cleaned_reply.len() + prompt_chars) as i64 / 4).max(1) + vision_tokens;
            let mut total_used = current_used + estimated_tokens;

            if let Ok(db) = pdf_agent_storage::DbConnection::open("pdf_agent.db") {
                let _ = db.increment_tokens_used(
                    &today,
                    estimated_tokens,
                    config.llm.daily_limit.max(estimated_tokens),
                );
                total_used = db.get_tokens_used(&today).unwrap_or(total_used);
            }

            Ok((new_markdown, document_clone, total_used))
        },
        Message::LlmFeedbackResult,
    )
}

async fn crop_block_as_llm_image(
    pdf_path: PathBuf,
    page_idx: usize,
    bbox: BBox,
    dpi: u32,
) -> Option<LlmImage> {
    if bbox.width() <= 1.0 || bbox.height() <= 1.0 {
        return None;
    }

    tokio::task::spawn_blocking(move || {
        let provider = pdf_agent_pdf::PdfProvider::open(&pdf_path).ok()?;
        let (crop_img, _) = provider.render_region(page_idx, bbox, dpi, 6.0).ok()?;
        let png_bytes = pdf_agent_pdf::encode_page_image_png(&crop_img).ok()?;
        Some(LlmImage {
            mime_type: "image/png".to_string(),
            data_base64: pdf_agent_llm::encode_base64(&png_bytes),
        })
    })
    .await
    .ok()
    .flatten()
}
