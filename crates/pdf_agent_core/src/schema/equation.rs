use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EquationStructure {
    pub raw_text: String,
    pub latex: String,
    pub is_inline: bool,
    pub confidence: f32,
}

impl EquationStructure {
    pub fn new(raw_text: String, latex: String, is_inline: bool, confidence: f32) -> Self {
        Self {
            raw_text,
            latex,
            is_inline,
            confidence,
        }
    }

    pub fn to_markdown(&self) -> String {
        if self.is_inline {
            format!("${}$", self.latex.trim())
        } else {
            format!("$$\n{}\n$$", self.latex.trim())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_equation_to_markdown() {
        let eq_inline = EquationStructure::new("E=mc^2".into(), "E = mc^2".into(), true, 0.99);
        assert_eq!(eq_inline.to_markdown(), "$E = mc^2$");

        let eq_block = EquationStructure::new("E=mc^2".into(), "E = mc^2".into(), false, 0.99);
        assert_eq!(eq_block.to_markdown(), "$$\nE = mc^2\n$$");
    }
}
