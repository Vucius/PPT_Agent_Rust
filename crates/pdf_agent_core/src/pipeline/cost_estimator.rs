use crate::schema::document::Document;

#[derive(Debug, Clone, PartialEq)]
pub struct CostEstimate {
    pub estimated_ocr_pages: usize,
    pub estimated_llm_calls: usize,
    pub estimated_tokens: usize,
}

pub fn estimate_cost(document: &Document) -> CostEstimate {
    let total_pages = document.pages.len();
    let mut empty_pages = 0;
    let mut table_count = 0;

    for page in &document.pages {
        if page.blocks.is_empty() {
            empty_pages += 1;
        }
        for block in &page.blocks {
            if block.block_type == crate::schema::block_type::BlockType::Table {
                table_count += 1;
            }
        }
    }

    let estimated_ocr_pages = empty_pages;
    let estimated_llm_calls = table_count;
    let estimated_tokens = total_pages * 500 + table_count * 1000;

    CostEstimate {
        estimated_ocr_pages,
        estimated_llm_calls,
        estimated_tokens,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_estimate_cost() {
        let doc = Document::new("test.pdf".into(), vec![]);
        let est = estimate_cost(&doc);
        assert_eq!(est.estimated_tokens, 0);
    }
}
