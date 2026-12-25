use crate::message::Message;
use crate::state::preview_state::{
    extract_page_markdown_section, markdown_scroll_id, PreviewState,
};
use crate::theme::BOLD_FONT;
use iced::widget::{button, column, container, row, scrollable, text, text_editor, Space};
use iced::{Background, Border, Color, Element, Length, Theme};

struct SelectedBlockCardStyle;

impl container::StyleSheet for SelectedBlockCardStyle {
    type Style = Theme;

    fn appearance(&self, _style: &Self::Style) -> container::Appearance {
        container::Appearance {
            background: Some(Background::Color(Color::from_rgba(0.39, 0.58, 0.93, 0.22))),
            border: Border {
                color: Color::from_rgb(0.39, 0.58, 0.93),
                width: 1.5,
                radius: 6.0.into(),
            },
            ..Default::default()
        }
    }
}

struct NeedsReviewBlockCardStyle;

impl container::StyleSheet for NeedsReviewBlockCardStyle {
    type Style = Theme;

    fn appearance(&self, _style: &Self::Style) -> container::Appearance {
        container::Appearance {
            background: Some(Background::Color(Color::from_rgba(0.95, 0.61, 0.07, 0.16))),
            border: Border {
                color: Color::from_rgb(0.95, 0.61, 0.07),
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        }
    }
}

fn summarize_block_text(raw: &str, max_chars: usize) -> String {
    let flat = raw.replace('\n', " ");
    let mut out = String::new();
    for (idx, ch) in flat.chars().enumerate() {
        if idx >= max_chars {
            out.push_str("...");
            break;
        }
        out.push(ch);
    }
    out
}

pub fn view<'a>(
    markdown: &'a str,
    document: &'a pdf_agent_core::schema::document::Document,
    current_page: usize,
    selected_block_id: Option<&'a str>,
    block_editor: &'a text_editor::Content,
    preview: &'a PreviewState,
    history_controls: Element<'a, Message>,
) -> Element<'a, Message> {
    let empty_blocks = Vec::new();
    // Match page by `page.index == current_page` so custom PageRange documents also align properly
    let blocks = document
        .pages
        .iter()
        .find(|p| p.index == current_page)
        .or_else(|| document.pages.get(current_page))
        .map(|p| &p.blocks)
        .unwrap_or(&empty_blocks);

    let total_review_blocks: usize = document
        .pages
        .iter()
        .flat_map(|p| p.blocks.iter())
        .filter(|b| b.needs_review)
        .count();

    let displayed_markdown = if preview.page_scope_only {
        extract_page_markdown_section(markdown, current_page)
    } else {
        markdown
    };

    let block_list_view = column(
        blocks
            .iter()
            .map(|block| {
                let is_selected = selected_block_id == Some(block.id.as_str());
                let snippet = summarize_block_text(&block.text, 64);
                let badge = if is_selected {
                    "SELECTED · CROP".to_string()
                } else if block.needs_review {
                    format!("LOW {:.0}%", block.confidence * 100.0)
                } else {
                    "SELECT".to_string()
                };

                let badge_color = if is_selected {
                    Color::from_rgb(0.45, 0.72, 1.0)
                } else if block.needs_review {
                    Color::from_rgb(0.95, 0.65, 0.15)
                } else {
                    Color::from_rgb(0.65, 0.65, 0.70)
                };

                let label = format!("[{:?}] {}", block.block_type, snippet);
                let block_btn = button(
                    row![
                        text(label).size(13).width(Length::Fill),
                        text(badge).size(11).font(BOLD_FONT).style(badge_color),
                    ]
                    .spacing(10)
                    .align_items(iced::Alignment::Center),
                )
                .width(Length::Fill)
                .padding(8)
                .on_press(Message::BlockSelected(if is_selected {
                    None
                } else {
                    Some(block.id.clone())
                }));

                if is_selected {
                    container(block_btn)
                        .width(Length::Fill)
                        .padding(2)
                        .style(iced::theme::Container::Custom(Box::new(
                            SelectedBlockCardStyle,
                        )))
                        .into()
                } else if block.needs_review {
                    container(block_btn)
                        .width(Length::Fill)
                        .padding(2)
                        .style(iced::theme::Container::Custom(Box::new(
                            NeedsReviewBlockCardStyle,
                        )))
                        .into()
                } else {
                    block_btn.into()
                }
            })
            .collect::<Vec<_>>(),
    )
    .spacing(8);

    let sync_label = if preview.sync_enabled {
        "Sync Scroll: ON"
    } else {
        "Sync Scroll: OFF"
    };
    let scope_label = if preview.page_scope_only {
        format!("Scope: Page {}", current_page + 1)
    } else {
        "Scope: Full Doc".to_string()
    };

    let mut sync_controls = row![
        button(text(sync_label).size(12)).on_press(Message::ToggleSyncScroll),
        Space::with_width(8),
        button(text(scope_label).size(12)).on_press(Message::TogglePageMarkdownScope),
    ]
    .align_items(iced::Alignment::Center);

    if total_review_blocks > 0 {
        sync_controls = sync_controls.push(Space::with_width(8));
        sync_controls = sync_controls.push(
            button(
                text(format!("Needs Review ({}) -> Next", total_review_blocks))
                    .size(12)
                    .style(Color::from_rgb(0.95, 0.65, 0.15)),
            )
            .on_press(Message::JumpNextReviewBlock),
        );
    }

    let mut blocks_col = column![
        text(format!("Document Blocks (Page {})", current_page + 1)).font(BOLD_FONT),
        Space::with_height(8),
    ]
    .width(Length::FillPortion(1));

    if let Some(sel_id) = selected_block_id {
        let short_id: String = sel_id.chars().take(16).collect();
        if preview.is_direct_editing {
            blocks_col = blocks_col
                .push(
                    text(format!("Tier-1 Direct Edit — Block {}", short_id))
                        .size(12)
                        .font(BOLD_FONT)
                        .style(Color::from_rgb(0.45, 0.72, 1.0)),
                )
                .push(Space::with_height(4))
                .push(
                    text_editor(block_editor)
                        .on_action(Message::DirectEditAction)
                        .height(Length::Fixed(140.0)),
                )
                .push(Space::with_height(6))
                .push(
                    row![
                        button(text("Save Edit").size(12))
                            .on_press(Message::ApplyDirectEditClicked),
                        Space::with_width(8),
                        button(text("Cancel").size(12))
                            .on_press(Message::CancelDirectEditClicked),
                    ]
                    .align_items(iced::Alignment::Center),
                )
                .push(Space::with_height(10));
        } else {
            let mut re_ocr_btn = button(text(if preview.is_patching {
                "Re-OCR Running..."
            } else {
                "Tier-2 Re-OCR (192 DPI)"
            }).size(12));
            if !preview.is_patching {
                re_ocr_btn = re_ocr_btn.on_press(Message::ReOcrBlockClicked);
            }

            blocks_col = blocks_col
                .push(
                    row![
                        button(text("Tier-1 Edit Block").size(12))
                            .on_press(Message::StartDirectEditClicked),
                        Space::with_width(6),
                        re_ocr_btn,
                        Space::with_width(6),
                        button(text("Clear").size(12)).on_press(Message::BlockSelected(None)),
                    ]
                    .align_items(iced::Alignment::Center),
                )
                .push(Space::with_height(8));
        }
    }

    blocks_col = blocks_col.push(scrollable(block_list_view).height(Length::Fill));

    let workspace_tab = row![
        column![
            text("Converted Markdown").font(BOLD_FONT),
            Space::with_height(10),
            scrollable(text(displayed_markdown.to_string()).size(14))
                .id(markdown_scroll_id())
                .on_scroll(Message::MarkdownScrolled)
                .height(Length::Fill)
        ]
        .width(Length::FillPortion(1)),
        Space::with_width(15),
        blocks_col,
    ]
    .spacing(10)
    .height(Length::Fill);

    column![
        row![
            text("Converted Document").size(20).font(BOLD_FONT),
            Space::with_width(16),
            history_controls,
            Space::with_width(Length::Fill),
            sync_controls,
        ]
        .align_items(iced::Alignment::Center),
        Space::with_height(10),
        workspace_tab
    ]
    .width(Length::FillPortion(1))
    .padding(20)
    .into()
}
