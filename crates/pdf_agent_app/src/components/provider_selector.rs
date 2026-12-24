use crate::message::Message;
use iced::widget::{pick_list, row, text};
use iced::{Element, Length};

pub const PROVIDERS: &[&str] = &["mock", "openai", "gemini", "anthropic", "ollama"];

pub fn default_base_url_for_provider(provider: &str) -> &'static str {
    match provider.to_lowercase().as_str() {
        "openai" => "https://api.openai.com/v1",
        "gemini" => "https://generativelanguage.googleapis.com",
        "anthropic" => "https://api.anthropic.com/v1",
        "ollama" => "http://localhost:11434",
        _ => "",
    }
}

pub fn view<'a>(current_provider: &'a str) -> Element<'a, Message> {
    row![
        text("Provider:").width(Length::Fixed(200.0)),
        pick_list(
            PROVIDERS,
            Some(current_provider),
            |selected| Message::LlmProviderChanged(selected.to_string()),
        )
        .width(Length::Fill),
    ]
    .spacing(10)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_base_urls() {
        assert_eq!(default_base_url_for_provider("openai"), "https://api.openai.com/v1");
        assert_eq!(default_base_url_for_provider("gemini"), "https://generativelanguage.googleapis.com");
        assert_eq!(default_base_url_for_provider("anthropic"), "https://api.anthropic.com/v1");
        assert_eq!(default_base_url_for_provider("ollama"), "http://localhost:11434");
        assert_eq!(default_base_url_for_provider("mock"), "");
    }
}
