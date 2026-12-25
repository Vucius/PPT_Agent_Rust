use crate::schema::page::Page;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub type BlockLocation<'a> = (
    usize,
    &'a crate::schema::page::Page,
    Option<&'a crate::schema::block::Block>,
    &'a crate::schema::block::Block,
    Option<&'a crate::schema::block::Block>,
);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Document {
    pub file_name: String,
    pub pages: Vec<Page>,
    pub metadata: HashMap<String, String>,
}

impl Document {
    pub fn new(file_name: String, pages: Vec<Page>) -> Self {
        Self {
            file_name,
            pages,
            metadata: HashMap::new(),
        }
    }

    pub fn find_block_with_context(&self, block_id: &str) -> Option<(Option<&crate::schema::block::Block>, &crate::schema::block::Block, Option<&crate::schema::block::Block>)> {
        self.find_block_location(block_id)
            .map(|(_, _, prev, target, next)| (prev, target, next))
    }

    /// Finds a block by ID along with its owning PDF `page.index`, `&Page`, and neighboring blocks.
    pub fn find_block_location(&self, block_id: &str) -> Option<BlockLocation<'_>> {
        for page in &self.pages {
            for (i, block) in page.blocks.iter().enumerate() {
                if block.id == block_id {
                    let prev = if i > 0 { page.blocks.get(i - 1) } else { None };
                    let next = page.blocks.get(i + 1);
                    return Some((page.index, page, prev, block, next));
                }
            }
        }
        None
    }

    pub fn update_block_text(&mut self, block_id: &str, new_text: &str) -> bool {
        for page in &mut self.pages {
            for block in &mut page.blocks {
                if block.id == block_id {
                    block.text = new_text.to_string();
                    block.confidence = 1.0;
                    block.needs_review = false;
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::bbox::BBox;
    use crate::schema::block::Block;
    use crate::schema::block_type::BlockType;

    fn make_test_doc() -> Document {
        let b0 = Block::new("p0_b0".to_string(), BBox::new(0.0, 0.0, 10.0, 10.0), BlockType::Text, "First block".to_string(), vec![]);
        let b1 = Block::new("p0_b1".to_string(), BBox::new(0.0, 10.0, 10.0, 20.0), BlockType::Heading1, "Second block".to_string(), vec![]);
        let b2 = Block::new("p0_b2".to_string(), BBox::new(0.0, 20.0, 10.0, 30.0), BlockType::Text, "Third block".to_string(), vec![]);
        let page = Page::new(0, 100.0, 200.0, vec![b0, b1, b2]);
        Document::new("test.pdf".to_string(), vec![page])
    }

    #[test]
    fn test_find_block_with_context() {
        let doc = make_test_doc();

        // First block: prev is None, next is b1
        let (prev, target, next) = doc.find_block_with_context("p0_b0").unwrap();
        assert!(prev.is_none());
        assert_eq!(target.id, "p0_b0");
        assert_eq!(next.unwrap().id, "p0_b1");

        // Middle block: prev is b0, next is b2
        let (prev, target, next) = doc.find_block_with_context("p0_b1").unwrap();
        assert_eq!(prev.unwrap().id, "p0_b0");
        assert_eq!(target.id, "p0_b1");
        assert_eq!(next.unwrap().id, "p0_b2");

        // Last block: prev is b1, next is None
        let (prev, target, next) = doc.find_block_with_context("p0_b2").unwrap();
        assert_eq!(prev.unwrap().id, "p0_b1");
        assert_eq!(target.id, "p0_b2");
        assert!(next.is_none());

        // Non-existent block
        assert!(doc.find_block_with_context("non_existent").is_none());
    }

    #[test]
    fn test_update_block_text() {
        let mut doc = make_test_doc();

        let ok = doc.update_block_text("p0_b1", "Updated Heading");
        assert!(ok);

        let (_, target, _) = doc.find_block_with_context("p0_b1").unwrap();
        assert_eq!(target.text, "Updated Heading");

        let fail = doc.update_block_text("invalid_id", "New text");
        assert!(!fail);
    }
}
