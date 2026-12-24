use serde::{Serialize, Deserialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DocumentRecord {
    pub id: String,
    pub job_id: String,
    pub file_path: String,
    pub markdown_content: String,
    pub version_id: i64,
    pub created_at: String,
}
