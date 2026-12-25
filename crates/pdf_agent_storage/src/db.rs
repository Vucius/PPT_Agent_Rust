use crate::error::Result;
use rusqlite::Connection;
use std::path::{Path, PathBuf};

pub struct DbConnection {
    conn: Connection,
}

impl DbConnection {
    /// Returns the OS-standard persistent SQLite path for the desktop application
    /// (creating parent directories if needed).
    pub fn default_db_path() -> PathBuf {
        let dir = Self::platform_data_dir().unwrap_or_else(|| PathBuf::from("."));
        let _ = std::fs::create_dir_all(&dir);
        dir.join("pdf_agent.db")
    }

    pub fn open_default() -> Result<Self> {
        Self::open(Self::default_db_path())
    }

    fn platform_data_dir() -> Option<PathBuf> {
        #[cfg(target_os = "macos")]
        {
            std::env::var_os("HOME").map(|home| {
                PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join("pdf-agent-rust")
            })
        }
        #[cfg(target_os = "windows")]
        {
            std::env::var_os("LOCALAPPDATA")
                .or_else(|| std::env::var_os("APPDATA"))
                .map(|base| PathBuf::from(base).join("pdf-agent-rust"))
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
                Some(PathBuf::from(xdg).join("pdf-agent-rust"))
            } else {
                std::env::var_os("HOME").map(|home| {
                    PathBuf::from(home)
                        .join(".local")
                        .join("share")
                        .join("pdf-agent-rust")
                })
            }
        }
    }

    pub fn new_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self { conn };
        db.init_schema()?;
        Ok(db)
    }

    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        let conn = Connection::open(path)?;
        let db = Self { conn };
        db.init_schema()?;
        Ok(db)
    }

    pub fn get_conn(&self) -> &Connection {
        &self.conn
    }

    fn init_schema(&self) -> Result<()> {
        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS jobs (
                id TEXT PRIMARY KEY,
                file_path TEXT NOT NULL,
                status TEXT NOT NULL,
                progress_stage TEXT NOT NULL,
                current_page INTEGER NOT NULL,
                total_pages INTEGER NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                error_message TEXT
            )",
            [],
        )?;

        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS documents (
                id TEXT PRIMARY KEY,
                job_id TEXT NOT NULL,
                file_path TEXT NOT NULL,
                markdown_content TEXT NOT NULL,
                version_id INTEGER NOT NULL,
                created_at TEXT NOT NULL,
                FOREIGN KEY(job_id) REFERENCES jobs(id)
            )",
            [],
        )?;

        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS quotas (
                date TEXT PRIMARY KEY,
                tokens_used INTEGER NOT NULL,
                limit_threshold INTEGER NOT NULL
            )",
            [],
        )?;

        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL,
                updated_at TEXT NOT NULL
            )",
            [],
        )?;

        Ok(())
    }

    pub fn get_tokens_used(&self, date: &str) -> Result<i64> {
        let mut stmt = self.conn.prepare("SELECT tokens_used FROM quotas WHERE date = ?")?;
        let mut rows = stmt.query([date])?;
        if let Some(row) = rows.next()? {
            Ok(row.get(0)?)
        } else {
            Ok(0)
        }
    }

    pub fn increment_tokens_used(&self, date: &str, amount: i64, limit_threshold: i64) -> Result<()> {
        self.conn.execute(
            "INSERT INTO quotas (date, tokens_used, limit_threshold)
             VALUES (?, ?, ?)
             ON CONFLICT(date) DO UPDATE SET tokens_used = tokens_used + excluded.tokens_used",
            rusqlite::params![date, amount, limit_threshold],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_db_connection_in_memory() {
        let db = DbConnection::new_in_memory().unwrap();
        let tokens = db.get_tokens_used("2026-07-26").unwrap();
        assert_eq!(tokens, 0);
    }

    #[test]
    fn test_increment_tokens_used() {
        let db = DbConnection::new_in_memory().unwrap();
        let date = "2026-07-26";

        db.increment_tokens_used(date, 500, 50000).unwrap();
        assert_eq!(db.get_tokens_used(date).unwrap(), 500);

        db.increment_tokens_used(date, 300, 50000).unwrap();
        assert_eq!(db.get_tokens_used(date).unwrap(), 800);
    }
}
