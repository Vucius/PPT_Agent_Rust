use crate::message::Message;
use iced::widget::{column, scrollable, text};
use iced::{Element, Length};

#[allow(dead_code)]
pub fn view<'a>(logs: &'a [String]) -> Element<'a, Message> {
    let mut log_column = column![].spacing(4);
    for entry in logs {
        log_column = log_column.push(text(entry).size(12));
    }

    scrollable(log_column)
        .width(Length::Fill)
        .height(Length::Fixed(150.0))
        .into()
}
