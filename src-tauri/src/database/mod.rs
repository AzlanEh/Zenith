use crate::migrations;
use rusqlite::{Connection, Result as SqliteResult};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

mod limits_notes;
mod usage;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct App {
    pub id: i64,
    pub name: String,
    pub path: Option<String>,
    pub icon_path: Option<String>,
    pub category: Option<String>,
    pub is_blocked: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HourlyUsage {
    pub hour: i32,
    pub total_seconds: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryUsage {
    pub category: String,
    pub total_seconds: i64,
    pub app_count: i64,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageSession {
    pub id: i64,
    pub app_id: i64,
    pub app_name: String,
    pub start_time: i64,
    pub end_time: i64,
    pub duration_seconds: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppLimit {
    pub id: i64,
    pub app_id: i64,
    pub app_name: String,
    pub daily_limit_minutes: i32,
    pub block_when_exceeded: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppLimitStatus {
    pub id: i64,
    pub app_id: i64,
    pub app_name: String,
    pub daily_limit_minutes: i32,
    pub block_when_exceeded: bool,
    pub used_seconds: i64,
    pub is_exceeded: bool,
    pub emergency_remaining_seconds: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUsage {
    pub app_name: String,
    pub duration_seconds: i64,
    pub session_count: i64,
    pub category: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FocusNote {
    pub id: i64,
    pub session_start_time: i64,
    pub session_end_time: Option<i64>,
    pub content: String,
    pub duration_minutes: i32,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportRecord {
    pub date: String,
    pub app_name: String,
    pub category: String,
    pub duration_seconds: i64,
    pub session_count: i64,
}

pub struct Database {
    pub(super) conn: Connection,
}

fn categorize_app(name: &str) -> Option<&'static str> {
    match name {
        "Visual Studio Code" | "VSCodium" | "Zed" | "Cursor" | "OpenCode" | "Notepad++"
        | "Sublime Text" => Some("Development"),
        "Alacritty" | "kitty" | "Ghostty" | "Foot" | "WezTerm" | "Terminal"
        | "Windows Terminal" | "Command Prompt" | "PowerShell" => Some("Development"),
        "Firefox" | "Chrome" | "Chromium" | "Brave" | "Zen Browser" | "Microsoft Edge" => {
            Some("Browsing")
        }
        "Discord" | "Slack" | "Telegram" | "Thunderbird" | "Microsoft Teams" | "Outlook" => {
            Some("Communication")
        }
        "Spotify" | "VLC" => Some("Entertainment"),
        "Steam" => Some("Gaming"),
        "Obsidian"
        | "LibreOffice"
        | "Notion"
        | "Microsoft Word"
        | "Microsoft Excel"
        | "Microsoft PowerPoint"
        | "GIMP"
        | "Inkscape"
        | "Blender"
        | "Photoshop" => Some("Productivity"),
        "Files" | "Thunar" | "Dolphin" | "File Explorer" => Some("Utilities"),
        _ => None,
    }
}

impl Database {
    pub fn new(db_path: PathBuf) -> SqliteResult<Self> {
        let conn = Connection::open(db_path)?;

        // Enable WAL mode for better concurrent read/write performance.
        // WAL allows readers to proceed without blocking writers and vice versa,
        // which is critical since the background tracker writes every 5 seconds
        // while the UI reads concurrently.
        conn.pragma_update(None, "journal_mode", "WAL")?;

        // Set a busy timeout so queries wait instead of immediately failing
        // when the database is locked by another operation.
        conn.pragma_update(None, "busy_timeout", 5000)?;

        // Enable foreign keys (off by default in SQLite)
        conn.pragma_update(None, "foreign_keys", "ON")?;

        let db = Database { conn };
        db.init_schema()?;
        db.run_migrations()?;
        db.auto_categorize_uncategorized()?;
        Ok(db)
    }

    #[cfg(test)]
    pub fn new_in_memory() -> SqliteResult<Self> {
        let conn = Connection::open_in_memory()?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "busy_timeout", 5000)?;
        conn.pragma_update(None, "foreign_keys", "ON")?;

        let db = Database { conn };
        db.init_schema()?;
        db.run_migrations()?;
        Ok(db)
    }

    fn init_schema(&self) -> SqliteResult<()> {
        // Create core tables - these are the base schema
        // Note: category, is_blocked were added by migration 1 but are included here
        // so fresh installs get the complete schema without relying on ALTER TABLE.
        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS apps (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL UNIQUE,
                path TEXT,
                icon_path TEXT,
                category TEXT,
                is_blocked INTEGER DEFAULT 0,
                created_at INTEGER DEFAULT (strftime('%s', 'now'))
            )",
            [],
        )?;

        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS usage_sessions (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                app_id INTEGER NOT NULL,
                start_time INTEGER NOT NULL,
                end_time INTEGER NOT NULL,
                duration_seconds INTEGER NOT NULL,
                FOREIGN KEY (app_id) REFERENCES apps(id)
            )",
            [],
        )?;

        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS app_limits (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                app_id INTEGER NOT NULL UNIQUE,
                daily_limit_minutes INTEGER NOT NULL,
                block_when_exceeded INTEGER DEFAULT 0,
                FOREIGN KEY (app_id) REFERENCES apps(id)
            )",
            [],
        )?;

        self.conn.execute(
            "CREATE TABLE IF NOT EXISTS focus_notes (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                session_start_time INTEGER NOT NULL,
                session_end_time INTEGER,
                content TEXT NOT NULL,
                duration_minutes INTEGER NOT NULL,
                created_at INTEGER DEFAULT (strftime('%s', 'now'))
            )",
            [],
        )?;

        Ok(())
    }

    /// Run database migrations to update schema
    fn run_migrations(&self) -> SqliteResult<()> {
        migrations::run_migrations(&self.conn)?;
        Ok(())
    }

    pub fn get_or_create_app(&self, name: &str, path: Option<String>) -> SqliteResult<i64> {
        if let Ok((id, category)) = self.conn.query_row(
            "SELECT id, category FROM apps WHERE name = ?1",
            [name],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, Option<String>>(1)?)),
        ) {
            if category.is_none() {
                if let Some(cat) = categorize_app(name) {
                    self.conn.execute(
                        "UPDATE apps SET category = ?1 WHERE id = ?2",
                        rusqlite::params![cat, id],
                    )?;
                }
            }
            return Ok(id);
        }

        let category = categorize_app(name);
        self.conn.execute(
            "INSERT INTO apps (name, path, category) VALUES (?1, ?2, ?3)",
            rusqlite::params![name, &path.unwrap_or_default(), category],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    fn auto_categorize_uncategorized(&self) -> SqliteResult<()> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name FROM apps WHERE category IS NULL")?;
        let rows: Vec<(i64, String)> = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        for (id, name) in rows {
            if let Some(cat) = categorize_app(&name) {
                self.conn.execute(
                    "UPDATE apps SET category = ?1 WHERE id = ?2",
                    rusqlite::params![cat, id],
                )?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[test]
    fn update_session_duration_errors_for_missing_session() {
        let db = Database::new_in_memory().expect("in-memory db");
        let err = db.update_session_duration(999_999, Utc::now().timestamp());
        assert!(matches!(err, Err(rusqlite::Error::QueryReturnedNoRows)));
    }

    #[test]
    fn test_get_weekly_stats_includes_30_days() {
        let db = Database::new_in_memory().expect("in-memory db");
        let app_id = db.get_or_create_app("TestApp", None).unwrap();
        let now = Utc::now().timestamp();

        // 20 days ago (within 30 days)
        let time_20_days_ago = now - (20 * 24 * 60 * 60);
        let s1 = db.start_session(app_id, time_20_days_ago).unwrap();
        db.end_session(s1, time_20_days_ago + 300).unwrap();

        // 35 days ago (outside 30 days)
        let time_35_days_ago = now - (35 * 24 * 60 * 60);
        let s2 = db.start_session(app_id, time_35_days_ago).unwrap();
        db.end_session(s2, time_35_days_ago + 300).unwrap();

        let stats = db.get_weekly_stats().unwrap();
        assert_eq!(stats.len(), 1);
        assert_eq!(stats[0].1, 300);
    }

    #[test]
    fn test_canonical_limit_tracks_usage_and_blocks_case_insensitively() {
        let mut db = Database::new_in_memory().expect("in-memory db");
        db.record_usage_atomic("Chrome", 3700).unwrap();
        db.set_limit_with_block("Google Chrome", 60, true).unwrap();

        assert!(db.is_app_blocked("Chrome").unwrap());
        assert!(db.is_app_blocked("chrome").unwrap());
        assert!(db.get_blocking_limit_info("Chrome").unwrap().is_some());

        let records = db.get_all_limit_records_with_usage().unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].0.app_name, "Chrome");
        assert!(records[0].1 >= 3700);

        db.remove_limit("Google Chrome").unwrap();
        assert!(!db.is_app_blocked("Chrome").unwrap());
    }
}
