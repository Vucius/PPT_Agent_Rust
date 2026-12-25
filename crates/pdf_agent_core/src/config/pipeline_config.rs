use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum PageRange {
    All,
    Current(usize),
    Custom(Vec<(usize, usize)>), // 0-indexed (start, end) inclusive
}

impl PageRange {
    pub fn parse(s: &str) -> Self {
        let trimmed = s.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("all") {
            return PageRange::All;
        }

        let mut ranges = Vec::new();
        for part in trimmed.split(',') {
            let part = part.trim();
            if let Some((start_str, end_str)) = part.split_once('-') {
                if let (Ok(start), Ok(end)) = (start_str.trim().parse::<usize>(), end_str.trim().parse::<usize>()) {
                    if start > 0 && end >= start {
                        ranges.push((start - 1, end - 1));
                    }
                }
            } else if let Ok(single) = part.parse::<usize>() {
                if single > 0 {
                    ranges.push((single - 1, single - 1));
                }
            }
        }

        if ranges.is_empty() {
            PageRange::All
        } else {
            PageRange::Custom(ranges)
        }
    }

    pub fn includes(&self, page_index: usize, total_pages: usize) -> bool {
        match self {
            PageRange::All => page_index < total_pages,
            PageRange::Current(curr) => page_index == *curr,
            PageRange::Custom(ranges) => ranges.iter().any(|(s, e)| page_index >= *s && page_index <= *e),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmConfig {
    pub provider: String,
    pub model_name: String,
    pub base_url: String,
    pub daily_limit: i64,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            provider: "mock".to_string(),
            model_name: "gpt-4o-mini".to_string(),
            base_url: "https://api.openai.com/v1".to_string(),
            daily_limit: 50000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineConfig {
    pub ocr_mode: String,
    pub output_format: String,
    pub llm: LlmConfig,
    pub page_range_spec: String,
    #[serde(default)]
    pub models: crate::config::ModelConfig,
}

impl Default for PipelineConfig {
    fn default() -> Self {
        Self {
            ocr_mode: "auto".to_string(),
            output_format: "markdown".to_string(),
            llm: LlmConfig::default(),
            page_range_spec: "all".to_string(),
            models: crate::config::ModelConfig::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_page_range_parse() {
        assert_eq!(PageRange::parse("all"), PageRange::All);
        assert_eq!(PageRange::parse("1-5, 8, 10-12"), PageRange::Custom(vec![(0, 4), (7, 7), (9, 11)]));
        assert!(PageRange::parse("1-5").includes(0, 10));
        assert!(PageRange::parse("1-5").includes(4, 10));
        assert!(!PageRange::parse("1-5").includes(5, 10));
    }
}
