use super::{CmdResult, DailyStats, DayStats, WeeklyStats};
use crate::break_reminder::BreakSettings;
use crate::commands;
use crate::database::{AppUsage, CategoryUsage, ExportRecord, HourlyUsage};
use crate::error::WellbeingError;
use crate::focus_mode::FocusSettings;
use crate::goals::GoalsState;
use crate::notification_settings::NotificationSettings;
use crate::AppState;
use std::fs::OpenOptions;
use std::io::Write;
use tauri::State;

#[tauri::command]
pub async fn get_daily_usage(state: State<'_, AppState>) -> CmdResult<DailyStats> {
    let db = state.db.lock().await;
    let apps = db.get_daily_usage()?;

    let total_seconds: i64 = apps.iter().map(|a| a.duration_seconds).sum();

    tracing::debug!(
        app_count = apps.len(),
        total_seconds,
        "get_daily_usage called by frontend"
    );

    Ok(DailyStats {
        total_seconds,
        apps,
    })
}

#[tauri::command]
pub async fn get_weekly_stats(state: State<'_, AppState>) -> CmdResult<WeeklyStats> {
    let db = state.db.lock().await;
    let raw_stats = db.get_weekly_stats()?;

    let days: Vec<commands::DayStats> = raw_stats
        .iter()
        .map(|(timestamp, seconds)| {
            let date = chrono::DateTime::from_timestamp(*timestamp, 0)
                .map(|dt| dt.format("%Y-%m-%d").to_string())
                .unwrap_or_else(|| "1970-01-01".to_string());

            commands::DayStats {
                date,
                timestamp: *timestamp,
                total_seconds: *seconds,
            }
        })
        .collect();

    let total_seconds: i64 = days.iter().map(|d| d.total_seconds).sum();

    Ok(WeeklyStats {
        days,
        total_seconds,
    })
}

#[tauri::command]
pub async fn record_usage(
    state: State<'_, AppState>,
    app_name: String,
    duration_seconds: i64,
) -> CmdResult<()> {
    if duration_seconds < 0 {
        return Err(WellbeingError::Other(
            "Duration cannot be negative".to_string(),
        ));
    }
    let mut db = state.db.lock().await;
    db.record_usage_atomic(&app_name, duration_seconds)?;
    Ok(())
}

#[tauri::command]
pub async fn get_hourly_usage(state: State<'_, AppState>) -> CmdResult<Vec<HourlyUsage>> {
    let db = state.db.lock().await;
    Ok(db.get_hourly_usage()?)
}

#[derive(serde::Serialize)]
pub struct WeeklyHourlyUsage {
    date: String,
    hour: i32,
    total_seconds: i64,
}

#[tauri::command]
pub async fn get_weekly_hourly_usage(
    state: State<'_, AppState>,
) -> CmdResult<Vec<WeeklyHourlyUsage>> {
    let db = state.db.lock().await;
    let raw = db.get_weekly_hourly_usage()?;
    Ok(raw
        .into_iter()
        .map(|(date, hour, total_seconds)| WeeklyHourlyUsage {
            date,
            hour,
            total_seconds,
        })
        .collect())
}

#[tauri::command]
pub async fn get_category_usage(state: State<'_, AppState>) -> CmdResult<Vec<CategoryUsage>> {
    let db = state.db.lock().await;
    Ok(db.get_category_usage()?)
}

#[tauri::command]
pub async fn wipe_all_data(state: State<'_, AppState>, confirmation_text: String) -> CmdResult<()> {
    if confirmation_text.trim() != "DELETE" {
        return Err(WellbeingError::Other(
            "Confirmation text mismatch. Type DELETE to confirm data wipe.".to_string(),
        ));
    }
    wipe_all_data_internal(state.inner()).await
}

pub async fn wipe_all_data_internal(state: &AppState) -> CmdResult<()> {
    let db = state.db.lock().await;
    db.wipe_all_data()?;
    drop(db);

    // Reset tracker state to avoid stale session IDs after wipe
    {
        let tracker = state.tracker.lock().await;
        tracker.reset_state().await;
    }

    {
        let background_tracker = state.background_tracker.lock().await;
        if let Some(ref tracker) = *background_tracker {
            tracker.reset_state().await;
        }
    }

    // Clear in-memory state
    let mut goals_state = state.goals_state.lock().await;
    *goals_state = GoalsState::new();

    state.emergency_access.clear().await;

    // Clear persisted settings files and reset in-memory managers
    crate::settings_store::clear_all_settings_files()?;
    let _ = state
        .focus_manager
        .update_settings(FocusSettings::default())
        .await;
    state
        .break_reminder
        .update_settings(BreakSettings::default())
        .await;
    state
        .notification_manager
        .update_settings(NotificationSettings::default())
        .await;
    state.break_reminder.reset_timer().await;
    state.break_reminder.end_break().await;
    state.notification_manager.unmute();

    Ok(())
}

#[tauri::command]
pub fn save_export_file(file_path: String, content: String) -> CmdResult<()> {
    if file_path.trim().is_empty() {
        return Err(WellbeingError::Export("Export path is empty".into()));
    }

    if file_path.len() > 4096 || file_path.contains('\0') {
        return Err(WellbeingError::Export("Invalid export path".into()));
    }

    let path = std::path::PathBuf::from(&file_path);
    if !path.is_absolute() {
        return Err(WellbeingError::Export(
            "Export path must be absolute".into(),
        ));
    }

    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .ok_or_else(|| WellbeingError::Export("Export file must have an extension".into()))?;

    if extension != "csv" && extension != "json" {
        return Err(WellbeingError::Export(
            "Only CSV and JSON exports are allowed".into(),
        ));
    }

    let raw_parent = path
        .parent()
        .ok_or_else(|| {
            WellbeingError::Export("Export path must include a parent directory".into())
        })?
        .canonicalize()
        .map_err(|_| WellbeingError::Export("Export parent directory does not exist".into()))?;

    let canonical_parent_str = raw_parent.to_string_lossy().into_owned();
    #[cfg(target_os = "windows")]
    let canonical_parent_str = canonical_parent_str
        .strip_prefix(r"\\?\UNC\")
        .map(|s| format!(r"\\{}", s))
        .or_else(|| {
            canonical_parent_str
                .strip_prefix(r"\\?\")
                .map(|s| s.to_string())
        })
        .unwrap_or_else(|| canonical_parent_str.to_string());

    let canonical_parent = std::path::PathBuf::from(canonical_parent_str);

    let canonical_path = canonical_parent.join(
        path.file_name()
            .ok_or_else(|| WellbeingError::Export("Invalid export file name".into()))?,
    );

    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&canonical_path)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                WellbeingError::Export(
                    "Export file already exists. Remove it first or choose a different name."
                        .into(),
                )
            } else {
                WellbeingError::Io(e)
            }
        })?;
    file.write_all(content.as_bytes())?;
    Ok(())
}

#[tauri::command]
pub async fn export_usage_data(
    state: State<'_, AppState>,
    start_date: String,
    end_date: String,
) -> CmdResult<Vec<ExportRecord>> {
    // Parse dates (YYYY-MM-DD format) and convert to timestamps
    let start_timestamp = chrono::NaiveDate::parse_from_str(&start_date, "%Y-%m-%d")
        .map_err(|e| WellbeingError::Export(format!("Invalid start date: {}", e)))?
        .and_hms_opt(0, 0, 0)
        .ok_or_else(|| WellbeingError::Export("Invalid start time".into()))?
        .and_utc()
        .timestamp();

    let end_timestamp = chrono::NaiveDate::parse_from_str(&end_date, "%Y-%m-%d")
        .map_err(|e| WellbeingError::Export(format!("Invalid end date: {}", e)))?
        .and_hms_opt(23, 59, 59)
        .ok_or_else(|| WellbeingError::Export("Invalid end time".into()))?
        .and_utc()
        .timestamp();

    let db = state.db.lock().await;
    Ok(db.export_usage_data(start_timestamp, end_timestamp)?)
}

#[tauri::command]
pub async fn import_usage_data(
    state: State<'_, AppState>,
    records: Vec<ExportRecord>,
) -> CmdResult<i64> {
    let mut db = state.db.lock().await;
    Ok(db.import_usage_data(&records)?)
}

/// Historical data response containing daily totals and app breakdown
#[derive(serde::Serialize)]
pub struct HistoricalData {
    daily_totals: Vec<DayStats>,
    app_usage: Vec<AppUsage>,
    category_usage: Vec<CategoryUsage>,
    total_seconds: i64,
}

#[tauri::command]
pub async fn get_historical_data(
    state: State<'_, AppState>,
    start_date: String,
    end_date: String,
) -> CmdResult<HistoricalData> {
    // Parse dates (YYYY-MM-DD format) and convert to timestamps
    let start_timestamp = chrono::NaiveDate::parse_from_str(&start_date, "%Y-%m-%d")
        .map_err(|e| WellbeingError::Export(format!("Invalid start date: {}", e)))?
        .and_hms_opt(0, 0, 0)
        .ok_or_else(|| WellbeingError::Export("Invalid start time".into()))?
        .and_utc()
        .timestamp();

    let end_timestamp = chrono::NaiveDate::parse_from_str(&end_date, "%Y-%m-%d")
        .map_err(|e| WellbeingError::Export(format!("Invalid end date: {}", e)))?
        .and_hms_opt(23, 59, 59)
        .ok_or_else(|| WellbeingError::Export("Invalid end time".into()))?
        .and_utc()
        .timestamp();

    let db = state.db.lock().await;

    // Get daily totals
    let raw_totals = db.get_daily_totals_in_range(start_timestamp, end_timestamp)?;
    let daily_totals: Vec<DayStats> = raw_totals
        .iter()
        .map(|(date_str, seconds)| {
            let timestamp = chrono::NaiveDate::parse_from_str(date_str, "%Y-%m-%d")
                .ok()
                .and_then(|d| d.and_hms_opt(12, 0, 0))
                .map(|dt| dt.and_utc().timestamp())
                .unwrap_or(0);

            DayStats {
                date: date_str.clone(),
                timestamp,
                total_seconds: *seconds,
            }
        })
        .collect();

    // Get app usage breakdown
    let app_usage = db.get_app_usage_in_range(start_timestamp, end_timestamp)?;

    // Get category usage breakdown
    let category_usage = db.get_category_usage_in_range(start_timestamp, end_timestamp)?;

    // Calculate total
    let total_seconds: i64 = daily_totals.iter().map(|d| d.total_seconds).sum();

    Ok(HistoricalData {
        daily_totals,
        app_usage,
        category_usage,
        total_seconds,
    })
}
