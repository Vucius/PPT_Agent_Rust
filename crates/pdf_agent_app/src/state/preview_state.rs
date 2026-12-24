#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct PreviewState {
    pub pdf_scroll_offset: f32,
    pub markdown_scroll_offset: f32,
    pub sync_enabled: bool,
    pub zoom_level: f32,
}

impl Default for PreviewState {
    fn default() -> Self {
        Self {
            pdf_scroll_offset: 0.0,
            markdown_scroll_offset: 0.0,
            sync_enabled: true,
            zoom_level: 1.0,
        }
    }
}
