use crate::app_scanner::{exec_stem, get_cached_installed_apps};
use crate::database::Database;
use crate::focus_mode::FocusManager;
use crate::limit_popup::EmergencyAccessManager;
use crate::notification_settings::NotificationManager;
use crate::popup_manager::{ActiveBlockContext, BlockReason, PopupManager, ShowPopupOutcome};
use crate::window_tracker::{get_active_window_info, matches_app_rule, ActiveWindowInfo};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tauri::AppHandle;
use tokio::sync::Mutex;
use tokio::time::interval;

mod blocking;
mod idle;

pub use blocking::BLOCK_POPUP_TITLE;
use blocking::{enforce_block_interrupt, is_self_app, quit_app_native};
use idle::get_idle_seconds;

/// Notification thresholds
const WARNING_THRESHOLD: f64 = 0.8; // 80% - send warning
const EXCEEDED_THRESHOLD: f64 = 1.0; // 100% - limit exceeded
const IDLE_THRESHOLD_SECONDS: u64 = 300; // 5 minutes

/// How often (in seconds) to re-check if an app is blocked by DB limits
const BLOCKED_CHECK_CACHE_SECONDS: i64 = 5;

/// Cooldown between desktop notifications for repeated block attempts on the same app
const BLOCK_NOTIFICATION_COOLDOWN_SECONDS: i64 = 60;

/// How often (in seconds) to flush session duration to DB
const SESSION_FLUSH_INTERVAL: u32 = 5;

/// Maximum number of failed writes to buffer before dropping oldest
const MAX_RETRY_BUFFER_SIZE: usize = 100;

/// Cached limit-block state per app: `(Option<(limit_minutes, used_seconds)>, checked_at_unix)`.
type BlockedCacheEntry = (Option<(i32, i64)>, i64);

/// Notification types to track what we've already sent
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum NotificationType {
    Warning,  // 80% threshold
    Exceeded, // 100% threshold
}

/// A pending DB operation that failed and needs retry
#[derive(Debug, Clone)]
#[allow(dead_code)]
enum PendingWrite {
    /// Update session duration: (session_id, end_time)
    UpdateSession { session_id: i64, end_time: i64 },
    /// Record a complete session atomically: (app_name, duration_seconds)
    RecordSession {
        app_name: String,
        duration_seconds: i64,
    },
}

pub struct UsageTracker {
    db: Arc<Mutex<Database>>,
    current_app: Arc<Mutex<Option<String>>>,
    current_window_info: Arc<Mutex<Option<ActiveWindowInfo>>>,
    current_session_id: Arc<Mutex<Option<i64>>>,
    session_start: Arc<Mutex<Option<i64>>>,
    /// Track which notifications have been sent for each app today
    /// Key: (app_name, notification_type), Value: true if sent
    sent_notifications: Arc<Mutex<HashMap<(String, NotificationType), bool>>>,
    /// The date we last reset notifications (to reset daily)
    last_reset_date: Arc<Mutex<String>>,
    /// Emergency access manager for temporary access grants
    emergency_access: Arc<EmergencyAccessManager>,
    /// Notification manager for DND/mute-aware notifications
    notification_manager: Option<Arc<NotificationManager>>,
    /// Tauri app handle for emitting events
    app_handle: Option<AppHandle>,
    /// Focus manager for focus-mode blocking rules
    focus_manager: Arc<FocusManager>,
    /// Counter for session flush interval (avoids unreliable modulo on timestamps)
    flush_counter: Arc<Mutex<u32>>,
    /// Buffer of failed DB writes to retry
    retry_buffer: Arc<Mutex<Vec<PendingWrite>>>,
    /// Track the last successfully written end_time to detect data gaps
    last_written_end_time: Arc<Mutex<Option<i64>>>,
    /// Cache for limit blocking checks: app_name (lowercase) -> cached block state
    cached_blocked: Arc<Mutex<HashMap<String, BlockedCacheEntry>>>,
    /// Cooldown timestamps for block notifications: app_name (lowercase) -> last_notified_ts
    last_block_notified: Arc<Mutex<HashMap<String, i64>>>,
    popup_manager: Arc<PopupManager>,
}

impl UsageTracker {
    pub fn new(
        db: Arc<Mutex<Database>>,
        emergency_access: Arc<EmergencyAccessManager>,
        focus_manager: Arc<FocusManager>,
        popup_manager: Arc<PopupManager>,
    ) -> Self {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        UsageTracker {
            db,
            current_app: Arc::new(Mutex::new(None)),
            current_window_info: Arc::new(Mutex::new(None)),
            current_session_id: Arc::new(Mutex::new(None)),
            session_start: Arc::new(Mutex::new(None)),
            sent_notifications: Arc::new(Mutex::new(HashMap::new())),
            last_reset_date: Arc::new(Mutex::new(today)),
            emergency_access,
            notification_manager: None,
            app_handle: None,
            focus_manager,
            flush_counter: Arc::new(Mutex::new(0)),
            retry_buffer: Arc::new(Mutex::new(Vec::new())),
            last_written_end_time: Arc::new(Mutex::new(None)),
            cached_blocked: Arc::new(Mutex::new(HashMap::new())),
            last_block_notified: Arc::new(Mutex::new(HashMap::new())),
            popup_manager,
        }
    }

    /// Reset runtime tracking state after destructive operations like wipe.
    pub async fn reset_state(&self) {
        *self.current_app.lock().await = None;
        *self.current_window_info.lock().await = None;
        *self.current_session_id.lock().await = None;
        *self.session_start.lock().await = None;
        *self.flush_counter.lock().await = 0;
        *self.last_written_end_time.lock().await = None;
        self.sent_notifications.lock().await.clear();
        self.retry_buffer.lock().await.clear();
        self.cached_blocked.lock().await.clear();
        self.last_block_notified.lock().await.clear();
    }

    #[cfg(test)]
    pub async fn set_test_state(
        &self,
        current_app: Option<String>,
        session_id: Option<i64>,
        session_start: Option<i64>,
    ) {
        *self.current_app.lock().await = current_app;
        *self.current_session_id.lock().await = session_id;
        *self.session_start.lock().await = session_start;
        *self.flush_counter.lock().await = 3;
        *self.last_written_end_time.lock().await = Some(12345);
        self.sent_notifications
            .lock()
            .await
            .insert(("test".to_string(), NotificationType::Warning), true);
        self.retry_buffer
            .lock()
            .await
            .push(PendingWrite::UpdateSession {
                session_id: 42,
                end_time: 9999,
            });
    }

    #[cfg(test)]
    pub async fn test_state_snapshot(
        &self,
    ) -> (Option<String>, Option<i64>, Option<i64>, usize, usize) {
        let app = self.current_app.lock().await.clone();
        let session = *self.current_session_id.lock().await;
        let start = *self.session_start.lock().await;
        let notifications_len = self.sent_notifications.lock().await.len();
        let retry_len = self.retry_buffer.lock().await.len();
        (app, session, start, notifications_len, retry_len)
    }

    /// Set the Tauri app handle for emitting events
    pub fn set_app_handle(&mut self, handle: AppHandle) {
        self.app_handle = Some(handle);
    }

    /// Set the notification manager for DND/mute-aware notifications
    pub fn set_notification_manager(&mut self, manager: Arc<NotificationManager>) {
        self.notification_manager = Some(manager);
    }

    /// Get a clone of the app handle
    pub fn app_handle_clone(&self) -> Option<AppHandle> {
        self.app_handle.clone()
    }

    /// Get the currently tracked app name (the active window)
    pub async fn current_app(&self) -> Option<String> {
        self.current_app.lock().await.clone()
    }

    /// Get full metadata of the currently tracked active window.
    pub async fn current_window_info(&self) -> Option<ActiveWindowInfo> {
        self.current_window_info.lock().await.clone()
    }

    /// Get a reference to the emergency access manager
    pub fn emergency_access(&self) -> &Arc<EmergencyAccessManager> {
        &self.emergency_access
    }

    /// Get a clone of the database Arc
    pub fn db_clone(&self) -> Arc<Mutex<Database>> {
        Arc::clone(&self.db)
    }

    pub async fn start_tracking(self: Arc<Self>) {
        // Clean up orphaned in-progress sessions from previous crashes
        // Sessions stuck in (duration_seconds=0, end_time=start_time) for > 15s are orphaned
        {
            let db = self.db.lock().await;
            let deleted = db
                .cleanup_orphaned_sessions((SESSION_FLUSH_INTERVAL as i64) * 3)
                .unwrap_or(0);
            if deleted > 0 {
                tracing::info!(count = deleted, "Cleaned up orphaned in-progress sessions");
            }
        }

        let mut ticker = interval(Duration::from_secs(1));
        let mut limit_check_counter: u32 = 0;

        // Startup diagnostic: test window detection once and log result
        match get_active_window_info() {
            Ok(Some(ref info)) => {
                tracing::info!(window = %info.app_name, raw = %info.raw_name, "Window tracking active - detected current window");
            }
            Ok(None) => {
                tracing::warn!("Window tracking started but no active window detected (desktop/lock screen, or detection may be broken)");
            }
            Err(ref e) => {
                tracing::error!(error = %e, "Window tracking failed on startup - app usage will NOT be recorded");
            }
        }

        loop {
            ticker.tick().await;

            // Retry any buffered failed writes first
            self.retry_pending_writes().await;

            // Track window every second
            if let Err(e) = self.track_window().await {
                tracing::error!(error = %e, "Error tracking window");
            }

            // Check limits every 10 seconds to reduce overhead
            limit_check_counter += 1;
            if limit_check_counter >= 10 {
                limit_check_counter = 0;
                if let Err(e) = self.check_limits_and_notify().await {
                    tracing::error!(error = %e, "Error checking limits");
                }
            }
        }
    }

    /// Finalize the current session (flush duration to DB).
    /// Call this on graceful shutdown to avoid losing the last session's data.
    pub async fn finalize_current_session(&self) {
        let current_session_id = self.current_session_id.lock().await;
        let session_start = self.session_start.lock().await;

        if let (Some(session_id), Some(_start)) = (*current_session_id, *session_start) {
            let now = chrono::Utc::now().timestamp();
            let db = self.db.lock().await;
            if let Err(e) = db.update_session_duration(session_id, now) {
                tracing::error!(
                    error = %e,
                    session_id = session_id,
                    "Failed to finalize session on shutdown"
                );
                // Buffer for retry on next startup (best effort)
                drop(db);
                drop(session_start);
                drop(current_session_id);
                self.buffer_failed_write(PendingWrite::UpdateSession {
                    session_id,
                    end_time: now,
                })
                .await;
            } else {
                tracing::info!(
                    session_id = session_id,
                    "Finalized current session on shutdown"
                );
            }
        }
    }

    /// Buffer a failed write for later retry
    async fn buffer_failed_write(&self, write: PendingWrite) {
        let mut buffer = self.retry_buffer.lock().await;
        if buffer.len() >= MAX_RETRY_BUFFER_SIZE {
            let dropped = buffer.remove(0);
            tracing::warn!(
                dropped = ?dropped,
                "Retry buffer full, dropping oldest pending write"
            );
        }
        tracing::debug!(write = ?write, "Buffering failed DB write for retry");
        buffer.push(write);
    }

    /// Retry all buffered failed writes
    async fn retry_pending_writes(&self) {
        let mut buffer = self.retry_buffer.lock().await;
        if buffer.is_empty() {
            return;
        }

        let writes: Vec<PendingWrite> = buffer.drain(..).collect();
        drop(buffer);

        // Phase 1: retry UpdateSession writes (need &Database)
        let db = self.db.lock().await;
        let mut remaining = Vec::new();

        for write in writes {
            match write {
                PendingWrite::UpdateSession {
                    session_id,
                    end_time,
                } => match db.update_session_duration(session_id, end_time) {
                    Ok(_) => {
                        tracing::info!(session_id = session_id, "Retried session update succeeded");
                    }
                    Err(e) => {
                        tracing::warn!(
                            error = %e,
                            session_id = session_id,
                            "Retry failed for session update"
                        );
                        remaining.push(PendingWrite::UpdateSession {
                            session_id,
                            end_time,
                        });
                    }
                },
                PendingWrite::RecordSession { .. } => {
                    remaining.push(write);
                }
            }
        }

        drop(db);

        // Phase 2: retry RecordSession writes (need &mut Database)
        if !remaining.is_empty() {
            let mut update_sessions = Vec::new();
            let mut db = self.db.lock().await;

            for write in remaining {
                match write {
                    PendingWrite::RecordSession {
                        app_name,
                        duration_seconds,
                    } => {
                        if let Err(e) = db.record_usage_atomic(&app_name, duration_seconds) {
                            tracing::warn!(
                                error = %e,
                                app = %app_name,
                                "Retry failed for atomic session record"
                            );
                            let mut buffer = self.retry_buffer.lock().await;
                            buffer.push(PendingWrite::RecordSession {
                                app_name,
                                duration_seconds,
                            });
                        } else {
                            tracing::info!(app = %app_name, "Retried atomic session record succeeded");
                        }
                    }
                    other => update_sessions.push(other),
                }
            }

            if !update_sessions.is_empty() {
                let mut buffer = self.retry_buffer.lock().await;
                buffer.extend(update_sessions);
            }
        }
    }

    async fn check_limit_block_for_window(
        &self,
        info: &ActiveWindowInfo,
        installed_apps: &[crate::app_scanner::InstalledApp],
    ) -> Option<(i32, i64)> {
        let cache_key = info.app_name.to_lowercase();
        let now = chrono::Utc::now().timestamp();

        {
            let cache = self.cached_blocked.lock().await;
            if let Some(&(cached_result, checked_at)) = cache.get(&cache_key) {
                if now - checked_at < BLOCKED_CHECK_CACHE_SECONDS {
                    return cached_result;
                }
            }
        }

        let db = self.db.lock().await;
        let mut result = db.get_blocking_limit_info(&info.app_name).ok().flatten();
        if result.is_none() && !info.raw_name.eq_ignore_ascii_case(&info.app_name) {
            result = db.get_blocking_limit_info(&info.raw_name).ok().flatten();
        }
        if result.is_none() {
            if let Ok(limits) = db.get_all_limit_records_with_usage() {
                for (limit, mut used_seconds) in limits {
                    if !limit.block_when_exceeded {
                        continue;
                    }
                    if !matches_app_rule(&limit.app_name, info, installed_apps) {
                        continue;
                    }
                    if !info.app_name.eq_ignore_ascii_case(&limit.app_name) {
                        used_seconds += db.get_usage_today(&info.app_name).unwrap_or(0);
                    }
                    let limit_seconds = (limit.daily_limit_minutes as i64) * 60;
                    if used_seconds >= limit_seconds {
                        result = Some((limit.daily_limit_minutes, used_seconds));
                        break;
                    }
                }
            }
        }
        drop(db);

        self.cached_blocked
            .lock()
            .await
            .insert(cache_key, (result, now));
        result
    }

    async fn track_window(&self) -> Result<(), String> {
        let mut window_info = get_active_window_info()?;

        tracing::trace!(
            has_window = window_info.is_some(),
            "track_window: raw window detection result"
        );

        let idle_seconds = get_idle_seconds();
        if idle_seconds >= IDLE_THRESHOLD_SECONDS {
            tracing::debug!(idle_seconds, "User idle, clearing active window");
            window_info = None;
        }

        let app_name = window_info.as_ref().map(|w| w.app_name.clone());

        let mut current_app = self.current_app.lock().await;
        let mut current_window_info = self.current_window_info.lock().await;
        let mut current_session_id = self.current_session_id.lock().await;
        let mut session_start = self.session_start.lock().await;

        let now = chrono::Utc::now().timestamp();

        // Check if the current window should be blocked
        if let Some(ref info) = window_info {
            if !is_self_app(&info.app_name)
                && !is_self_app(&info.raw_name)
                && info.pid != Some(std::process::id())
            {
                let installed_apps = get_cached_installed_apps();
                let focus_blocked = self
                    .focus_manager
                    .should_block_window(info, &installed_apps)
                    .await;
                let limit_block = self
                    .check_limit_block_for_window(info, &installed_apps)
                    .await;

                if focus_blocked || limit_block.is_some() {
                    if self
                        .emergency_access
                        .has_active_access(&info.app_name)
                        .await
                    {
                        tracing::debug!(app = %info.app_name, "App has emergency access, allowing");
                    } else if focus_blocked {
                        self.enforce_blocked_window(info, BlockReason::FocusMode, None)
                            .await;
                    } else if let Some(limit_info) = limit_block {
                        self.enforce_blocked_window(
                            info,
                            BlockReason::DailyLimit,
                            Some(limit_info),
                        )
                        .await;
                    }
                }
            }
        }

        *current_window_info = window_info;

        // Check if app changed
        if *current_app != app_name {
            if let (Some(session_id), Some(_)) = (*current_session_id, *session_start) {
                if let Err(e) = self.write_session_duration(session_id, now).await {
                    tracing::error!(error = %e, session_id, "Failed to end session");
                }
            }

            *self.flush_counter.lock().await = 0;

            if let Some(ref app) = app_name {
                if !is_self_app(app) {
                    let db = self.db.lock().await;
                    match db.get_or_create_app(app, None) {
                        Ok(app_id) => match db.start_session(app_id, now) {
                            Ok(session_id) => {
                                tracing::info!(app = %app, session_id, "Started tracking app");
                                *current_session_id = Some(session_id);
                                *session_start = Some(now);
                            }
                            Err(e) => {
                                tracing::error!(error = %e, app = %app, "Failed to start session");
                                *current_session_id = None;
                                *session_start = None;
                            }
                        },
                        Err(e) => {
                            tracing::error!(error = %e, app = %app, "Failed to get/create app");
                            *current_session_id = None;
                            *session_start = None;
                        }
                    }
                } else {
                    *current_session_id = None;
                    *session_start = None;
                }
            } else {
                *current_session_id = None;
                *session_start = None;
            }

            *current_app = app_name;
        } else if let Some(session_id) = *current_session_id {
            let mut counter = self.flush_counter.lock().await;
            *counter += 1;
            if *counter >= SESSION_FLUSH_INTERVAL {
                *counter = 0;
                if let Err(e) = self.write_session_duration(session_id, now).await {
                    tracing::error!(error = %e, session_id, "Failed to update session duration");
                }
            }
        }

        Ok(())
    }

    /// Write session duration to DB with retry buffering on failure
    async fn write_session_duration(&self, session_id: i64, end_time: i64) -> Result<(), String> {
        let db = self.db.lock().await;
        match db.update_session_duration(session_id, end_time) {
            Ok(()) => {
                *self.last_written_end_time.lock().await = Some(end_time);
                Ok(())
            }
            Err(e) => {
                let err_msg = format!("Failed to update session: {}", e);
                drop(db);
                self.buffer_failed_write(PendingWrite::UpdateSession {
                    session_id,
                    end_time,
                })
                .await;
                Err(err_msg)
            }
        }
    }

    async fn check_limits_and_notify(&self) -> Result<(), String> {
        self.reset_notifications_if_new_day().await;

        let db = self.db.lock().await;
        let limit_statuses = db
            .get_all_limit_status()
            .map_err(|e| format!("Failed to get limit status: {}", e))?;
        drop(db);

        for (app_name, limit_minutes, used_seconds, _block_when_exceeded) in limit_statuses {
            let limit_seconds = (limit_minutes as i64) * 60;
            if limit_seconds == 0 {
                continue;
            }

            let usage_ratio = used_seconds as f64 / limit_seconds as f64;

            if usage_ratio >= EXCEEDED_THRESHOLD {
                self.send_notification_if_not_sent(
                    &app_name,
                    NotificationType::Exceeded,
                    &format!("Time limit exceeded for {}", app_name),
                    &format!(
                        "{} has exceeded its daily limit of {} minutes.",
                        app_name, limit_minutes
                    ),
                )
                .await;
            } else if usage_ratio >= WARNING_THRESHOLD {
                let remaining_minutes = ((limit_seconds - used_seconds) / 60).max(1);
                self.send_notification_if_not_sent(
                    &app_name,
                    NotificationType::Warning,
                    &format!("{} - {} min remaining", app_name, remaining_minutes),
                    &format!("You've used 80% of your daily limit for {}.", app_name),
                )
                .await;
            }
        }

        Ok(())
    }

    async fn reset_notifications_if_new_day(&self) {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let mut last_reset = self.last_reset_date.lock().await;

        if *last_reset != today {
            let mut notifications = self.sent_notifications.lock().await;
            notifications.clear();
            *last_reset = today;
            tracing::info!("Reset notification tracking for new day");
        }
    }

    async fn send_notification_if_not_sent(
        &self,
        app_name: &str,
        notification_type: NotificationType,
        title: &str,
        body: &str,
    ) {
        let key = (app_name.to_string(), notification_type);

        let mut notifications = self.sent_notifications.lock().await;

        if notifications.contains_key(&key) {
            return;
        }

        if self.send_system_notification(title, body).await {
            notifications.insert(key, true);
            tracing::info!(
                notification_type = ?notification_type,
                app = %app_name,
                "Sent notification"
            );
        }
    }

    /// Send a notification, respecting NotificationManager DND/mute settings if available
    async fn send_system_notification(&self, title: &str, body: &str) -> bool {
        if let Some(ref manager) = self.notification_manager {
            match manager.send_notification(title, body, "normal").await {
                Ok(()) => true,
                Err(e) => {
                    tracing::debug!(error = %e, "Notification suppressed or failed");
                    false
                }
            }
        } else {
            crate::notifications::send_notification(title, body)
        }
    }

    /// Enforce blocking immediately: minimize/defocus blocked window, show or update the
    /// block popup with full context, and send at most one notification per cooldown period.
    async fn enforce_blocked_window(
        &self,
        info: &ActiveWindowInfo,
        reason: BlockReason,
        limit_info: Option<(i32, i64)>,
    ) {
        enforce_block_interrupt(info, self.app_handle.as_ref());

        let (focus_remaining_seconds, schedule_name) = if reason == BlockReason::FocusMode {
            self.focus_manager.active_block_meta().await
        } else {
            (None, None)
        };

        let ctx = ActiveBlockContext {
            app_name: info.app_name.clone(),
            reason: reason.clone(),
            pid: info.pid,
            window_id: info.window_id.clone(),
            process_name: info.process_name.clone(),
            used_seconds: limit_info.map(|(_, u)| u).unwrap_or(0),
            limit_minutes: limit_info.map(|(l, _)| l),
            focus_remaining_seconds,
            schedule_name,
        };

        if let Some(ref handle) = self.app_handle {
            if self.popup_manager.show_popup(handle, ctx).await == ShowPopupOutcome::Created {
                enforce_block_interrupt(info, Some(handle));
            }
        }

        // Rate-limit desktop notifications so we don't spam every second
        let now = chrono::Utc::now().timestamp();
        let key = info.app_name.to_lowercase();
        let should_notify = {
            let mut map = self.last_block_notified.lock().await;
            let last = map.get(&key).copied().unwrap_or(0);
            if now - last >= BLOCK_NOTIFICATION_COOLDOWN_SECONDS {
                map.insert(key, now);
                true
            } else {
                false
            }
        };

        if should_notify {
            let (title, body) = match reason {
                BlockReason::FocusMode => (
                    format!("{} blocked by Focus Mode", info.app_name),
                    "Stay in flow. This app is restricted during your focus session.".to_string(),
                ),
                BlockReason::DailyLimit => (
                    format!("{} limit reached", info.app_name),
                    format!("Daily time limit exceeded for {}.", info.app_name),
                ),
            };
            let _ = self.send_system_notification(&title, &body).await;
        }
    }

    /// Remove a specific app from the blocked-app cache so the tracker
    /// re-queries the DB on the next tick instead of using stale data.
    pub async fn invalidate_blocked_cache(&self, app_name: &str) {
        self.cached_blocked
            .lock()
            .await
            .remove(&app_name.to_lowercase());
    }

    /// Clear all cached blocked-app entries (e.g. after bulk or canonical limit changes).
    pub async fn clear_blocked_cache(&self) {
        self.cached_blocked.lock().await.clear();
    }

    /// Quit an app cleanly using active window metadata and installed app paths.
    pub fn quit_app(
        &self,
        app_name: &str,
        pid: Option<u32>,
        window_id: Option<&str>,
        process_name: Option<&str>,
    ) {
        if app_name.is_empty() || app_name.len() > 256 || is_self_app(app_name) {
            tracing::warn!(app = %app_name, "Refusing to quit app with invalid or self name");
            return;
        }

        let installed = get_cached_installed_apps();
        let installed_exec_stem = installed
            .iter()
            .find(|a| {
                a.name.eq_ignore_ascii_case(app_name)
                    || a.tracked_name
                        .as_deref()
                        .is_some_and(|t| t.eq_ignore_ascii_case(app_name))
            })
            .and_then(|a| a.exec.as_deref())
            .and_then(exec_stem);

        let _ = quit_app_native(
            app_name,
            pid,
            window_id,
            process_name,
            installed_exec_stem.as_deref(),
        );
    }

    /// Block/close an app (backwards-compatible wrapper around `quit_app`).
    #[allow(dead_code)]
    pub fn block_app(&self, app_name: &str) {
        self.quit_app(app_name, None, None, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_limit_block_matches_aliased_app_usage() {
        let db = Arc::new(Mutex::new(Database::new_in_memory().expect("in-memory db")));
        {
            let mut db_guard = db.lock().await;
            db_guard
                .set_limit_with_block("Calculator", 1, true)
                .expect("set limit");
            db_guard
                .record_usage_atomic("Omacalc", 120)
                .expect("record usage");
        }

        let tracker = UsageTracker::new(
            db,
            Arc::new(EmergencyAccessManager::new()),
            Arc::new(FocusManager::new()),
            Arc::new(PopupManager::new()),
        );

        let info = ActiveWindowInfo {
            app_name: "Omacalc".to_string(),
            raw_name: "omacalc".to_string(),
            title: "Calculator".to_string(),
            process_name: Some("omacalc".to_string()),
            process_path: None,
            pid: Some(300),
            window_id: None,
        };
        let installed = vec![crate::app_scanner::InstalledApp {
            name: "Calculator".to_string(),
            exec: Some("omacalc".to_string()),
            icon: None,
            desktop_file: "omacalc.desktop".to_string(),
            categories: vec!["Utility".to_string()],
            tracked_name: Some("Calculator".to_string()),
        }];

        let blocked = tracker
            .check_limit_block_for_window(&info, &installed)
            .await;
        assert_eq!(blocked, Some((1, 120)));
    }
}
