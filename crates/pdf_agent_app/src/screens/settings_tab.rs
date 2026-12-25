use crate::commands::settings_commands::RuntimeReadiness;
use crate::components::{api_key_editor, provider_selector};
use crate::message::Message;
use crate::theme::BOLD_FONT;
use iced::widget::{button, column, row, scrollable, text, text_input, Space};
use iced::{Color, Element, Length};
use pdf_agent_core::config::PipelineConfig;

fn status_badge<'a>(label: &'a str, ok: bool) -> Element<'a, Message> {
    let (badge, color) = if ok {
        ("[OK]", Color::from_rgb(0.18, 0.80, 0.44))
    } else {
        ("[Missing]", Color::from_rgb(0.95, 0.61, 0.07))
    };
    row![
        text(label).width(Length::Fixed(240.0)).size(13),
        text(badge).size(13).font(BOLD_FONT).style(color),
    ]
    .spacing(10)
    .into()
}

pub fn view<'a>(
    config: &'a PipelineConfig,
    api_key: &'a str,
    readiness: &'a RuntimeReadiness,
    settings_status: Option<&'a str>,
    recent_jobs_count: usize,
) -> Element<'a, Message> {
    let title = text("Settings").size(28).font(BOLD_FONT);

    // LLM Section
    let llm_section = column![
        text("LLM Configuration (Local Block Patching)")
            .size(20)
            .font(BOLD_FONT),
        Space::with_height(8),
        provider_selector::view(&config.llm.provider),
        Space::with_height(5),
        row![
            text("Model Name:").width(Length::Fixed(220.0)),
            text_input("gpt-4o-mini", &config.llm.model_name)
                .on_input(Message::LlmModelChanged)
                .width(Length::Fill),
        ]
        .spacing(10),
        Space::with_height(5),
        row![
            text("API Base URL:").width(Length::Fixed(220.0)),
            text_input("https://api.openai.com/v1", &config.llm.base_url)
                .on_input(Message::LlmBaseUrlChanged)
                .width(Length::Fill),
        ]
        .spacing(10),
        Space::with_height(5),
        api_key_editor::view(api_key, true),
        Space::with_height(5),
        row![
            text("Daily Token Limit:").width(Length::Fixed(220.0)),
            text_input("50000", &config.llm.daily_limit.to_string())
                .on_input(Message::LlmLimitChanged)
                .width(Length::Fill),
        ]
        .spacing(10),
    ]
    .spacing(8);

    // Pipeline & OCR Section
    let models_dir_val = config.models.models_dir.as_deref().unwrap_or("");
    let pipeline_section = column![
        text("Pipeline & Local Engine Settings")
            .size(20)
            .font(BOLD_FONT),
        Space::with_height(8),
        row![
            text("OCR Mode (auto / always / never):").width(Length::Fixed(220.0)),
            text_input("auto", &config.ocr_mode)
                .on_input(Message::OcrModeChanged)
                .width(Length::Fill),
        ]
        .spacing(10),
        Space::with_height(5),
        row![
            text("Output Format (markdown / json / html):").width(Length::Fixed(220.0)),
            text_input("markdown", &config.output_format)
                .on_input(Message::OutputFormatChanged)
                .width(Length::Fill),
        ]
        .spacing(10),
        Space::with_height(5),
        row![
            text("Page Range (all, 1-3, 5):").width(Length::Fixed(220.0)),
            text_input("all", &config.page_range_spec)
                .on_input(Message::PageRangeChanged)
                .width(Length::Fill),
        ]
        .spacing(10),
        Space::with_height(5),
        row![
            text("Models Directory (optional override):").width(Length::Fixed(220.0)),
            text_input(
                "Auto-detected from OS App Support / models/",
                models_dir_val,
            )
            .on_input(Message::ModelsDirChanged)
            .width(Length::Fill),
        ]
        .spacing(10),
    ]
    .spacing(8);

    // Local Runtime & Models Readiness Section
    let readiness_section = column![
        text("Local Runtime & Models Status")
            .size(20)
            .font(BOLD_FONT),
        Space::with_height(6),
        text(format!(
            "Resolved Models Dir: {}",
            readiness.models_dir.display()
        ))
        .size(12)
        .style(Color::from_rgb(0.65, 0.65, 0.72)),
        text(format!(
            "Saved Conversion History Records: {}",
            recent_jobs_count
        ))
        .size(12)
        .style(Color::from_rgb(0.65, 0.65, 0.72)),
        Space::with_height(4),
        status_badge("PDFium Native Backend", readiness.pdfium_ready),
        status_badge("Layout Model (PP-DocLayout)", readiness.layout_ready),
        status_badge("OCR Detection (PP-OCRv5 Det)", readiness.detection_ready),
        status_badge("OCR Recognition (PP-OCRv5 Rec)", readiness.recognition_ready),
        status_badge("OCR Dictionary (ppocr_keys.txt)", readiness.dict_ready),
    ]
    .spacing(4);

    let save_btn = button("Save Settings to Storage")
        .on_press(Message::SaveSettingsClicked)
        .padding(10);

    let mut save_row = row![save_btn]
        .spacing(12)
        .align_items(iced::Alignment::Center);
    if let Some(status) = settings_status {
        save_row = save_row.push(
            text(status)
                .size(13)
                .style(Color::from_rgb(0.18, 0.80, 0.44)),
        );
    }

    let content = column![
        title,
        Space::with_height(16),
        llm_section,
        Space::with_height(18),
        pipeline_section,
        Space::with_height(18),
        readiness_section,
        Space::with_height(20),
        save_row,
    ]
    .padding(30)
    .width(Length::Fill);

    scrollable(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
