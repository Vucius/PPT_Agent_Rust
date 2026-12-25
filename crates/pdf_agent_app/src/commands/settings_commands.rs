use pdf_agent_core::config::PipelineConfig;
use pdf_agent_storage::repositories::{DocumentRecord, DocumentRepository, JobRecord, JobRepository};
use pdf_agent_storage::DbConnection;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const KEY_OCR_MODE: &str = "pipeline.ocr_mode";
const KEY_OUTPUT_FORMAT: &str = "pipeline.output_format";
const KEY_PAGE_RANGE: &str = "pipeline.page_range_spec";
const KEY_LLM_PROVIDER: &str = "llm.provider";
const KEY_LLM_MODEL: &str = "llm.model_name";
const KEY_LLM_BASE_URL: &str = "llm.base_url";
const KEY_LLM_DAILY_LIMIT: &str = "llm.daily_limit";
const KEY_MODELS_DIR: &str = "models.models_dir";

#[derive(Debug, Clone)]
pub struct RuntimeReadiness {
    pub pdfium_ready: bool,
    pub models_dir: PathBuf,
    pub layout_ready: bool,
    pub detection_ready: bool,
    pub recognition_ready: bool,
    pub dict_ready: bool,
}

impl RuntimeReadiness {
    pub fn probe(config: &PipelineConfig) -> Self {
        let models_dir = config.models.resolve_models_dir();
        let layout_ready = config.models.layout_candidates().iter().any(|p| p.exists());
        let detection_ready = config.models.detection_candidates().iter().any(|p| p.exists());
        let recognition_ready = config.models.recognition_candidates().iter().any(|p| p.exists());
        let dict_ready = config.models.dict_candidates().iter().any(|p| p.exists());

        Self {
            pdfium_ready: pdf_agent_pdf::is_pdfium_available(),
            models_dir,
            layout_ready,
            detection_ready,
            recognition_ready,
            dict_ready,
        }
    }
}

pub fn load_persisted_config() -> PipelineConfig {
    match DbConnection::open_default() {
        Ok(db) => load_config_from_db(&db),
        Err(_) => PipelineConfig::default(),
    }
}

pub fn load_config_from_db(db: &DbConnection) -> PipelineConfig {
    let mut cfg = PipelineConfig::default();

    if let Ok(Some(v)) = db.get_setting(KEY_OCR_MODE) {
        if !v.trim().is_empty() {
            cfg.ocr_mode = v;
        }
    }
    if let Ok(Some(v)) = db.get_setting(KEY_OUTPUT_FORMAT) {
        if !v.trim().is_empty() {
            cfg.output_format = v;
        }
    }
    if let Ok(Some(v)) = db.get_setting(KEY_PAGE_RANGE) {
        if !v.trim().is_empty() {
            cfg.page_range_spec = v;
        }
    }
    if let Ok(Some(v)) = db.get_setting(KEY_LLM_PROVIDER) {
        if !v.trim().is_empty() {
            cfg.llm.provider = v;
        }
    }
    if let Ok(Some(v)) = db.get_setting(KEY_LLM_MODEL) {
        if !v.trim().is_empty() {
            cfg.llm.model_name = v;
        }
    }
    if let Ok(Some(v)) = db.get_setting(KEY_LLM_BASE_URL) {
        if !v.trim().is_empty() {
            cfg.llm.base_url = v;
        }
    }
    if let Ok(Some(v)) = db.get_setting(KEY_LLM_DAILY_LIMIT) {
        if let Ok(parsed) = v.trim().parse::<i64>() {
            cfg.llm.daily_limit = parsed;
        }
    }
    if let Ok(Some(v)) = db.get_setting(KEY_MODELS_DIR) {
        let trimmed = v.trim();
        cfg.models.models_dir = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
    }

    cfg
}

pub fn save_config_to_db(db: &DbConnection, config: &PipelineConfig) -> Result<(), String> {
    let pairs = [
        (KEY_OCR_MODE, config.ocr_mode.as_str()),
        (KEY_OUTPUT_FORMAT, config.output_format.as_str()),
        (KEY_PAGE_RANGE, config.page_range_spec.as_str()),
        (KEY_LLM_PROVIDER, config.llm.provider.as_str()),
        (KEY_LLM_MODEL, config.llm.model_name.as_str()),
        (KEY_LLM_BASE_URL, config.llm.base_url.as_str()),
    ];

    for (k, v) in pairs {
        db.set_setting(k, v).map_err(|e| e.to_string())?;
    }
    db.set_setting(KEY_LLM_DAILY_LIMIT, &config.llm.daily_limit.to_string())
        .map_err(|e| e.to_string())?;
    db.set_setting(
        KEY_MODELS_DIR,
        config.models.models_dir.as_deref().unwrap_or(""),
    )
    .map_err(|e| e.to_string())?;

    Ok(())
}

/// Persists non-secret pipeline settings into SQLite and stores the API key exclusively
/// in the operating system keyring.
pub fn save_settings_cmd(config: &PipelineConfig, api_key: &str) -> Result<(), String> {
    if !api_key.is_empty() {
        let _ = pdf_agent_storage::KeyringStore::new().set_api_key(&config.llm.provider, api_key);
    }

    let db = DbConnection::open_default().map_err(|e| e.to_string())?;
    save_config_to_db(&db, config)
}

pub fn persist_conversion_job(
    job_id: &str,
    file_path: &Path,
    total_pages: usize,
    markdown: Option<&str>,
    error_message: Option<&str>,
) {
    let Ok(db) = DbConnection::open_default() else {
        return;
    };

    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_else(|_| "0".to_string());

    let status = if error_message.is_some() {
        "failed"
    } else {
        "completed"
    };
    let stage = if error_message.is_some() {
        "Failed"
    } else {
        "Done"
    };

    let job_repo = JobRepository::new(db.get_conn());
    let _ = job_repo.upsert(&JobRecord {
        id: job_id.to_string(),
        file_path: file_path.to_string_lossy().to_string(),
        status: status.to_string(),
        progress_stage: stage.to_string(),
        current_page: total_pages,
        total_pages,
        created_at: now_secs.clone(),
        updated_at: now_secs.clone(),
        error_message: error_message.map(|s| s.to_string()),
    });

    if let Some(md) = markdown {
        let doc_repo = DocumentRepository::new(db.get_conn());
        let _ = doc_repo.insert(&DocumentRecord {
            id: format!("doc_{}", job_id),
            job_id: job_id.to_string(),
            file_path: file_path.to_string_lossy().to_string(),
            markdown_content: md.to_string(),
            version_id: 1,
            created_at: now_secs,
        });
    }
}

pub fn load_recent_jobs_count() -> usize {
    DbConnection::open_default()
        .ok()
        .and_then(|db| JobRepository::new(db.get_conn()).list_recent(50).ok())
        .map(|rows| rows.len())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_settings_roundtrip_in_memory_db() {
        let db = DbConnection::new_in_memory().expect("in-memory db");
        let mut cfg = PipelineConfig {
            ocr_mode: "always".to_string(),
            output_format: "json".to_string(),
            page_range_spec: "1-3, 5".to_string(),
            ..Default::default()
        };
        cfg.llm.provider = "anthropic".to_string();
        cfg.llm.model_name = "claude-3-5-sonnet-latest".to_string();
        cfg.llm.base_url = "https://api.anthropic.com/v1".to_string();
        cfg.llm.daily_limit = 75_000;
        cfg.models.models_dir = Some("/sandbox/models".to_string());

        save_config_to_db(&db, &cfg).expect("save config");
        let loaded = load_config_from_db(&db);

        assert_eq!(loaded.ocr_mode, "always");
        assert_eq!(loaded.output_format, "json");
        assert_eq!(loaded.page_range_spec, "1-3, 5");
        assert_eq!(loaded.llm.provider, "anthropic");
        assert_eq!(loaded.llm.model_name, "claude-3-5-sonnet-latest");
        assert_eq!(loaded.llm.base_url, "https://api.anthropic.com/v1");
        assert_eq!(loaded.llm.daily_limit, 75_000);
        assert_eq!(loaded.models.models_dir.as_deref(), Some("/sandbox/models"));

        // Verify no secret API key column or setting is persisted in SQLite
        let all = db.get_all_settings().expect("all settings");
        assert!(all.iter().all(|s| !s.key.contains("api_key")));
    }
}
