use crate::db::DbConnection;
use crate::error::Result;

impl DbConnection {
    pub fn get_quota(&self, date: &str) -> Result<(i64, i64)> {
        let mut stmt = self.get_conn().prepare("SELECT tokens_used, limit_threshold FROM quotas WHERE date = ?")?;
        let mut rows = stmt.query([date])?;
        if let Some(row) = rows.next()? {
            Ok((row.get(0)?, row.get(1)?))
        } else {
            Ok((0, 50000))
        }
    }

    pub fn get_usage_trend(&self, days: usize) -> Result<Vec<(String, i64)>> {
        let mut stmt = self.get_conn().prepare("SELECT date, tokens_used FROM quotas ORDER BY date DESC LIMIT ?")?;
        let rows = stmt.query_map([days as i64], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let mut result = Vec::new();
        for r in rows {
            result.push(r?);
        }
        result.reverse();
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_quota_repository() {
        let db = DbConnection::new_in_memory().unwrap();
        let (used, limit) = db.get_quota("2026-07-26").unwrap();
        assert_eq!(used, 0);
        assert_eq!(limit, 50000);

        db.increment_tokens_used("2026-07-26", 1000, 50000).unwrap();
        let (used, limit) = db.get_quota("2026-07-26").unwrap();
        assert_eq!(used, 1000);
        assert_eq!(limit, 50000);

        let trend = db.get_usage_trend(7).unwrap();
        assert_eq!(trend.len(), 1);
        assert_eq!(trend[0], ("2026-07-26".to_string(), 1000));
    }
}
