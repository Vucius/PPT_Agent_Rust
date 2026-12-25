use pdf_agent_core::schema::block_type::BlockType;
use serde::{Deserialize, Serialize};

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

/// Legacy 12-class segmentation label lookup kept for backward compatibility.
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

/// Resolves class label name for either lightweight PP-DocLayout object detectors
/// (`is_detector = true`) or 12-class segmentation models (`is_detector = false`).
pub fn layout_class_name(class_id: usize, is_detector: bool) -> &'static str {
    if is_detector {
        // Standard PP-DocLayout / DocLayout-YOLO class ordering
        match class_id {
            0 => "paragraph_title",
            1 => "image",
            2 => "text",
            3 => "number",
            4 => "abstract",
            5 => "content",
            6 => "figure_title",
            7 => "formula",
            8 => "table",
            9 => "table_title",
            10 => "reference",
            11 => "doc_title",
            12 => "footnote",
            13 => "header",
            14 => "algorithm",
            15 => "footer",
            16 => "seal",
            17 => "chart_title",
            18 => "chart",
            19 => "formula_number",
            20 => "header_image",
            21 => "footer_image",
            22 => "aside_text",
            23 => "list",
            _ => "text",
        }
    } else {
        class_name(class_id)
    }
}

/// Maps a normalized layout class name into `pdf_agent_core::schema::block_type::BlockType`.
pub fn class_label_to_block_type(label: &str) -> BlockType {
    match label.to_ascii_lowercase().as_str() {
        "doc_title" | "title" => BlockType::Heading1,
        "paragraph_title" | "section-header" | "section_header" => BlockType::Heading2,
        "table" => BlockType::Table,
        "formula" | "equation" | "display_formula" => BlockType::Equation,
        "image" | "picture" | "figure" | "chart" | "header_image" | "footer_image" | "seal" => {
            BlockType::Image
        }
        "list" | "list-item" | "list_item" => BlockType::ListItem,
        "algorithm" | "code" => BlockType::Code,
        "blank" => BlockType::Unknown,
        _ => BlockType::Text,
    }
}
