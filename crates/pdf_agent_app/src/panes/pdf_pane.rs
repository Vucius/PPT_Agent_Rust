use crate::message::Message;
use crate::state::preview_state::pdf_scroll_id;
use crate::theme::BOLD_FONT;
use iced::widget::{button, column, row, scrollable, text, Space};
use iced::{Color, Element, Length};

pub fn view<'a>(
    total_pages: usize,
    current_page: usize,
    is_loading_image: bool,
    image_error: Option<&'a str>,
    cached_handle: Option<&'a iced::widget::image::Handle>,
) -> Element<'a, Message> {
    if total_pages == 0 {
        return column![
            text("Source PDF Preview").size(20).font(BOLD_FONT),
            Space::with_height(20),
            text("Please click 'Open PDF' to select a document.")
        ]
        .width(Length::Fill)
        .into();
    }

    let preview_widget: Element<'a, Message> = if is_loading_image {
        column![Space::with_height(100), text("Rendering page...").size(16)]
            .align_items(iced::Alignment::Center)
            .width(Length::Fill)
            .into()
    } else if let Some(err) = image_error {
        column![
            Space::with_height(100),
            text(format!("Notice: {}", err))
                .style(Color::from_rgb(1.0, 0.3, 0.3))
                .size(15),
        ]
        .align_items(iced::Alignment::Center)
        .width(Length::Fill)
        .into()
    } else if let Some(handle) = cached_handle {
        let image_widget = iced::widget::Image::new(handle.clone()).width(Length::Fill);
        scrollable(image_widget)
            .id(pdf_scroll_id())
            .on_scroll(Message::PdfScrolled)
            .height(Length::Fill)
            .into()
    } else {
        column![Space::with_height(100), text("Page not rendered.").size(16)]
            .align_items(iced::Alignment::Center)
            .width(Length::Fill)
            .into()
    };

    let prev_btn = if current_page > 0 {
        button("Previous").on_press(Message::PageChanged(current_page - 1))
    } else {
        button("Previous")
    };

    let next_btn = if current_page + 1 < total_pages {
        button("Next").on_press(Message::PageChanged(current_page + 1))
    } else {
        button("Next")
    };

    let page_controls = row![
        prev_btn,
        Space::with_width(15),
        text(format!("Page {} of {}", current_page + 1, total_pages)).size(16),
        Space::with_width(15),
        next_btn,
    ]
    .align_items(iced::Alignment::Center);

    column![
        text("Source PDF Preview").size(20).font(BOLD_FONT),
        Space::with_height(10),
        preview_widget,
        Space::with_height(10),
        page_controls,
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
