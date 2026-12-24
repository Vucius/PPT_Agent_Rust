use serde::{Serialize, Deserialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct JobRecord {
    pub id: String,
    pub file_path: String,
    pub status: String,
    pub progress_stage: String,
    pub current_page: i64,
    pub total_pages: i64,
    pub created_at: String,
    pub updated_at: String,
    pub error_message: Option<String>,
}
