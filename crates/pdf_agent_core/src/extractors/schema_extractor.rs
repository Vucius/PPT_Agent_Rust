use crate::error::Result;
use crate::extractors::traits::SchemaExtractor;
use crate::schema::document::Document;
use serde_json::{json, Value};

pub struct BasicSchemaExtractor;

impl SchemaExtractor for BasicSchemaExtractor {
    fn name(&self) -> &'static str {
        "basic_schema_extractor"
    }

    fn extract(&self, document: &Document) -> Result<Value> {
        let mut chunks = Vec::new();
        for page in &document.pages {
            for block in &page.blocks {
                chunks.push(json!({
                    "id": block.id,
                    "page": page.index,
                    "type": format!("{:?}", block.block_type),
                    "text": block.text,
                }));
            }
        }

        Ok(json!({
            "file_name": document.file_name,
            "total_pages": document.pages.len(),
            "chunks": chunks,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_basic_schema_extractor() {
        let doc = Document::new("test.pdf".into(), vec![]);
        let extractor = BasicSchemaExtractor;
        let val = extractor.extract(&doc).unwrap();
        assert_eq!(val["file_name"], "test.pdf");
        assert_eq!(val["total_pages"], 0);
    }
}
