use crate::app::App;
use crate::commands::settings_commands::{
    load_recent_jobs_count, persist_conversion_job, save_settings_cmd, RuntimeReadiness,
};
use crate::message::{Message, Route};
use crate::state::preview_state::{markdown_scroll_id, pdf_scroll_id};
use crate::state::MainState;
use iced::widget::scrollable::{self, RelativeOffset};
use iced::widget::text_editor;
use iced::Command;

/// Maximum number of versions kept in the undo/redo history stack.
/// Defined in ui-interaction-spec.md §6.3 — "最大深度: 20 版本".
const MAX_HISTORY_DEPTH: usize = 20;

/// Central message handler — delegates from `App::update`.
///
/// Every `Message` variant is handled here to keep `app.rs` as a thin
/// Application-trait skeleton (< 200 lines).
pub fn handle_message(app: &mut App, message: Message) -> Command<Message> {
    match message {
        // ─── 路由 ───
        Message::TabChanged(route) => {
            app.route = route;
            if route == Route::Settings {
                app.runtime_readiness = RuntimeReadiness::probe(&app.config);
                app.preview.recent_jobs_count = load_recent_jobs_count();
            }
            Command::none()
        }

        // ─── PDF 文件操作 ───
        Message::OpenFileClicked => crate::commands::file_commands::pick_file_cmd(),

        Message::FileDropped(path) => crate::commands::file_commands::load_pdf_cmd(path),

        Message::PdfLoaded { path, page_count } => {
            app.current_file_path = Some(path.clone());
            app.main_state = MainState::PdfLoaded {
                file_path: path.clone(),
                page_count,
            };
            app.current_page_index = 0;
            app.total_pages = page_count;
            app.rendered_page_image = None;
            app.cached_pdf_handle = None;
            app.is_loading_image = true;
            app.image_error = None;
            crate::commands::file_commands::render_page_cmd(path, 0, 150)
        }

        Message::PdfLoadFailed(err) => {
            app.main_state = MainState::Failed {
                file_path: None,
                error: err,
            };
            Command::none()
        }

        Message::PageChanged(page_index) => {
            if let Some(ref path) = app.current_file_path {
                if page_index < app.total_pages {
                    app.current_page_index = page_index;
                    app.is_loading_image = true;
                    app.image_error = None;
                    app.cached_pdf_handle = None;
                    app.preview.pdf_scroll_offset = 0.0;
                    app.preview.markdown_scroll_offset = 0.0;

                    let render_cmd = crate::commands::file_commands::render_page_cmd(
                        path.clone(),
                        page_index,
                        app.config.models.dpi_preview.max(120),
                    );
                    let snap_pdf =
                        scrollable::snap_to(pdf_scroll_id(), RelativeOffset { x: 0.0, y: 0.0 });
                    if app.preview.sync_enabled || app.preview.page_scope_only {
                        let snap_md = scrollable::snap_to(
                            markdown_scroll_id(),
                            RelativeOffset { x: 0.0, y: 0.0 },
                        );
                        return Command::batch(vec![render_cmd, snap_pdf, snap_md]);
                    }
                    return Command::batch(vec![render_cmd, snap_pdf]);
                }
            }
            Command::none()
        }

        Message::PageImageLoaded { page_index, image } => {
            if page_index == app.current_page_index {
                app.rendered_page_image = Some(image);
                app.is_loading_image = false;
                refresh_pdf_overlay_handle(app);
            }
            Command::none()
        }

        Message::PageImageLoadFailed(err) => {
            app.is_loading_image = false;
            app.image_error = Some(err);
            Command::none()
        }

        Message::PdfScrolled(viewport) => {
            let y = viewport.relative_offset().y.clamp(0.0, 1.0);
            app.preview.pdf_scroll_offset = y;
            if app.preview.sync_enabled && (y - app.preview.markdown_scroll_offset).abs() > 0.02 {
                app.preview.markdown_scroll_offset = y;
                return scrollable::snap_to(markdown_scroll_id(), RelativeOffset { x: 0.0, y });
            }
            Command::none()
        }

        Message::MarkdownScrolled(viewport) => {
            let y = viewport.relative_offset().y.clamp(0.0, 1.0);
            app.preview.markdown_scroll_offset = y;
            if app.preview.sync_enabled && (y - app.preview.pdf_scroll_offset).abs() > 0.02 {
                app.preview.pdf_scroll_offset = y;
                return scrollable::snap_to(pdf_scroll_id(), RelativeOffset { x: 0.0, y });
            }
            Command::none()
        }

        Message::ToggleSyncScroll => {
            app.preview.sync_enabled = !app.preview.sync_enabled;
            Command::none()
        }

        Message::TogglePageMarkdownScope => {
            app.preview.page_scope_only = !app.preview.page_scope_only;
            Command::none()
        }

        Message::JumpNextReviewBlock => {
            if let MainState::Converted { document, .. } = &app.main_state {
                if let Some((next_id, target_page, ratio_y)) =
                    find_next_review_block(document, app.selected_block_id.as_deref())
                {
                    app.selected_block_id = Some(next_id);
                    let cmd = sync_to_block_position(app, target_page, ratio_y);
                    refresh_pdf_overlay_handle(app);
                    return cmd;
                }
            }
            Command::none()
        }

        // ─── 转换流程 ───
        Message::ConvertClicked => {
            if let Some(ref file_path) = app.current_file_path {
                let job_id = format!(
                    "job_{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_millis()
                );
                app.current_job_id = Some(job_id.clone());

                return crate::commands::conversion_commands::start_conversion_cmd(
                    job_id,
                    file_path.clone(),
                    app.config.clone(),
                    app.api_key.clone(),
                    app.job_manager.clone(),
                    app.event_receiver.clone(),
                );
            }
            Command::none()
        }

        Message::ConvertJobStarted(job_id) => {
            if let Some(ref path) = app.current_file_path {
                app.main_state = MainState::Converting {
                    file_path: path.clone(),
                    progress: pdf_agent_core::pipeline::job_event::JobProgress {
                        job_id,
                        stage: pdf_agent_core::pipeline::stage::PipelineStage::Idle,
                        current_page: 0,
                        total_pages: 0,
                        elapsed_seconds: 0.0,
                    },
                };
            }
            Command::none()
        }

        Message::JobProgressUpdate(progress) => {
            if let Some(ref path) = app.current_file_path {
                app.main_state = MainState::Converting {
                    file_path: path.clone(),
                    progress,
                };
            }
            Command::none()
        }

        Message::JobFinished {
            job_id,
            markdown,
            document,
        } => {
            if let Some(ref path) = app.current_file_path {
                persist_conversion_job(
                    &job_id,
                    path,
                    document.pages.len(),
                    Some(&markdown),
                    None,
                );
                app.preview.recent_jobs_count = load_recent_jobs_count();
                app.main_state = MainState::Converted {
                    file_path: path.clone(),
                    markdown: markdown.clone(),
                    document: document.clone(),
                };
                app.history = vec![(document, markdown)];
                app.history_index = 0;
                app.selected_block_id = None;
                app.preview.is_direct_editing = false;
                app.diff_mode = false;
                app.patch_preview = None;
                refresh_pdf_overlay_handle(app);
            }
            Command::none()
        }

        Message::JobFailed { job_id, error } => {
            if let Some(ref path) = app.current_file_path {
                persist_conversion_job(&job_id, path, app.total_pages, None, Some(&error));
                app.preview.recent_jobs_count = load_recent_jobs_count();
            }
            app.main_state = MainState::Failed {
                file_path: app.current_file_path.clone(),
                error,
            };
            Command::none()
        }

        Message::CancelClicked => {
            if let Some(ref job_id) = app.current_job_id {
                app.job_manager.cancel_job(job_id);
            }
            if let Some(ref path) = app.current_file_path {
                app.main_state = MainState::PdfLoaded {
                    file_path: path.clone(),
                    page_count: app.total_pages,
                };
            } else {
                app.main_state = MainState::Empty;
            }
            Command::none()
        }

        // ─── LLM 反馈 ───
        Message::FeedbackInputChanged(input) => {
            app.feedback_input = input;
            Command::none()
        }

        Message::SubmitFeedbackClicked => {
            if app.preview.is_patching {
                return Command::none();
            }
            if let Some(ref block_id) = app.selected_block_id {
                if let MainState::Converted { document, .. } = &app.main_state {
                    app.preview.is_patching = true;
                    app.image_error = None;
                    let cmd = crate::commands::llm_commands::submit_feedback_cmd(
                        app.current_file_path.clone(),
                        document.clone(),
                        block_id.clone(),
                        app.feedback_input.clone(),
                        app.config.clone(),
                        app.api_key.clone(),
                    );
                    app.feedback_input.clear();
                    return cmd;
                }
            }
            Command::none()
        }

        Message::LlmFeedbackResult(result) => {
            app.preview.is_patching = false;
            match result {
                Ok((new_markdown, document_clone, total_used)) => {
                    app.preview.tokens_used_today = total_used;
                    app.patch_preview = Some(new_markdown.clone());
                    app.diff_mode = true;
                    app.history.truncate(app.history_index + 1);
                    app.history.push((document_clone, new_markdown));

                    // Enforce max history depth (ui-interaction-spec §6.3)
                    while app.history.len() > MAX_HISTORY_DEPTH {
                        app.history.remove(0);
                        if app.history_index > 0 {
                            app.history_index -= 1;
                        }
                    }
                }
                Err(e) => {
                    app.image_error = Some(format!("LLM Feedback error: {}", e));
                }
            }
            Command::none()
        }

        Message::BlockSelected(id_opt) => {
            app.selected_block_id = id_opt.clone();
            app.preview.is_direct_editing = false;
            let mut cmd = Command::none();
            if let Some(ref block_id) = id_opt {
                let target_loc = if let MainState::Converted { document, .. } = &app.main_state {
                    document
                        .find_block_location(block_id)
                        .map(|(p_idx, page, _, b, _)| {
                            let ratio = (((b.bbox.y0 + b.bbox.y1) * 0.5) / page.height.max(1.0))
                                .clamp(0.0, 1.0) as f32;
                            (p_idx, ratio)
                        })
                } else {
                    None
                };

                if let Some((target_page, ratio_y)) = target_loc {
                    cmd = sync_to_block_position(app, target_page, ratio_y);
                }
            }
            refresh_pdf_overlay_handle(app);
            cmd
        }

        // ─── Tier 1: Direct Manual Block Edit ───
        Message::StartDirectEditClicked => {
            if let Some(ref block_id) = app.selected_block_id {
                if let MainState::Converted { document, .. } = &app.main_state {
                    if let Some((_, _, _, target, _)) = document.find_block_location(block_id) {
                        app.block_editor = text_editor::Content::with_text(&target.text);
                        app.preview.is_direct_editing = true;
                        app.image_error = None;
                    }
                }
            }
            Command::none()
        }

        Message::DirectEditAction(action) => {
            app.block_editor.perform(action);
            Command::none()
        }

        Message::CancelDirectEditClicked => {
            app.preview.is_direct_editing = false;
            Command::none()
        }

        Message::ApplyDirectEditClicked => {
            if let Some(ref block_id) = app.selected_block_id {
                if let MainState::Converted {
                    file_path,
                    document,
                    ..
                } = &app.main_state
                {
                    let mut updated_doc = document.clone();
                    let new_text = app.block_editor.text();
                    let cleaned = new_text.trim_end();
                    if updated_doc.update_block_text(block_id, cleaned) {
                        let renderer =
                            pdf_agent_core::renderers::markdown_renderer::MarkdownRenderer;
                        let ctx = pdf_agent_core::context::PipelineContext::new(
                            app.config.clone(),
                            pdf_agent_core::context::ServiceRegistry::new(),
                        );
                        use pdf_agent_core::renderers::traits::DocumentRenderer;
                        match renderer.render(&updated_doc, &ctx) {
                            Ok(new_markdown) => {
                                let path = file_path.clone();
                                app.history.truncate(app.history_index + 1);
                                app.history.push((updated_doc.clone(), new_markdown.clone()));
                                while app.history.len() > MAX_HISTORY_DEPTH {
                                    app.history.remove(0);
                                    if app.history_index > 0 {
                                        app.history_index -= 1;
                                    }
                                }
                                app.history_index = app.history.len().saturating_sub(1);
                                app.main_state = MainState::Converted {
                                    file_path: path,
                                    markdown: new_markdown,
                                    document: updated_doc,
                                };
                                app.preview.is_direct_editing = false;
                                refresh_pdf_overlay_handle(app);
                            }
                            Err(e) => {
                                app.image_error = Some(format!("Markdown render error: {}", e));
                            }
                        }
                    }
                }
            }
            Command::none()
        }

        // ─── Tier 2: Local Single-Block 192-DPI Re-OCR ───
        Message::ReOcrBlockClicked => {
            if app.preview.is_patching {
                return Command::none();
            }
            if let Some(ref block_id) = app.selected_block_id {
                if let MainState::Converted { document, .. } = &app.main_state {
                    app.preview.is_patching = true;
                    app.preview.is_direct_editing = false;
                    app.image_error = None;
                    return crate::commands::llm_commands::re_ocr_block_cmd(
                        app.current_file_path.clone(),
                        document.clone(),
                        block_id.clone(),
                        app.config.clone(),
                    );
                }
            }
            Command::none()
        }

        Message::ReOcrBlockResult(result) => {
            app.preview.is_patching = false;
            match result {
                Ok((new_markdown, document_clone)) => {
                    app.patch_preview = Some(new_markdown.clone());
                    app.diff_mode = true;
                    app.history.truncate(app.history_index + 1);
                    app.history.push((document_clone, new_markdown));
                    while app.history.len() > MAX_HISTORY_DEPTH {
                        app.history.remove(0);
                        if app.history_index > 0 {
                            app.history_index -= 1;
                        }
                    }
                }
                Err(e) => {
                    app.image_error = Some(e);
                }
            }
            Command::none()
        }

        // ─── Diff 操作 ───
        Message::AcceptPatchClicked => {
            app.diff_mode = false;
            app.patch_preview = None;
            app.history_index = app.history.len() - 1;
            if let Some(ref path) = app.current_file_path {
                let (doc, md) = &app.history[app.history_index];
                app.main_state = MainState::Converted {
                    file_path: path.clone(),
                    markdown: md.clone(),
                    document: doc.clone(),
                };
            }
            refresh_pdf_overlay_handle(app);
            Command::none()
        }

        Message::RejectPatchClicked => {
            app.diff_mode = false;
            app.patch_preview = None;
            app.history.truncate(app.history_index + 1);
            Command::none()
        }

        // ─── 版本历史 ───
        Message::UndoClicked => {
            if app.history_index > 0 {
                app.history_index -= 1;
                if let Some(ref path) = app.current_file_path {
                    let (doc, md) = &app.history[app.history_index];
                    app.main_state = MainState::Converted {
                        file_path: path.clone(),
                        markdown: md.clone(),
                        document: doc.clone(),
                    };
                }
                refresh_pdf_overlay_handle(app);
            }
            Command::none()
        }

        Message::RedoClicked => {
            if app.history_index + 1 < app.history.len() {
                app.history_index += 1;
                if let Some(ref path) = app.current_file_path {
                    let (doc, md) = &app.history[app.history_index];
                    app.main_state = MainState::Converted {
                        file_path: path.clone(),
                        markdown: md.clone(),
                        document: doc.clone(),
                    };
                }
                refresh_pdf_overlay_handle(app);
            }
            Command::none()
        }

        // ─── Settings ───
        Message::OcrModeChanged(mode) => {
            app.config.ocr_mode = mode;
            app.preview.settings_status = None;
            Command::none()
        }

        Message::OutputFormatChanged(fmt) => {
            app.config.output_format = fmt;
            app.preview.settings_status = None;
            Command::none()
        }

        Message::PageRangeChanged(spec) => {
            app.config.page_range_spec = spec;
            app.preview.settings_status = None;
            Command::none()
        }

        Message::ModelsDirChanged(dir) => {
            let trimmed = dir.trim();
            app.config.models.models_dir = if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            };
            app.runtime_readiness = RuntimeReadiness::probe(&app.config);
            app.preview.settings_status = None;
            Command::none()
        }

        Message::LlmProviderChanged(prov) => {
            app.config.llm.provider = prov.clone();
            let default_url = crate::components::default_base_url_for_provider(&prov);
            if !default_url.is_empty() {
                app.config.llm.base_url = default_url.to_string();
            }
            app.api_key = pdf_agent_storage::KeyringStore::new()
                .get_api_key(&prov)
                .unwrap_or_default();
            app.preview.settings_status = None;
            Command::none()
        }

        Message::LlmModelChanged(model) => {
            app.config.llm.model_name = model;
            app.preview.settings_status = None;
            Command::none()
        }

        Message::LlmBaseUrlChanged(url) => {
            app.config.llm.base_url = url;
            app.preview.settings_status = None;
            Command::none()
        }

        Message::LlmKeyChanged(key) => {
            app.api_key = key;
            app.preview.settings_status = None;
            Command::none()
        }

        Message::LlmLimitChanged(lim) => {
            if let Ok(l) = lim.parse::<i64>() {
                app.config.llm.daily_limit = l;
            }
            app.preview.settings_status = None;
            Command::none()
        }

        Message::SaveSettingsClicked => {
            match save_settings_cmd(&app.config, &app.api_key) {
                Ok(()) => {
                    app.runtime_readiness = RuntimeReadiness::probe(&app.config);
                    app.preview.settings_status = Some(
                        "Settings saved to local SQLite storage & OS Keyring.".to_string(),
                    );
                }
                Err(e) => {
                    app.preview.settings_status = Some(format!("Failed to save settings: {}", e));
                }
            }
            Command::none()
        }

        // ─── 文件导出 ───
        Message::ExportMarkdownClicked => {
            if let MainState::Converted {
                markdown, file_path, ..
            } = &app.main_state
            {
                let mut default_filename = file_path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "document".to_string());

                if default_filename.ends_with(".pdf") {
                    default_filename = default_filename.replace(".pdf", ".md");
                } else {
                    default_filename.push_str(".md");
                }

                return crate::commands::file_commands::export_markdown_cmd(
                    markdown.clone(),
                    default_filename,
                );
            }
            Command::none()
        }

        Message::ExportJsonClicked => {
            if let MainState::Converted {
                document, file_path, ..
            } = &app.main_state
            {
                let mut default_filename = file_path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "document".to_string());

                if default_filename.ends_with(".pdf") {
                    default_filename = default_filename.replace(".pdf", ".json");
                } else {
                    default_filename.push_str(".json");
                }

                return crate::commands::file_commands::export_json_cmd(
                    document.clone(),
                    default_filename,
                );
            }
            Command::none()
        }

        Message::ExportCompleted(result) => {
            match result {
                Ok(path) => {
                    println!("Exported successfully to {}", path);
                }
                Err(e) => {
                    app.image_error = Some(format!("Export failed: {}", e));
                }
            }
            Command::none()
        }
    }
}

/// Rebuilds the pre-composited `iced::widget::image::Handle` with low-confidence (amber) and
/// active selected (blue) bounding boxes whenever the underlying page image, document, or
/// selection changes — avoiding per-frame RGBA pixel copying in `pdf_pane::view`.
fn refresh_pdf_overlay_handle(app: &mut App) {
    let Some(ref img) = app.rendered_page_image else {
        app.cached_pdf_handle = None;
        return;
    };

    let display_img = if let MainState::Converted { document, .. } = &app.main_state {
        if let Some(page) = document
            .pages
            .iter()
            .find(|p| p.index == app.current_page_index)
            .or_else(|| document.pages.get(app.current_page_index))
        {
            let review_boxes: Vec<_> = page
                .blocks
                .iter()
                .filter(|b| b.needs_review)
                .map(|b| b.bbox)
                .collect();
            let selected_box = app.selected_block_id.as_deref().and_then(|sel_id| {
                page.blocks
                    .iter()
                    .find(|b| b.id == sel_id)
                    .map(|b| b.bbox)
            });
            img.with_block_overlays(page.width, page.height, &review_boxes, selected_box)
        } else {
            img.clone()
        }
    } else {
        img.clone()
    };

    app.cached_pdf_handle = Some(iced::widget::image::Handle::from_pixels(
        display_img.width,
        display_img.height,
        display_img.bytes,
    ));
}

fn sync_to_block_position(app: &mut App, target_page: usize, ratio_y: f32) -> Command<Message> {
    let clamped_y = ratio_y.clamp(0.0, 1.0);
    app.preview.pdf_scroll_offset = clamped_y;

    let snap_pdf = scrollable::snap_to(
        pdf_scroll_id(),
        RelativeOffset {
            x: 0.0,
            y: clamped_y,
        },
    );

    let mut cmds = vec![snap_pdf];
    if app.preview.sync_enabled {
        app.preview.markdown_scroll_offset = clamped_y;
        cmds.push(scrollable::snap_to(
            markdown_scroll_id(),
            RelativeOffset {
                x: 0.0,
                y: clamped_y,
            },
        ));
    }

    if target_page != app.current_page_index && target_page < app.total_pages {
        if let Some(ref path) = app.current_file_path {
            app.current_page_index = target_page;
            app.is_loading_image = true;
            app.image_error = None;
            app.cached_pdf_handle = None;
            cmds.insert(
                0,
                crate::commands::file_commands::render_page_cmd(
                    path.clone(),
                    target_page,
                    app.config.models.dpi_preview.max(120),
                ),
            );
        }
    }

    Command::batch(cmds)
}

/// Finds the next block flagged with `needs_review == true` after `current_id` (wrapping around).
fn find_next_review_block(
    document: &pdf_agent_core::schema::document::Document,
    current_id: Option<&str>,
) -> Option<(String, usize, f32)> {
    let candidates: Vec<(String, usize, f32)> = document
        .pages
        .iter()
        .flat_map(|page| {
            let h = page.height.max(1.0);
            page.blocks
                .iter()
                .filter(|b| b.needs_review)
                .map(move |b| {
                    let ratio = (((b.bbox.y0 + b.bbox.y1) * 0.5) / h).clamp(0.0, 1.0) as f32;
                    (b.id.clone(), page.index, ratio)
                })
        })
        .collect();

    if candidates.is_empty() {
        return None;
    }

    if let Some(curr) = current_id {
        if let Some(pos) = candidates.iter().position(|(id, _, _)| id == curr) {
            return candidates.get((pos + 1) % candidates.len()).cloned();
        }
    }

    candidates.first().cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_agent_core::schema::{
        bbox::BBox, block::Block, block_type::BlockType, document::Document, page::Page,
    };

    #[test]
    fn test_find_next_review_block_cycles() {
        let b0 = Block::new(
            "p0_b0".to_string(),
            BBox::new(0.0, 50.0, 100.0, 90.0),
            BlockType::Text,
            "ok".to_string(),
            vec![],
        );
        let b1 = Block::new(
            "p0_b1".to_string(),
            BBox::new(0.0, 200.0, 100.0, 260.0),
            BlockType::Table,
            "low1".to_string(),
            vec![],
        )
        .with_needs_review(true);
        let b2 = Block::new(
            "p1_b0".to_string(),
            BBox::new(0.0, 400.0, 100.0, 500.0),
            BlockType::Equation,
            "low2".to_string(),
            vec![],
        )
        .with_needs_review(true);

        let doc = Document::new(
            "t.pdf".to_string(),
            vec![
                Page::new(0, 600.0, 800.0, vec![b0, b1]),
                Page::new(1, 600.0, 800.0, vec![b2]),
            ],
        );

        let first = find_next_review_block(&doc, None).expect("first");
        assert_eq!(first.0, "p0_b1");
        assert_eq!(first.1, 0);

        let second = find_next_review_block(&doc, Some("p0_b1")).expect("second");
        assert_eq!(second.0, "p1_b0");
        assert_eq!(second.1, 1);

        let wrapped = find_next_review_block(&doc, Some("p1_b0")).expect("wrapped");
        assert_eq!(wrapped.0, "p0_b1");
    }
}
