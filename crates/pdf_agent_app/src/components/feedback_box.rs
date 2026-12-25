use crate::message::Message;
use iced::widget::{button, row, text, text_input};
use iced::{Element, Length};

pub fn view<'a>(
    feedback_input: &'a str,
    selected_block_id: Option<&'a str>,
    is_patching: bool,
) -> Element<'a, Message> {
    let is_block_selected = selected_block_id.is_some();
    let btn_label = if is_patching { "Patching..." } else { "Submit" };
    let mut submit_btn = button(btn_label);
    if !is_patching && is_block_selected && !feedback_input.trim().is_empty() {
        submit_btn = submit_btn.on_press(Message::SubmitFeedbackClicked);
    }

    let feedback_label = if is_patching {
        "Cropping PDF region & generating multimodal LLM patch...".to_string()
    } else if let Some(id) = selected_block_id {
        let short_id: String = id.chars().take(16).collect();
        format!(
            "Multimodal feedback on Block {} (192-DPI crop + context)...",
            short_id
        )
    } else {
        "Select a block above to inspect on PDF & request multimodal LLM patch...".to_string()
    };

    let mut bar = row![
        text_input(&feedback_label, feedback_input)
            .on_input(Message::FeedbackInputChanged)
            .on_submit(Message::SubmitFeedbackClicked),
    ]
    .spacing(8)
    .align_items(iced::Alignment::Center)
    .width(Length::Fill);

    if is_block_selected && !is_patching {
        bar = bar
            .push(
                button(text("Fix OCR").size(12)).on_press(Message::FeedbackInputChanged(
                    "Fix OCR typos and garbled characters accurately from the cropped PDF image."
                        .to_string(),
                )),
            )
            .push(
                button(text("Fix Table").size(12)).on_press(Message::FeedbackInputChanged(
                    "Reconstruct this region as a clean, aligned Markdown table matching the cropped PDF image."
                        .to_string(),
                )),
            )
            .push(
                button(text("Fix Math").size(12)).on_press(Message::FeedbackInputChanged(
                    "Transcribe all mathematical formulas in valid LaTeX from the cropped PDF image."
                        .to_string(),
                )),
            );
    }

    bar.push(submit_btn).into()
}
