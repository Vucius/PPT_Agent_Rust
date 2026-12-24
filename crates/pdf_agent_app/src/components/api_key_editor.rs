use crate::message::Message;
use iced::widget::{row, text, text_input};
use iced::{Element, Length};

pub fn view<'a>(api_key: &'a str, secure_mode: bool) -> Element<'a, Message> {
    let input = if secure_mode {
        text_input("Enter API key...", api_key)
            .secure(true)
            .on_input(Message::LlmKeyChanged)
            .width(Length::Fill)
    } else {
        text_input("Enter API key...", api_key)
            .on_input(Message::LlmKeyChanged)
            .width(Length::Fill)
    };

    row![
        text("API Key:").width(Length::Fixed(200.0)),
        input,
    ]
    .spacing(10)
    .into()
}
