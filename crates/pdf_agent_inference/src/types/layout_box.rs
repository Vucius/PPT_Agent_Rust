use serde::{Serialize, Deserialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LayoutBox {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub class_id: usize,
    pub class_name: String,
    pub confidence: f32,
}

pub fn class_name(class_id: usize) -> &'static str {
    match class_id {
        0 => "Blank",
        1 => "Caption",
        2 => "Footnote",
        3 => "Formula",
        4 => "List-item",
        5 => "Page-footer",
        6 => "Page-header",
        7 => "Picture",
        8 => "Section-header",
        9 => "Table",
        10 => "Text",
        11 => "Title",
        _ => "Unknown",
    }
}
