use serde::{Serialize, Deserialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum DetectionLabel {
    TextLine,
    Figure,
    Table,
    Formula,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DetectionBox {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub confidence: f32,
    pub label: DetectionLabel,
}
