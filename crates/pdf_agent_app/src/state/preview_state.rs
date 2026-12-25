use iced::widget::scrollable;

#[derive(Debug, Clone)]
pub struct PreviewState {
    pub pdf_scroll_offset: f32,
    pub markdown_scroll_offset: f32,
    pub sync_enabled: bool,
    pub page_scope_only: bool,
    #[allow(dead_code)]
    pub zoom_level: f32,
    pub is_patching: bool,
    pub is_direct_editing: bool,
    pub tokens_used_today: i64,
    pub settings_status: Option<String>,
    pub recent_jobs_count: usize,
}

impl Default for PreviewState {
    fn default() -> Self {
        Self {
            pdf_scroll_offset: 0.0,
            markdown_scroll_offset: 0.0,
            sync_enabled: true,
            page_scope_only: true,
            zoom_level: 1.0,
            is_patching: false,
            is_direct_editing: false,
            tokens_used_today: 0,
            settings_status: None,
            recent_jobs_count: 0,
        }
    }
}

pub fn pdf_scroll_id() -> scrollable::Id {
    scrollable::Id::new("pdf_preview_scroll")
}

pub fn markdown_scroll_id() -> scrollable::Id {
    scrollable::Id::new("markdown_preview_scroll")
}

/// Extracts the Markdown substring corresponding to `page_index` (0-indexed)
/// delimited by `<!-- Page N -->` markers produced by `MarkdownRenderer`.
pub fn extract_page_markdown_section(full_markdown: &str, page_index: usize) -> &str {
    let marker = format!("<!-- Page {} -->", page_index + 1);
    let Some(start_pos) = full_markdown.find(&marker) else {
        return full_markdown;
    };

    let after_marker = start_pos + marker.len();
    if let Some(rel_next) = full_markdown[after_marker..].find("<!-- Page ") {
        full_markdown[start_pos..after_marker + rel_next].trim()
    } else {
        full_markdown[start_pos..].trim()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_page_markdown_section() {
        let md = "<!-- Page 1 -->\n\n# Intro\n\nHello\n\n<!-- Page 2 -->\n\n## Details\n\nWorld\n";
        let p1 = extract_page_markdown_section(md, 0);
        let p2 = extract_page_markdown_section(md, 1);
        assert!(p1.contains("# Intro") && !p1.contains("## Details"));
        assert!(p2.contains("## Details") && !p2.contains("# Intro"));
    }
}
