use crate::components;
use crate::message::Message;
use crate::panes;
use crate::panes::pdf_pane::PdfOverlayData;
use crate::state::main_state::MainState;
use crate::state::PreviewState;
use crate::theme::BOLD_FONT;
use iced::widget::{button, column, row, text, Space};
use iced::{Color, Element, Length};

#[allow(clippy::too_many_arguments)]
pub fn view<'a>(
    state: &'a MainState,
    feedback_input: &'a str,
    current_page: usize,
    total_pages: usize,
    rendered_image: Option<&'a pdf_agent_core::providers::traits::PageImage>,
    is_loading_image: bool,
    image_error: Option<&'a str>,
    selected_block_id: Option<&'a str>,
    diff_mode: bool,
    patch_preview: Option<&'a str>,
    history_index: usize,
    history_len: usize,
    config: &'a pdf_agent_core::config::PipelineConfig,
    preview: &'a PreviewState,
) -> Element<'a, Message> {
    let overlay = if let MainState::Converted { document, .. } = state {
        document
            .pages
            .iter()
            .find(|p| p.index == current_page)
            .or_else(|| document.pages.get(current_page))
            .map(|page| {
                let review_boxes = page
                    .blocks
                    .iter()
                    .filter(|b| b.needs_review)
                    .map(|b| b.bbox)
                    .collect();
                let selected_box = selected_block_id.and_then(|sel_id| {
                    page.blocks
                        .iter()
                        .find(|b| b.id == sel_id)
                        .map(|b| b.bbox)
                });
                PdfOverlayData {
                    page_width: page.width,
                    page_height: page.height,
                    review_boxes,
                    selected_box,
                }
            })
    } else {
        None
    };

    // 1. Build the left panel (PDF Preview & Navigation with BBox Overlays)
    let left_content = panes::pdf_pane::view(
        total_pages,
        current_page,
        is_loading_image,
        image_error,
        rendered_image,
        overlay,
    );
    let left = column![left_content]
        .width(Length::FillPortion(1))
        .padding(20);

    // Version History Controls (shared for right panel)
    let mut undo_btn = button("Undo");
    if history_index > 0 {
        undo_btn = undo_btn.on_press(Message::UndoClicked);
    }
    let mut redo_btn = button("Redo");
    if history_index + 1 < history_len {
        redo_btn = redo_btn.on_press(Message::RedoClicked);
    }
    let history_controls = row![
        undo_btn,
        Space::with_width(10),
        text(format!("Version {} / {}", history_index + 1, history_len)).size(14),
        Space::with_width(10),
        redo_btn,
    ]
    .align_items(iced::Alignment::Center);

    // 2. Build the right panel based on App state
    let right: Element<'a, Message> = match state {
        MainState::Empty => column![
            text("Markdown Output").size(20).font(BOLD_FONT),
            Space::with_height(20),
            text("No document converted yet.")
        ]
        .width(Length::FillPortion(1))
        .padding(20)
        .into(),

        MainState::PdfLoaded {
            file_path,
            page_count,
        } => column![
            text("Markdown Output").size(20).font(BOLD_FONT),
            Space::with_height(10),
            text(format!(
                "Loaded: {:?}",
                file_path.file_name().unwrap_or_default()
            )),
            text(format!("Total pages: {}", page_count)),
            Space::with_height(20),
            text("PDF loaded. Click 'Convert' to extract Markdown.")
        ]
        .width(Length::FillPortion(1))
        .padding(20)
        .into(),

        MainState::Converting {
            file_path,
            progress,
        } => components::progress_view::view(file_path, progress),

        MainState::Converted {
            markdown, document, ..
        } => {
            if diff_mode {
                if let Some(patch_md) = patch_preview {
                    panes::diff_pane::view(markdown, patch_md, history_controls.into())
                } else {
                    panes::markdown_pane::view(
                        markdown,
                        document,
                        current_page,
                        selected_block_id,
                        preview,
                        history_controls.into(),
                    )
                }
            } else {
                panes::markdown_pane::view(
                    markdown,
                    document,
                    current_page,
                    selected_block_id,
                    preview,
                    history_controls.into(),
                )
            }
        }

        MainState::Failed { error, .. } => column![
            text("Conversion Failed").size(20).font(BOLD_FONT),
            Space::with_height(20),
            text(error.clone()).style(Color::from_rgb(1.0, 0.3, 0.3))
        ]
        .width(Length::FillPortion(1))
        .padding(20)
        .into(),
    };

    let main_content = row![left, right]
        .spacing(20)
        .width(Length::Fill)
        .height(Length::Fill);

    let is_pdf_loaded = !matches!(state, MainState::Empty | MainState::Converting { .. });
    let is_converting = matches!(state, MainState::Converting { .. });
    let is_converted = matches!(state, MainState::Converted { .. });

    let actions = components::toolbar::view(is_pdf_loaded, is_converting, is_converted);
    let feedback = components::feedback_box::view(
        feedback_input,
        selected_block_id,
        preview.is_patching,
    );

    // Status bar at the very bottom (ui-interaction-spec §2.4)
    let status_bar = components::status_bar::view(
        state,
        &config.ocr_mode,
        &config.output_format,
        preview.tokens_used_today,
        config.llm.daily_limit,
        preview.sync_enabled,
    );

    column![
        main_content,
        Space::with_height(10),
        row![actions, Space::with_width(20), feedback]
            .padding(10)
            .align_items(iced::Alignment::Center),
        status_bar
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
