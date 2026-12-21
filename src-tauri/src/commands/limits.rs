use super::CmdResult;
use crate::database::{self, AppLimit};
use crate::error::WellbeingError;
use crate::AppState;
use tauri::State;

#[tauri::command]
pub async fn set_app_limit(
    state: State<'_, AppState>,
    app_name: String,
    minutes: i32,
    block_when_exceeded: Option<bool>,
) -> CmdResult<()> {
    if !is_valid_app_name(&app_name) {
        return Err(WellbeingError::InvalidAppName(app_name));
    }
    if !(1..=1440).contains(&minutes) {
        return Err(WellbeingError::Other(
            "Daily limit must be between 1 and 1440 minutes".to_string(),
        ));
    }
    let db = state.db.lock().await;
    let block = block_when_exceeded.unwrap_or(false);
    db.set_limit_with_block(&app_name, minutes, block)?;
    Ok(())
}

#[tauri::command]
pub async fn get_app_limits(state: State<'_, AppState>) -> CmdResult<Vec<AppLimit>> {
    let db = state.db.lock().await;
    Ok(db.get_all_limits()?)
}

#[tauri::command]
pub async fn remove_app_limit(state: State<'_, AppState>, app_name: String) -> CmdResult<()> {
    if !is_valid_app_name(&app_name) {
        return Err(WellbeingError::InvalidAppName(app_name));
    }
    let db = state.db.lock().await;
    db.remove_limit(&app_name)?;
    Ok(())
}

#[tauri::command]
pub async fn get_all_apps(state: State<'_, AppState>) -> CmdResult<Vec<database::App>> {
    let db = state.db.lock().await;
    Ok(db.get_all_apps()?)
}

#[tauri::command]
pub async fn set_app_category(
    state: State<'_, AppState>,
    app_name: String,
    category: String,
) -> CmdResult<()> {
    if category.trim().is_empty() {
        return Err(WellbeingError::Other(
            "Category cannot be empty".to_string(),
        ));
    }
    if category.len() > 100 {
        return Err(WellbeingError::Other(
            "Category name too long (max 100 characters)".to_string(),
        ));
    }
    let db = state.db.lock().await;
    db.set_app_category(&app_name, &category)?;
    Ok(())
}

/// Validates an app name to prevent command injection
/// Only allows alphanumeric characters, spaces, hyphens, underscores, and dots
pub fn is_valid_app_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 256
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' || c == '.')
}

#[tauri::command]
pub async fn check_app_blocked(state: State<'_, AppState>, app_name: String) -> CmdResult<bool> {
    if !is_valid_app_name(&app_name) {
        return Err(WellbeingError::InvalidAppName(app_name));
    }
    let db = state.db.lock().await;
    Ok(db.is_app_blocked(&app_name)?)
}

#[tauri::command]
pub async fn get_blocked_apps(state: State<'_, AppState>) -> CmdResult<Vec<String>> {
    let current_app = state.tracker.lock().await.current_app().await;
    let apps = {
        let db = state.db.lock().await;
        db.get_blocked_apps()?
    };
    // Only return the blocked app if it matches the currently active window.
    // This prevents the popup from reappearing after the app has been closed.
    // Also filter out apps with active emergency access.
    let mut result = Vec::new();
    for app in apps {
        if let Some(ref current) = current_app {
            if app == *current && !state.emergency_access.has_active_access(&app).await {
                result.push(app);
            }
        }
    }
    Ok(result)
}

// Emergency access commands for limit popup
#[tauri::command]
pub async fn grant_emergency_access(
    app_handle: tauri::AppHandle,
    state: State<'_, AppState>,
    app_name: String,
) -> CmdResult<i64> {
    if !is_valid_app_name(&app_name) {
        return Err(WellbeingError::InvalidAppName(app_name));
    }
    let focus_settings = state.focus_manager.get_settings().await;
    let duration_minutes = match focus_settings.emergency_access_minutes {
        15 => 15,
        20 => 20,
        _ => 10,
    } as i64;
    let duration_seconds = duration_minutes * 60;
    let expiry = state
        .emergency_access
        .grant_access(&app_name, duration_seconds)
        .await;

    // Invalidate the tracker's cached_blocked so it doesn't immediately re-trigger
    {
        let tracker = state.tracker.lock().await;
        tracker.invalidate_blocked_cache(&app_name).await;
    }
    {
        let bg_tracker = state.background_tracker.lock().await;
        if let Some(ref tracker) = *bg_tracker {
            tracker.invalidate_blocked_cache(&app_name).await;
        }
    }
    // Close the popup window
    state.popup_manager.close_popup(&app_handle).await;
    Ok(expiry)
}

#[tauri::command]
pub async fn get_emergency_access_remaining(
    state: State<'_, AppState>,
    app_name: String,
) -> CmdResult<i64> {
    if !is_valid_app_name(&app_name) {
        return Err(WellbeingError::InvalidAppName(app_name));
    }
    Ok(state.emergency_access.get_remaining_time(&app_name).await)
}

#[tauri::command]
pub async fn has_emergency_access(state: State<'_, AppState>, app_name: String) -> CmdResult<bool> {
    if !is_valid_app_name(&app_name) {
        return Err(WellbeingError::InvalidAppName(app_name));
    }
    Ok(state.emergency_access.has_active_access(&app_name).await)
}

#[tauri::command]
pub async fn quit_blocked_app(
    app_handle: tauri::AppHandle,
    state: State<'_, AppState>,
    app_name: String,
) -> CmdResult<()> {
    if !is_valid_app_name(&app_name) {
        return Err(WellbeingError::InvalidAppName(app_name));
    }

    let tracker = state.tracker.lock().await;
    tracker.block_app(&app_name);
    drop(tracker);

    // Close the popup window
    state.popup_manager.close_popup(&app_handle).await;

    Ok(())
}
