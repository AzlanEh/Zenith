use super::{AppUsage, CategoryUsage, Database, HourlyUsage};
use chrono::Utc;
use rusqlite::Result as SqliteResult;

impl Database {
    /// Records a usage session atomically using a transaction.
    /// This ensures either all operations succeed or none do.
    pub fn record_usage_atomic(
        &mut self,
        app_name: &str,
        duration_seconds: i64,
    ) -> SqliteResult<()> {
        let tx = self.conn.transaction()?;

        // Get or create app
        let app_id: i64 =
            match tx.query_row("SELECT id FROM apps WHERE name = ?1", [app_name], |row| {
                row.get(0)
            }) {
                Ok(id) => id,
                Err(_) => {
                    tx.execute(
                        "INSERT INTO apps (name, path) VALUES (?1, ?2)",
                        [app_name, ""],
                    )?;
                    tx.last_insert_rowid()
                }
            };

        let now = Utc::now().timestamp();
        let start_time = now - duration_seconds;

        // Create session with all data at once
        tx.execute(
            "INSERT INTO usage_sessions (app_id, start_time, end_time, duration_seconds) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![app_id, start_time, now, duration_seconds],
        )?;

        tx.commit()
    }

    pub fn cleanup_orphaned_sessions(&self, max_age_seconds: i64) -> SqliteResult<usize> {
        let rows = self.conn.execute(
            "DELETE FROM usage_sessions WHERE duration_seconds = 0 AND end_time = start_time AND start_time < strftime('%s','now') - ?1",
            rusqlite::params![max_age_seconds],
        )?;
        Ok(rows)
    }

    pub fn start_session(&self, app_id: i64, start_time: i64) -> SqliteResult<i64> {
        self.conn.execute(
            "INSERT INTO usage_sessions (app_id, start_time, end_time, duration_seconds) VALUES (?1, ?2, ?2, 0)",
            rusqlite::params![app_id, start_time],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn end_session(&self, session_id: i64, end_time: i64) -> SqliteResult<()> {
        let duration: i64 = self.conn.query_row(
            "SELECT start_time FROM usage_sessions WHERE id = ?1",
            rusqlite::params![session_id],
            |row| {
                let start_time: i64 = row.get(0)?;
                Ok(end_time - start_time)
            },
        )?;

        self.conn.execute(
            "UPDATE usage_sessions SET end_time = ?1, duration_seconds = ?2 WHERE id = ?3",
            rusqlite::params![end_time, duration, session_id],
        )?;

        Ok(())
    }

    pub fn update_session_duration(&self, session_id: i64, end_time: i64) -> SqliteResult<()> {
        let rows = self.conn.execute(
            "UPDATE usage_sessions SET end_time = ?1, duration_seconds = ?1 - start_time WHERE id = ?2",
            rusqlite::params![end_time, session_id],
        )?;
        if rows != 1 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        Ok(())
    }

    pub fn get_usage_today(&self, app_name: &str) -> SqliteResult<i64> {
        // Use SQLite's local time calculation for start of day
        // For in-progress sessions, compute duration dynamically
        self.conn.query_row(
            "SELECT COALESCE(SUM(
                CASE WHEN us.duration_seconds = 0 AND us.end_time = us.start_time AND us.start_time > strftime('%s','now') - 15
                     THEN MAX(strftime('%s','now') - us.start_time, 0)
                     ELSE us.duration_seconds
                END
             ), 0) FROM usage_sessions us
             JOIN apps a ON us.app_id = a.id
             WHERE a.name = ?1 AND date(us.start_time, 'unixepoch', 'localtime') = date('now', 'localtime')",
            rusqlite::params![app_name],
            |row| row.get(0),
        )
    }

    pub fn get_daily_usage(&self) -> SqliteResult<Vec<AppUsage>> {
        // Use SQLite's local time calculation
        // For in-progress sessions (end_time == start_time, duration_seconds == 0),
        // compute duration dynamically so they appear immediately in the UI
        // Only applies to sessions started within last 15s to avoid orphaned session accumulation
        let mut stmt = self.conn.prepare(
            "SELECT a.name,
                    COALESCE(SUM(
                        CASE WHEN us.duration_seconds = 0 AND us.end_time = us.start_time AND us.start_time > strftime('%s','now') - 15
                             THEN MAX(strftime('%s','now') - us.start_time, 0)
                             ELSE us.duration_seconds
                        END
                    ), 0) as total_duration,
                    COUNT(us.id), a.category
             FROM apps a
             LEFT JOIN usage_sessions us ON a.id = us.app_id 
                AND date(us.start_time, 'unixepoch', 'localtime') = date('now', 'localtime')
             GROUP BY a.id
             HAVING total_duration > 0 OR COUNT(us.id) > 0
             ORDER BY total_duration DESC",
        )?;

        let rows = stmt.query_map([], |row| {
            Ok(AppUsage {
                app_name: row.get(0)?,
                duration_seconds: row.get(1)?,
                session_count: row.get(2)?,
                category: row.get(3)?,
            })
        })?;

        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }

    pub fn get_weekly_stats(&self) -> SqliteResult<Vec<(i64, i64)>> {
        let cutoff = Utc::now().timestamp() - (30 * 24 * 60 * 60);

        let mut stmt = self.conn.prepare(
            "SELECT DATE(start_time, 'unixepoch', 'localtime') as day,
                    SUM(CASE WHEN duration_seconds = 0 AND end_time = start_time AND start_time > strftime('%s','now') - 15
                             THEN MAX(strftime('%s','now') - start_time, 0)
                             ELSE duration_seconds END)
             FROM usage_sessions
             WHERE start_time >= ?1
             GROUP BY day
             ORDER BY day ASC",
        )?;

        let rows = stmt.query_map([cutoff], |row| {
            let day_str: String = row.get(0)?;
            // Parse the date string, falling back to current time if parsing fails
            let day = chrono::NaiveDate::parse_from_str(&day_str, "%Y-%m-%d")
                .ok()
                .and_then(|d| d.and_hms_opt(12, 0, 0)) // Use noon to avoid timezone edge cases
                .map(|dt| dt.and_utc().timestamp())
                .unwrap_or_else(|| Utc::now().timestamp());
            Ok((day, row.get(1)?))
        })?;

        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }

    pub fn get_hourly_usage(&self) -> SqliteResult<Vec<HourlyUsage>> {
        let mut stmt = self.conn.prepare(
                    "SELECT CAST(strftime('%H', start_time, 'unixepoch', 'localtime') AS INTEGER) as hour, 
                    SUM(
                        CASE WHEN duration_seconds = 0 AND end_time = start_time AND start_time > strftime('%s','now') - 15
                             THEN MAX(strftime('%s','now') - start_time, 0)
                             ELSE duration_seconds
                        END
                    ) as total
             FROM usage_sessions
             WHERE date(start_time, 'unixepoch', 'localtime') = date('now', 'localtime')
             GROUP BY hour
             ORDER BY hour ASC",
        )?;

        let rows = stmt.query_map([], |row| {
            Ok(HourlyUsage {
                hour: row.get(0)?,
                total_seconds: row.get(1)?,
            })
        })?;

        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }

    pub fn get_weekly_hourly_usage(&self) -> SqliteResult<Vec<(String, i32, i64)>> {
        let week_ago = Utc::now().timestamp() - (6 * 24 * 60 * 60); // Last 7 days including today
        let mut stmt = self.conn.prepare(
                    "SELECT date(start_time, 'unixepoch', 'localtime') as date_str,
                    (CAST(strftime('%H', start_time, 'unixepoch', 'localtime') AS INTEGER) * 2) + 
                    (CAST(strftime('%M', start_time, 'unixepoch', 'localtime') AS INTEGER) / 30) as half_hour, 
                    SUM(
                        CASE WHEN duration_seconds = 0 AND end_time = start_time AND start_time > strftime('%s','now') - 15
                             THEN MAX(strftime('%s','now') - start_time, 0)
                             ELSE duration_seconds
                        END
                    ) as total
             FROM usage_sessions
             WHERE start_time >= ?1
             GROUP BY date_str, half_hour
             ORDER BY date_str ASC, half_hour ASC",
        )?;

        let rows = stmt.query_map([week_ago], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i32>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?;

        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }

    pub fn get_category_usage(&self) -> SqliteResult<Vec<CategoryUsage>> {
        let mut stmt = self.conn.prepare(
            "SELECT COALESCE(a.category, 'Uncategorized') as category, 
                    SUM(
                        CASE WHEN us.duration_seconds = 0 AND us.end_time = us.start_time AND us.start_time > strftime('%s','now') - 15
                             THEN MAX(strftime('%s','now') - us.start_time, 0)
                             ELSE us.duration_seconds
                        END
                    ) as total,
                    COUNT(DISTINCT a.id) as app_count
             FROM usage_sessions us
             JOIN apps a ON us.app_id = a.id
             WHERE date(us.start_time, 'unixepoch', 'localtime') = date('now', 'localtime')
             GROUP BY COALESCE(a.category, 'Uncategorized')
             ORDER BY total DESC",
        )?;

        let rows = stmt.query_map([], |row| {
            Ok(CategoryUsage {
                category: row.get(0)?,
                total_seconds: row.get(1)?,
                app_count: row.get(2)?,
            })
        })?;

        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }

    /// Get daily totals within a date range for historical analysis
    /// Returns: Vec of (date_string, total_seconds)
    pub fn get_daily_totals_in_range(
        &self,
        start_timestamp: i64,
        end_timestamp: i64,
    ) -> SqliteResult<Vec<(String, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT 
                date(us.start_time, 'unixepoch', 'localtime') as date,
                SUM(us.duration_seconds) as total_seconds
             FROM usage_sessions us
             WHERE us.start_time >= ?1 AND us.start_time <= ?2
             GROUP BY date
             ORDER BY date ASC",
        )?;

        let rows = stmt.query_map(rusqlite::params![start_timestamp, end_timestamp], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?;

        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }

    /// Get app usage breakdown within a date range for historical analysis
    /// Returns: Vec of AppUsage with totals for the entire range
    pub fn get_app_usage_in_range(
        &self,
        start_timestamp: i64,
        end_timestamp: i64,
    ) -> SqliteResult<Vec<AppUsage>> {
        let mut stmt = self.conn.prepare(
            "SELECT 
                a.name,
                COALESCE(SUM(us.duration_seconds), 0) as total_seconds,
                COUNT(us.id) as session_count,
                a.category
             FROM usage_sessions us
             JOIN apps a ON us.app_id = a.id
             WHERE us.start_time >= ?1 AND us.start_time <= ?2
             GROUP BY a.id
             ORDER BY total_seconds DESC",
        )?;

        let rows = stmt.query_map(rusqlite::params![start_timestamp, end_timestamp], |row| {
            Ok(AppUsage {
                app_name: row.get(0)?,
                duration_seconds: row.get(1)?,
                session_count: row.get(2)?,
                category: row.get(3)?,
            })
        })?;

        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }

    /// Get category usage within a date range for historical analysis
    pub fn get_category_usage_in_range(
        &self,
        start_timestamp: i64,
        end_timestamp: i64,
    ) -> SqliteResult<Vec<CategoryUsage>> {
        let mut stmt = self.conn.prepare(
            "SELECT 
                COALESCE(a.category, 'Uncategorized') as category,
                SUM(us.duration_seconds) as total_seconds,
                COUNT(DISTINCT a.id) as app_count
             FROM usage_sessions us
             JOIN apps a ON us.app_id = a.id
             WHERE us.start_time >= ?1 AND us.start_time <= ?2
             GROUP BY COALESCE(a.category, 'Uncategorized')
             ORDER BY total_seconds DESC",
        )?;

        let rows = stmt.query_map(rusqlite::params![start_timestamp, end_timestamp], |row| {
            Ok(CategoryUsage {
                category: row.get(0)?,
                total_seconds: row.get(1)?,
                app_count: row.get(2)?,
            })
        })?;

        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }
}
