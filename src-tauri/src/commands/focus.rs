use super::CmdResult;
use crate::break_reminder::BreakSettings;
use crate::commands::limits::is_valid_app_name;
use crate::database;
use crate::error::WellbeingError;
use crate::focus_mode::{FocusSession, FocusSettings};
use crate::notification_settings::NotificationSettings;
use crate::popup_manager::BlockReason;
use crate::AppState;
use tauri::{Emitter, State};

#[tauri::command]
pub async fn get_break_settings(state: State<'_, AppState>) -> CmdResult<BreakSettings> {
    Ok(state.break_reminder.get_settings().await)
}

#[tauri::command]
pub async fn set_break_settings(
    state: State<'_, AppState>,
    settings: BreakSettings,
) -> CmdResult<()> {
    state.break_reminder.update_settings(settings).await;
    Ok(())
}

#[tauri::command]
pub async fn get_break_status(state: State<'_, AppState>) -> CmdResult<BreakStatus> {
    let settings = state.break_reminder.get_settings().await;
    let minutes_worked = state.break_reminder.get_minutes_worked().await;
    let is_on_break = state.break_reminder.is_on_break();

    Ok(BreakStatus {
        enabled: settings.enabled,
        minutes_worked,
        work_minutes: settings.work_minutes,
        is_on_break,
    })
}

#[tauri::command]
pub async fn start_break(state: State<'_, AppState>) -> CmdResult<()> {
    state.break_reminder.start_break().await;
    Ok(())
}

#[tauri::command]
pub async fn end_break(state: State<'_, AppState>) -> CmdResult<()> {
    state.break_reminder.end_break().await;
    Ok(())
}

#[tauri::command]
pub async fn reset_break_timer(state: State<'_, AppState>) -> CmdResult<()> {
    state.break_reminder.reset_timer().await;
    Ok(())
}

// Notification settings commands
#[tauri::command]
pub async fn get_notification_settings(
    state: State<'_, AppState>,
) -> CmdResult<NotificationSettings> {
    Ok(state.notification_manager.get_settings().await)
}

#[tauri::command]
pub async fn set_notification_settings(
    state: State<'_, AppState>,
    settings: NotificationSettings,
) -> CmdResult<()> {
    state.notification_manager.update_settings(settings).await;
    Ok(())
}

#[tauri::command]
pub async fn mute_notifications(state: State<'_, AppState>) -> CmdResult<()> {
    state.notification_manager.mute();
    Ok(())
}

#[tauri::command]
pub async fn unmute_notifications(state: State<'_, AppState>) -> CmdResult<()> {
    state.notification_manager.unmute();
    Ok(())
}

#[tauri::command]
pub async fn is_notifications_muted(state: State<'_, AppState>) -> CmdResult<bool> {
    Ok(state.notification_manager.is_muted())
}

// Focus mode commands
#[tauri::command]
pub async fn get_focus_settings(state: State<'_, AppState>) -> CmdResult<FocusSettings> {
    Ok(state.focus_manager.get_settings().await)
}

#[tauri::command]
pub async fn set_focus_settings(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    settings: FocusSettings,
) -> CmdResult<()> {
    state.focus_manager.update_settings(settings).await?;
    let session = state.focus_manager.get_session().await;
    let _ = app.emit("focus-session-changed", &session);
    Ok(())
}

#[tauri::command]
pub async fn get_focus_session(state: State<'_, AppState>) -> CmdResult<FocusSession> {
    Ok(state.focus_manager.get_session().await)
}

#[tauri::command]
pub async fn start_focus_session(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    duration_minutes: Option<u32>,
    blocked_apps: Option<Vec<String>>,
) -> CmdResult<FocusSession> {
    let session = state
        .focus_manager
        .start_session(duration_minutes, blocked_apps)
        .await;
    let _ = app.emit("focus-session-changed", &session);
    Ok(session)
}

#[tauri::command]
pub async fn stop_focus_session(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> CmdResult<FocusSession> {
    let session = state.focus_manager.stop_session().await;
    if let Some(ctx) = state.popup_manager.get_active_context().await {
        if ctx.reason == BlockReason::FocusMode {
            state.popup_manager.close_popup(&app).await;
        }
    }
    let _ = app.emit("focus-session-changed", &session);
    Ok(session)
}

#[tauri::command]
pub async fn extend_focus_session(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    additional_minutes: u32,
) -> CmdResult<Option<FocusSession>> {
    let session = state.focus_manager.extend_session(additional_minutes).await;
    if let Some(ref session) = session {
        let _ = app.emit("focus-session-changed", session);
    }
    Ok(session)
}

#[tauri::command]
pub async fn is_focus_mode_active(state: State<'_, AppState>) -> CmdResult<bool> {
    Ok(state.focus_manager.is_active())
}

#[tauri::command]
pub async fn should_block_app_focus(
    state: State<'_, AppState>,
    app_name: String,
) -> CmdResult<bool> {
    Ok(state.focus_manager.should_block_app(&app_name).await)
}

#[tauri::command]
pub async fn add_focus_blocked_app(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    app_name: String,
) -> CmdResult<()> {
    if !is_valid_app_name(&app_name) {
        return Err(WellbeingError::InvalidAppName(app_name));
    }
    state.focus_manager.add_blocked_app(app_name).await;
    let session = state.focus_manager.get_session().await;
    let _ = app.emit("focus-session-changed", &session);
    Ok(())
}

#[tauri::command]
pub async fn remove_focus_blocked_app(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    app_name: String,
) -> CmdResult<()> {
    if !is_valid_app_name(&app_name) {
        return Err(WellbeingError::InvalidAppName(app_name));
    }
    state.focus_manager.remove_blocked_app(&app_name).await;
    let session = state.focus_manager.get_session().await;
    let _ = app.emit("focus-session-changed", &session);
    Ok(())
}

#[tauri::command]
pub async fn save_focus_note(
    state: State<'_, AppState>,
    content: String,
    duration_minutes: i32,
) -> CmdResult<i64> {
    let db = state.db.lock().await;
    let now = chrono::Utc::now().timestamp();
    db.save_focus_note(now, &content, duration_minutes)
        .map_err(Into::into)
}

#[tauri::command]
pub async fn get_focus_notes(state: State<'_, AppState>) -> CmdResult<Vec<database::FocusNote>> {
    let db = state.db.lock().await;
    db.get_focus_notes().map_err(Into::into)
}

#[derive(serde::Serialize)]
pub struct BreakStatus {
    enabled: bool,
    minutes_worked: u32,
    work_minutes: u32,
    is_on_break: bool,
}
