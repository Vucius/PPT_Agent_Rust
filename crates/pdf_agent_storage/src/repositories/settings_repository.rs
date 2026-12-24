use crate::db::DbConnection;
use crate::error::Result;
use crate::models::settings_record::SettingsRecord;

impl DbConnection {
    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let mut stmt = self.get_conn().prepare("SELECT value FROM settings WHERE key = ?")?;
        let mut rows = stmt.query([key])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.get_conn().execute(
            "INSERT INTO settings (key, value, updated_at)
             VALUES (?, ?, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            rusqlite::params![key, value],
        )?;
        Ok(())
    }

    pub fn get_all_settings(&self) -> Result<Vec<SettingsRecord>> {
        let mut stmt = self.get_conn().prepare("SELECT key, value, updated_at FROM settings")?;
        let rows = stmt.query_map([], |row| {
            Ok(SettingsRecord {
                key: row.get(0)?,
                value: row.get(1)?,
                updated_at: row.get(2)?,
            })
        })?;
        let mut settings = Vec::new();
        for r in rows {
            settings.push(r?);
        }
        Ok(settings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_settings_repository() {
        let db = DbConnection::new_in_memory().unwrap();
        // Initialize settings table if not done by init_schema
        let _ = db.get_conn().execute(
            "CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL, updated_at TEXT NOT NULL)",
            [],
        );

        assert_eq!(db.get_setting("theme").unwrap(), None);

        db.set_setting("theme", "dark").unwrap();
        assert_eq!(db.get_setting("theme").unwrap(), Some("dark".to_string()));

        let all = db.get_all_settings().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].key, "theme");
        assert_eq!(all[0].value, "dark");
    }
}
