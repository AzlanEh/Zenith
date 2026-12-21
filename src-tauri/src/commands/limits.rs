use super::CmdResult;
use crate::app_scanner::{get_cached_installed_apps, InstalledApp};
use crate::database::{self, AppLimit, AppLimitStatus};
use crate::error::WellbeingError;
use crate::popup_manager::ActiveBlockContext;
use crate::window_tracker::canonical_app_name;
use crate::AppState;
use tauri::State;

async fn invalidate_all_tracker_caches(state: &State<'_, AppState>) {
    {
        let tracker = state.tracker.lock().await;
        tracker.clear_blocked_cache().await;
    }
    {
        let bg_tracker = state.background_tracker.lock().await;
        if let Some(ref tracker) = *bg_tracker {
            tracker.clear_blocked_cache().await;
        }
    }
}

fn resolve_limit_app_name(app_name: &str) -> String {
    let installed = get_cached_installed_apps();
    let exec_hint = installed
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(app_name))
        .and_then(|a| a.exec.as_deref());
    canonical_app_name(app_name, exec_hint).unwrap_or_else(|| app_name.to_string())
}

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
    let resolved_name = resolve_limit_app_name(&app_name);
    {
        let db = state.db.lock().await;
        let block = block_when_exceeded.unwrap_or(false);
        db.set_limit_with_block(&resolved_name, minutes, block)?;
    }
    invalidate_all_tracker_caches(&state).await;
    Ok(())
}

#[tauri::command]
pub async fn get_app_limits(state: State<'_, AppState>) -> CmdResult<Vec<AppLimit>> {
    let db = state.db.lock().await;
    Ok(db.get_all_limits()?)
}

fn is_aliased_usage_for_limit(
    usage_app_name: &str,
    limit_app_name: &str,
    installed: &[InstalledApp],
) -> bool {
    if usage_app_name.eq_ignore_ascii_case(limit_app_name) {
        return false;
    }

    let limit_canonical = canonical_app_name(limit_app_name, None);
    let usage_canonical = canonical_app_name(usage_app_name, None);

    if let (Some(limit_c), Some(usage_c)) = (limit_canonical.as_deref(), usage_canonical.as_deref())
    {
        if limit_c.eq_ignore_ascii_case(usage_c) {
            return true;
        }
    }

    installed.iter().any(|app| {
        let app_canonical = canonical_app_name(&app.name, app.exec.as_deref());
        let matches_limit = app.name.eq_ignore_ascii_case(limit_app_name)
            || app
                .tracked_name
                .as_deref()
                .is_some_and(|t| t.eq_ignore_ascii_case(limit_app_name))
            || app_canonical
                .as_deref()
                .is_some_and(|c| c.eq_ignore_ascii_case(limit_app_name));

        if !matches_limit {
            return false;
        }

        app.name.eq_ignore_ascii_case(usage_app_name)
            || app
                .tracked_name
                .as_deref()
                .is_some_and(|t| t.eq_ignore_ascii_case(usage_app_name))
            || usage_canonical.as_deref().is_some_and(|uc| {
                app.name.eq_ignore_ascii_case(uc)
                    || app
                        .tracked_name
                        .as_deref()
                        .is_some_and(|t| t.eq_ignore_ascii_case(uc))
                    || app_canonical
                        .as_deref()
                        .is_some_and(|ac| ac.eq_ignore_ascii_case(uc))
            })
    })
}

#[tauri::command]
pub async fn get_app_limits_status(state: State<'_, AppState>) -> CmdResult<Vec<AppLimitStatus>> {
    let (records, daily_usage) = {
        let db = state.db.lock().await;
        (
            db.get_all_limit_records_with_usage()?,
            db.get_daily_usage()?,
        )
    };
    let installed = get_cached_installed_apps();

    let mut statuses = Vec::with_capacity(records.len());
    for (limit, base_used) in records {
        let aliased_used: i64 = daily_usage
            .iter()
            .filter(|u| is_aliased_usage_for_limit(&u.app_name, &limit.app_name, &installed))
            .map(|u| u.duration_seconds)
            .sum();
        let used_seconds = base_used + aliased_used;
        let limit_seconds = (limit.daily_limit_minutes as i64) * 60;
        let emergency_remaining_seconds = state
            .emergency_access
            .get_remaining_time(&limit.app_name)
            .await;
        statuses.push(AppLimitStatus {
            id: limit.id,
            app_id: limit.app_id,
            app_name: limit.app_name,
            daily_limit_minutes: limit.daily_limit_minutes,
            block_when_exceeded: limit.block_when_exceeded,
            used_seconds,
            is_exceeded: limit_seconds > 0 && used_seconds >= limit_seconds,
            emergency_remaining_seconds,
        });
    }
    Ok(statuses)
}

#[tauri::command]
pub async fn remove_app_limit(state: State<'_, AppState>, app_name: String) -> CmdResult<()> {
    if !is_valid_app_name(&app_name) {
        return Err(WellbeingError::InvalidAppName(app_name));
    }
    let resolved_name = resolve_limit_app_name(&app_name);
    {
        let db = state.db.lock().await;
        db.remove_limit(&app_name)?;
        if resolved_name != app_name {
            db.remove_limit(&resolved_name)?;
        }
    }
    invalidate_all_tracker_caches(&state).await;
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

/// Validates an app name to prevent command injection.
/// Allows alphanumeric characters, spaces, hyphens, underscores, dots, `+`, and parentheses.
pub fn is_valid_app_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 256
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | '+' | '(' | ')'))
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
    let bg_current = {
        let bg = state.background_tracker.lock().await;
        if let Some(ref tracker) = *bg {
            tracker.current_app().await
        } else {
            None
        }
    };
    let current_app = match bg_current {
        Some(app) => Some(app),
        None => state.tracker.lock().await.current_app().await,
    };

    let apps = {
        let db = state.db.lock().await;
        db.get_blocked_apps()?
    };

    let mut result = Vec::new();
    for app in apps {
        if let Some(ref current) = current_app {
            if app.eq_ignore_ascii_case(current)
                && !state.emergency_access.has_active_access(&app).await
            {
                result.push(app);
            }
        }
    }
    Ok(result)
}

#[tauri::command]
pub async fn get_active_block_context(
    state: State<'_, AppState>,
) -> CmdResult<Option<ActiveBlockContext>> {
    Ok(state.popup_manager.get_active_context().await)
}

// Emergency access commands for block popup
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

    invalidate_all_tracker_caches(&state).await;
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

    let ctx = state.popup_manager.get_active_context().await;
    let (mut pid, mut window_id, mut process_name) = match ctx {
        Some(c) if c.app_name.eq_ignore_ascii_case(&app_name) => {
            (c.pid, c.window_id, c.process_name)
        }
        _ => (None, None, None),
    };

    if pid.is_none() && process_name.is_none() {
        let bg = state.background_tracker.lock().await;
        if let Some(ref tracker) = *bg {
            if let Some(info) = tracker.current_window_info().await {
                if info.app_name.eq_ignore_ascii_case(&app_name)
                    || info.raw_name.eq_ignore_ascii_case(&app_name)
                {
                    pid = info.pid;
                    window_id = info.window_id;
                    process_name = info.process_name;
                }
            }
        }
    }

    let tracker_arc = {
        let bg = state.background_tracker.lock().await;
        bg.as_ref().cloned()
    };

    let app_name_owned = app_name.clone();
    if let Some(tracker) = tracker_arc {
        let _ = tauri::async_runtime::spawn_blocking(move || {
            tracker.quit_app(
                &app_name_owned,
                pid,
                window_id.as_deref(),
                process_name.as_deref(),
            );
        })
        .await;
    } else {
        let tracker = state.tracker.lock().await;
        tracker.quit_app(
            &app_name,
            pid,
            window_id.as_deref(),
            process_name.as_deref(),
        );
    }

    state.popup_manager.close_popup(&app_handle).await;
    Ok(())
}
