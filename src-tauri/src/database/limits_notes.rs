use super::{App, AppLimit, Database, ExportRecord, FocusNote};
use chrono::Utc;
use rusqlite::{OptionalExtension, Result as SqliteResult};

impl Database {
    pub fn set_limit(&self, app_name: &str, minutes: i32) -> SqliteResult<()> {
        let app_id = self.get_or_create_app(app_name, None)?;
        self.conn.execute(
            "INSERT OR REPLACE INTO app_limits (app_id, daily_limit_minutes) VALUES (?1, ?2)",
            rusqlite::params![app_id, minutes as i64],
        )?;
        Ok(())
    }

    pub fn get_limit(&self, app_name: &str) -> SqliteResult<Option<i32>> {
        self.conn
            .query_row(
                "SELECT al.daily_limit_minutes FROM app_limits al
             JOIN apps a ON al.app_id = a.id
             WHERE a.name = ?1",
                [app_name],
                |row| row.get(0),
            )
            .optional()
    }

    pub fn get_all_limits(&self) -> SqliteResult<Vec<AppLimit>> {
        let mut stmt = self.conn.prepare(
            "SELECT al.id, al.app_id, a.name, al.daily_limit_minutes, COALESCE(al.block_when_exceeded, 0)
             FROM app_limits al
             JOIN apps a ON al.app_id = a.id",
        )?;

        let rows = stmt.query_map([], |row| {
            Ok(AppLimit {
                id: row.get(0)?,
                app_id: row.get(1)?,
                app_name: row.get(2)?,
                daily_limit_minutes: row.get(3)?,
                block_when_exceeded: row.get::<_, i32>(4)? != 0,
            })
        })?;

        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }

    pub fn remove_limit(&self, app_name: &str) -> SqliteResult<()> {
        let canonical = crate::window_tracker::canonical_app_name(app_name, None)
            .unwrap_or_else(|| app_name.to_string());
        self.conn.execute(
            "DELETE FROM app_limits WHERE app_id IN (SELECT id FROM apps WHERE LOWER(name) = LOWER(?1) OR LOWER(name) = LOWER(?2))",
            rusqlite::params![app_name, canonical],
        )?;
        Ok(())
    }

    pub fn set_limit_with_block(
        &self,
        app_name: &str,
        minutes: i32,
        block_when_exceeded: bool,
    ) -> SqliteResult<()> {
        let canonical = crate::window_tracker::canonical_app_name(app_name, None)
            .unwrap_or_else(|| app_name.to_string());
        let app_id = self.get_or_create_app(&canonical, None)?;
        self.conn.execute(
            "INSERT OR REPLACE INTO app_limits (app_id, daily_limit_minutes, block_when_exceeded) VALUES (?1, ?2, ?3)",
            rusqlite::params![app_id, minutes as i64, block_when_exceeded as i32],
        )?;
        Ok(())
    }

    pub fn set_app_category(&self, app_name: &str, category: &str) -> SqliteResult<()> {
        self.conn.execute(
            "UPDATE apps SET category = ?1 WHERE name = ?2",
            rusqlite::params![category, app_name],
        )?;
        Ok(())
    }

    pub fn is_app_blocked(&self, app_name: &str) -> SqliteResult<bool> {
        Ok(self.get_blocking_limit_info(app_name)?.is_some())
    }

    /// Returns `Some((daily_limit_minutes, used_seconds))` if the app has `block_when_exceeded`
    /// enabled and today's usage has reached or exceeded its limit.
    pub fn get_blocking_limit_info(&self, app_name: &str) -> SqliteResult<Option<(i32, i64)>> {
        let canonical = crate::window_tracker::canonical_app_name(app_name, None)
            .unwrap_or_else(|| app_name.to_string());

        // Fast path: check if app has a blocking limit at all
        let has_blocking_limit: bool = self
            .conn
            .query_row(
                "SELECT al.block_when_exceeded = 1
             FROM apps a
             JOIN app_limits al ON a.id = al.app_id
             WHERE LOWER(a.name) = LOWER(?1) OR LOWER(a.name) = LOWER(?2)
             LIMIT 1",
                rusqlite::params![app_name, canonical],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or(false);

        if !has_blocking_limit {
            return Ok(None);
        }

        // Slow path: app has blocking enabled, check if usage exceeds limit
        let result: Option<(i32, i64)> = self
            .conn
            .query_row(
                "SELECT al.daily_limit_minutes, COALESCE(SUM(
                    CASE WHEN us.duration_seconds = 0 AND us.end_time = us.start_time AND us.start_time > strftime('%s','now') - 15
                          THEN MAX(strftime('%s','now') - us.start_time, 0)
                          ELSE us.duration_seconds
                     END
                  ), 0)
             FROM apps a
             JOIN app_limits al ON a.id = al.app_id AND al.block_when_exceeded = 1
             LEFT JOIN usage_sessions us ON a.id = us.app_id 
                AND date(us.start_time, 'unixepoch', 'localtime') = date('now', 'localtime')
             WHERE LOWER(a.name) = LOWER(?1) OR LOWER(a.name) = LOWER(?2)
             GROUP BY a.id
             LIMIT 1",
                rusqlite::params![app_name, canonical],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;

        if let Some((limit_minutes, used_seconds)) = result {
            let limit_seconds = (limit_minutes as i64) * 60;
            if used_seconds >= limit_seconds {
                return Ok(Some((limit_minutes, used_seconds)));
            }
        }

        Ok(None)
    }

    pub fn get_all_apps(&self) -> SqliteResult<Vec<App>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, path, icon_path, category, COALESCE(is_blocked, 0), created_at FROM apps"
        )?;

        let rows = stmt.query_map([], |row| {
            Ok(App {
                id: row.get(0)?,
                name: row.get(1)?,
                path: row.get(2)?,
                icon_path: row.get(3)?,
                category: row.get(4)?,
                is_blocked: row.get::<_, i32>(5)? != 0,
                created_at: row.get(6)?,
            })
        })?;

        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }

    /// Get all limits along with today's usage seconds.
    pub fn get_all_limit_records_with_usage(&self) -> SqliteResult<Vec<(AppLimit, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT al.id, al.app_id, a.name, al.daily_limit_minutes, COALESCE(al.block_when_exceeded, 0),
                    COALESCE(SUM(
                        CASE WHEN us.duration_seconds = 0 AND us.end_time = us.start_time AND us.start_time > strftime('%s','now') - 15
                             THEN MAX(strftime('%s','now') - us.start_time, 0)
                             ELSE us.duration_seconds
                        END
                    ), 0)
             FROM app_limits al
             JOIN apps a ON al.app_id = a.id
             LEFT JOIN usage_sessions us ON a.id = us.app_id
                AND date(us.start_time, 'unixepoch', 'localtime') = date('now', 'localtime')
             GROUP BY al.id",
        )?;

        let rows = stmt.query_map([], |row| {
            let limit = AppLimit {
                id: row.get(0)?,
                app_id: row.get(1)?,
                app_name: row.get(2)?,
                daily_limit_minutes: row.get(3)?,
                block_when_exceeded: row.get::<_, i32>(4)? != 0,
            };
            let used_seconds: i64 = row.get(5)?;
            Ok((limit, used_seconds))
        })?;

        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }

    /// Get limit status for all apps with limits set
    /// Returns: (app_name, limit_minutes, used_seconds, block_when_exceeded)
    pub fn get_all_limit_status(&self) -> SqliteResult<Vec<(String, i32, i64, bool)>> {
        let mut stmt = self.conn.prepare(
            "SELECT a.name, al.daily_limit_minutes,
                    COALESCE(SUM(
                        CASE WHEN us.duration_seconds = 0 AND us.end_time = us.start_time AND us.start_time > strftime('%s','now') - 15
                             THEN MAX(strftime('%s','now') - us.start_time, 0)
                             ELSE us.duration_seconds
                        END
                    ), 0),
                    al.block_when_exceeded
             FROM apps a
             JOIN app_limits al ON a.id = al.app_id
             LEFT JOIN usage_sessions us ON a.id = us.app_id 
                AND date(us.start_time, 'unixepoch', 'localtime') = date('now', 'localtime')
             GROUP BY a.id",
        )?;

        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i32>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i32>(3)? != 0,
            ))
        })?;

        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }

    /// Delete usage sessions older than the specified number of days.
    /// Returns the number of deleted rows.
    pub fn cleanup_old_data(&self, retention_days: i64) -> SqliteResult<usize> {
        let cutoff = Utc::now().timestamp() - (retention_days * 24 * 60 * 60);

        let deleted = self.conn.execute(
            "DELETE FROM usage_sessions WHERE end_time < ?1",
            rusqlite::params![cutoff],
        )?;

        Ok(deleted)
    }

    /// Completely wipe all user data (usage history, limits, categories, etc.)
    pub fn wipe_all_data(&self) -> SqliteResult<()> {
        self.conn.execute("DELETE FROM usage_sessions", [])?;
        self.conn.execute("DELETE FROM app_limits", [])?;
        // Apps table holds the categories and app state
        self.conn.execute("DELETE FROM apps", [])?;
        // Vacuum to shrink the DB file size
        self.conn.execute("VACUUM", [])?;
        Ok(())
    }

    /// Export usage data within a date range
    /// Returns: Vec of (date, app_name, category, duration_seconds, session_count)
    pub fn export_usage_data(
        &self,
        start_timestamp: i64,
        end_timestamp: i64,
    ) -> SqliteResult<Vec<ExportRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT 
                date(us.start_time, 'unixepoch', 'localtime') as date,
                a.name as app_name,
                COALESCE(a.category, 'Uncategorized') as category,
                SUM(us.duration_seconds) as total_seconds,
                COUNT(us.id) as session_count
             FROM usage_sessions us
             JOIN apps a ON us.app_id = a.id
             WHERE us.start_time >= ?1 AND us.start_time <= ?2
             GROUP BY date, a.id
             ORDER BY date DESC, total_seconds DESC",
        )?;

        let rows = stmt.query_map(rusqlite::params![start_timestamp, end_timestamp], |row| {
            Ok(ExportRecord {
                date: row.get(0)?,
                app_name: row.get(1)?,
                category: row.get(2)?,
                duration_seconds: row.get(3)?,
                session_count: row.get(4)?,
            })
        })?;

        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }

    pub fn import_usage_data(&mut self, records: &[ExportRecord]) -> SqliteResult<i64> {
        let tx = self.conn.transaction()?;
        let mut count = 0i64;
        let mut seen = std::collections::HashSet::new();

        for record in records {
            let key = format!("{}-{}", record.date, record.app_name);
            if seen.contains(&key) {
                continue;
            }
            seen.insert(key);

            let app_id: i64 = match tx.query_row(
                "SELECT id FROM apps WHERE name = ?1",
                [&record.app_name],
                |row| row.get(0),
            ) {
                Ok(id) => id,
                Err(_) => {
                    tx.execute(
                        "INSERT INTO apps (name, path, category) VALUES (?1, '', ?2)",
                        rusqlite::params![&record.app_name, &record.category],
                    )?;
                    tx.last_insert_rowid()
                }
            };

            let date_naive = chrono::NaiveDate::parse_from_str(&record.date, "%Y-%m-%d")
                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
            let start_time = date_naive
                .and_hms_opt(0, 0, 0)
                .ok_or_else(|| {
                    let err: Box<dyn std::error::Error + Send + Sync> = "invalid datetime".into();
                    rusqlite::Error::ToSqlConversionFailure(err)
                })?
                .and_utc()
                .timestamp();
            let end_time = start_time + record.duration_seconds;

            tx.execute(
                "INSERT INTO usage_sessions (app_id, start_time, end_time, duration_seconds) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![app_id, start_time, end_time, record.duration_seconds],
            )?;
            count += 1;
        }

        tx.commit()?;
        Ok(count)
    }

    /// Save a focus session note
    pub fn save_focus_note(
        &self,
        session_start_time: i64,
        content: &str,
        duration_minutes: i32,
    ) -> SqliteResult<i64> {
        self.conn.execute(
            "INSERT INTO focus_notes (session_start_time, content, duration_minutes) VALUES (?1, ?2, ?3)",
            rusqlite::params![session_start_time, content, duration_minutes],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Get all focus notes
    pub fn get_focus_notes(&self) -> SqliteResult<Vec<FocusNote>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, session_start_time, session_end_time, content, duration_minutes, created_at
             FROM focus_notes ORDER BY session_start_time DESC",
        )?;

        let rows = stmt.query_map([], |row| {
            Ok(FocusNote {
                id: row.get(0)?,
                session_start_time: row.get(1)?,
                session_end_time: row.get(2)?,
                content: row.get(3)?,
                duration_minutes: row.get(4)?,
                created_at: row.get(5)?,
            })
        })?;

        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }

    /// Get all blocked apps in a single query (fixes N+1 query problem)
    /// Returns app names where block_when_exceeded is true AND usage exceeds limit
    pub fn get_blocked_apps(&self) -> SqliteResult<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT a.name
             FROM apps a
             JOIN app_limits al ON a.id = al.app_id
             LEFT JOIN usage_sessions us ON a.id = us.app_id 
                AND date(us.start_time, 'unixepoch', 'localtime') = date('now', 'localtime')
             WHERE al.block_when_exceeded = 1
             GROUP BY a.id
             HAVING COALESCE(SUM(
                  CASE WHEN us.duration_seconds = 0 AND us.end_time = us.start_time AND us.start_time > strftime('%s','now') - 15
                       THEN MAX(strftime('%s','now') - us.start_time, 0)
                       ELSE us.duration_seconds
                  END
              ), 0) >= (al.daily_limit_minutes * 60)",
        )?;

        let rows = stmt.query_map([], |row| row.get(0))?;

        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }
}
