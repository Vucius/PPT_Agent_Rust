#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderDpi {
    Layout = 96,
    Preview = 150,
    Ocr = 192,
}

impl RenderDpi {
    pub fn value(&self) -> u32 {
        *self as u32
    }
}
