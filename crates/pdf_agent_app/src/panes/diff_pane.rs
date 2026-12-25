use crate::message::Message;
use crate::theme::BOLD_FONT;
use iced::widget::{button, column, container, row, text, Space};
use iced::{Background, Color, Element, Length, Theme};
use similar::{ChangeTag, TextDiff};

/// Context lines retained above and below each modified hunk in diff preview.
const DIFF_CONTEXT_LINES: usize = 3;

/// Semi-transparent background style for deleted lines.
/// Per ui-interaction-spec §3.4.5: rgba(231, 76, 60, 0.15)
struct DeletedRowStyle;

impl container::StyleSheet for DeletedRowStyle {
    type Style = Theme;

    fn appearance(&self, _style: &Self::Style) -> container::Appearance {
        container::Appearance {
            background: Some(Background::Color(Color::from_rgba(
                0.91, 0.30, 0.24, 0.15,
            ))),
            ..Default::default()
        }
    }
}

/// Semi-transparent background style for inserted lines.
/// Per ui-interaction-spec §3.4.5: rgba(46, 204, 113, 0.15)
struct InsertedRowStyle;

impl container::StyleSheet for InsertedRowStyle {
    type Style = Theme;

    fn appearance(&self, _style: &Self::Style) -> container::Appearance {
        container::Appearance {
            background: Some(Background::Color(Color::from_rgba(
                0.18, 0.80, 0.44, 0.15,
            ))),
            ..Default::default()
        }
    }
}

struct FoldedSeparatorStyle;

impl container::StyleSheet for FoldedSeparatorStyle {
    type Style = Theme;

    fn appearance(&self, _style: &Self::Style) -> container::Appearance {
        container::Appearance {
            background: Some(Background::Color(Color::from_rgba(
                0.50, 0.52, 0.58, 0.12,
            ))),
            ..Default::default()
        }
    }
}

pub fn view<'a>(
    original_markdown: &'a str,
    patch_preview: &'a str,
    history_controls: Element<'a, Message>,
) -> Element<'a, Message> {
    let diff = TextDiff::from_lines(original_markdown, patch_preview);
    let changes: Vec<(ChangeTag, String)> = diff
        .iter_all_changes()
        .map(|c| (c.tag(), c.value().trim_end_matches('\n').to_string()))
        .collect();

    let mut added_count = 0usize;
    let mut removed_count = 0usize;
    let mut visible = vec![false; changes.len()];

    for (idx, (tag, _)) in changes.iter().enumerate() {
        match tag {
            ChangeTag::Insert => {
                added_count += 1;
                let lo = idx.saturating_sub(DIFF_CONTEXT_LINES);
                let hi = (idx + DIFF_CONTEXT_LINES + 1).min(changes.len());
                for v in &mut visible[lo..hi] {
                    *v = true;
                }
            }
            ChangeTag::Delete => {
                removed_count += 1;
                let lo = idx.saturating_sub(DIFF_CONTEXT_LINES);
                let hi = (idx + DIFF_CONTEXT_LINES + 1).min(changes.len());
                for v in &mut visible[lo..hi] {
                    *v = true;
                }
            }
            ChangeTag::Equal => {}
        }
    }

    let mut diff_lines = column![].spacing(2);
    let mut skipped_run = 0usize;

    if added_count == 0 && removed_count == 0 {
        diff_lines = diff_lines.push(
            text("No textual differences produced by this patch.")
                .style(Color::from_rgb(0.75, 0.75, 0.78))
                .size(14),
        );
    } else {
        for (idx, (tag, line_content)) in changes.iter().enumerate() {
            if !visible[idx] {
                skipped_run += 1;
                continue;
            }
            if skipped_run > 0 {
                let fold_bar = container(
                    text(format!("··· {} unchanged lines hidden ···", skipped_run))
                        .size(12)
                        .style(Color::from_rgb(0.65, 0.68, 0.74)),
                )
                .width(Length::Fill)
                .padding([3, 8])
                .style(iced::theme::Container::Custom(Box::new(
                    FoldedSeparatorStyle,
                )));
                diff_lines = diff_lines.push(fold_bar);
                skipped_run = 0;
            }

            match tag {
                ChangeTag::Delete => {
                    let line_text = format!("- {}", line_content);
                    let styled_text = text(line_text)
                        .style(Color::from_rgb(0.91, 0.30, 0.24))
                        .size(14);
                    let row_container = container(styled_text)
                        .width(Length::Fill)
                        .padding([2, 4])
                        .style(iced::theme::Container::Custom(Box::new(DeletedRowStyle)));
                    diff_lines = diff_lines.push(row_container);
                }
                ChangeTag::Insert => {
                    let line_text = format!("+ {}", line_content);
                    let styled_text = text(line_text)
                        .style(Color::from_rgb(0.18, 0.80, 0.44))
                        .size(14);
                    let row_container = container(styled_text)
                        .width(Length::Fill)
                        .padding([2, 4])
                        .style(iced::theme::Container::Custom(Box::new(InsertedRowStyle)));
                    diff_lines = diff_lines.push(row_container);
                }
                ChangeTag::Equal => {
                    let line_text = format!("  {}", line_content);
                    diff_lines = diff_lines.push(
                        text(line_text)
                            .style(Color::from_rgb(0.8, 0.8, 0.8))
                            .size(14),
                    );
                }
            }
        }
        if skipped_run > 0 {
            let fold_bar = container(
                text(format!("··· {} unchanged lines hidden ···", skipped_run))
                    .size(12)
                    .style(Color::from_rgb(0.65, 0.68, 0.74)),
            )
            .width(Length::Fill)
            .padding([3, 8])
            .style(iced::theme::Container::Custom(Box::new(
                FoldedSeparatorStyle,
            )));
            diff_lines = diff_lines.push(fold_bar);
        }
    }

    let stats = row![
        text(format!("+{}", added_count))
            .size(13)
            .font(BOLD_FONT)
            .style(Color::from_rgb(0.18, 0.80, 0.44)),
        Space::with_width(6),
        text(format!("-{}", removed_count))
            .size(13)
            .font(BOLD_FONT)
            .style(Color::from_rgb(0.91, 0.30, 0.24)),
    ]
    .align_items(iced::Alignment::Center);

    column![
        row![
            text("Proposed LLM Patch (Diff Preview)")
                .size(20)
                .font(BOLD_FONT),
            Space::with_width(14),
            stats,
            Space::with_width(20),
            history_controls,
        ]
        .align_items(iced::Alignment::Center),
        Space::with_height(15),
        row![
            button("Accept Patch").on_press(Message::AcceptPatchClicked),
            Space::with_width(10),
            button("Reject Patch").on_press(Message::RejectPatchClicked),
        ],
        Space::with_height(15),
        iced::widget::scrollable(diff_lines).height(Length::Fill)
    ]
    .width(Length::FillPortion(1))
    .padding(20)
    .into()
}
