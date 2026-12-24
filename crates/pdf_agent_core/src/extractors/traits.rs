use crate::error::Result;
use crate::schema::document::Document;
use serde_json::Value;

pub trait SchemaExtractor: Send + Sync {
    fn name(&self) -> &'static str;
    fn extract(&self, document: &Document) -> Result<Value>;
}
