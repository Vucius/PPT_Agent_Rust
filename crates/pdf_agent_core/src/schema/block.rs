use crate::schema::bbox::BBox;
use crate::schema::block_type::BlockType;
use crate::schema::line::Line;
use serde::{Deserialize, Serialize};

fn default_confidence() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Block {
    pub id: String,
    pub bbox: BBox,
    pub block_type: BlockType,
    pub text: String,
    pub lines: Vec<Line>,
    #[serde(default = "default_confidence")]
    pub confidence: f32,
    #[serde(default)]
    pub needs_review: bool,
}

impl Block {
    pub fn new(
        id: String,
        bbox: BBox,
        block_type: BlockType,
        text: String,
        lines: Vec<Line>,
    ) -> Self {
        Self {
            id,
            bbox,
            block_type,
            text,
            lines,
            confidence: 1.0,
            needs_review: false,
        }
    }

    pub fn with_confidence(mut self, confidence: f32) -> Self {
        self.confidence = confidence.clamp(0.0, 1.0);
        self
    }

    pub fn with_needs_review(mut self, needs_review: bool) -> Self {
        self.needs_review = needs_review;
        self
    }
}
