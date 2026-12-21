mod app_scanner;
mod autostart;
mod break_reminder;
mod commands;
mod database;
mod error;
mod focus_mode;
mod goals;
mod limit_popup;
mod migrations;
mod notification_settings;
mod notifications;
mod popup_manager;
mod settings_store;
mod tracker;
mod tray;
mod window_tracker;

use break_reminder::BreakReminder;
use database::Database;
use focus_mode::FocusManager;
use fs2::FileExt;
use goals::GoalsState;
use limit_popup::EmergencyAccessManager;
use notification_settings::NotificationManager;
use popup_manager::PopupManager;
use std::sync::Arc;
use tauri::{Emitter, Manager};
use tokio::sync::Mutex;
use tracker::UsageTracker;

use crate::commands::system::DEFAULT_RETENTION_DAYS;

pub struct AppState {
    pub db: Arc<Mutex<Database>>,
    pub break_reminder: Arc<BreakReminder>,
    pub notification_manager: Arc<NotificationManager>,
    pub focus_manager: Arc<FocusManager>,
    pub goals_state: Arc<Mutex<GoalsState>>,
    pub emergency_access: Arc<EmergencyAccessManager>,
    pub popup_manager: Arc<PopupManager>,
    pub tracker: Arc<Mutex<UsageTracker>>,
    /// The background tracker instance, used for graceful shutdown
    pub background_tracker: Arc<Mutex<Option<Arc<UsageTracker>>>>,
}

fn try_acquire_tracking_lock(parent: &std::path::Path) -> Option<std::fs::File> {
    let lock_path = parent.join("zenith.lock");
    match std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
    {
        Ok(lock_file) => {
            if lock_file.try_lock_exclusive().is_ok() {
                Some(lock_file)
            } else {
                None
            }
        }
        Err(e) => {
            tracing::warn!(error = %e, path = %lock_path.display(), "Failed to open tracking lock file");
            None
        }
    }
}

/// Run the app in headless background mode (no GUI window)
/// This is used by the autostart service to track usage silently
pub fn run_background() {
    // Initialize tracing subscriber for background mode
    init_tracing();

    tracing::info!("Starting Zenith in background mode...");

    let db_path = dirs::data_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("zenith")
        .join("zenith.db");

    if let Some(parent) = db_path.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            tracing::error!(error = %e, path = %parent.display(), "Failed to create data directory");
            return;
        }

        // Single-instance file lock check for background processes
        if let Some(lock_file) = try_acquire_tracking_lock(parent) {
            // Keep lock_file alive for the lifetime of run_background
            std::mem::forget(lock_file);
        } else {
            tracing::warn!(
                "Another Zenith process is already running. Exiting duplicate background process."
            );
            return;
        }
    }

    let db = match Database::new(db_path) {
        Ok(db) => db,
        Err(e) => {
            tracing::error!(error = %e, "Failed to initialize database");
            return;
        }
    };
    let db = Arc::new(Mutex::new(db));

    // Create emergency access manager (limited functionality in background mode)
    let emergency_access = Arc::new(EmergencyAccessManager::new());
    let focus_manager = Arc::new(FocusManager::new());

    // Create tokio runtime for async operations
    let rt = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt,
        Err(e) => {
            tracing::error!(error = %e, "Failed to create tokio runtime");
            return;
        }
    };

    rt.block_on(async {
        let popup_manager = Arc::new(PopupManager::new());
        let tracker = Arc::new(UsageTracker::new(
            db,
            emergency_access,
            focus_manager,
            popup_manager,
        ));
        let tracker_for_shutdown = Arc::clone(&tracker);

        tracing::info!("Background tracker started. Press Ctrl+C to stop.");

        // Set up graceful shutdown on SIGTERM/SIGINT
        let shutdown_signal = async {
            #[cfg(unix)]
            {
                use tokio::signal::unix::{signal, SignalKind};
                let mut sigterm = match signal(SignalKind::terminate()) {
                    Ok(sig) => sig,
                    Err(e) => {
                        tracing::error!(error = %e, "Failed to register SIGTERM handler");
                        return;
                    }
                };
                let mut sigint = match signal(SignalKind::interrupt()) {
                    Ok(sig) => sig,
                    Err(e) => {
                        tracing::error!(error = %e, "Failed to register SIGINT handler");
                        return;
                    }
                };
                tokio::select! {
                    _ = sigterm.recv() => tracing::info!("Received SIGTERM"),
                    _ = sigint.recv() => tracing::info!("Received SIGINT"),
                }
            }
            #[cfg(not(unix))]
            {
                if let Err(e) = tokio::signal::ctrl_c().await {
                    tracing::error!(error = %e, "Failed to register Ctrl+C handler");
                    return;
                }
                tracing::info!("Received Ctrl+C");
            }
        };

        tokio::select! {
            _ = tracker.start_tracking() => {
                // start_tracking runs forever, this branch is unreachable
            }
            _ = shutdown_signal => {
                tracing::info!("Shutting down, finalizing current session...");
                tracker_for_shutdown.finalize_current_session().await;
                tracing::info!("Session finalized. Goodbye.");
            }
        }
    });
}

/// Initialize the tracing subscriber for the application
fn init_tracing() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive(tracing::Level::INFO.into()),
        )
        .init();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    run_with_options(false);
}

pub fn run_with_options(start_hidden: bool) {
    // Initialize tracing for structured logging
    init_tracing();

    let db_path = dirs::data_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("zenith")
        .join("zenith.db");

    let lock_dir = db_path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from("."));

    if let Err(e) = std::fs::create_dir_all(&lock_dir) {
        tracing::error!(error = %e, path = %lock_dir.display(), "Failed to create data directory");
        return;
    }

    let db = match Database::new(db_path) {
        Ok(db) => db,
        Err(e) => {
            tracing::error!(error = %e, "Failed to initialize database");
            return;
        }
    };
    let db = Arc::new(Mutex::new(db));

    // Create break reminder
    let break_reminder = Arc::new(BreakReminder::new());

    // Create notification manager
    let notification_manager = Arc::new(NotificationManager::new());

    // Create focus manager
    let focus_manager = Arc::new(FocusManager::new());

    // Create goals state
    let goals_state = Arc::new(Mutex::new(GoalsState::new()));

    // Create emergency access manager
    let emergency_access = Arc::new(EmergencyAccessManager::new());

    // Create popup manager for limit enforcement popups
    let popup_manager = Arc::new(PopupManager::new());

    // Clone for background tasks
    let tracker_db = Arc::clone(&db);
    let cleanup_db = Arc::clone(&db);
    let tracker_emergency = Arc::clone(&emergency_access);
    let break_reminder_clone = Arc::clone(&break_reminder);
    let focus_manager_clone = Arc::clone(&focus_manager);
    let notification_manager_clone = Arc::clone(&notification_manager);
    let popup_manager_for_tracker = Arc::clone(&popup_manager);
    let popup_manager_for_bg = Arc::clone(&popup_manager);

    // Create tracker (will be set with app handle in setup)
    // This tracker is used for state management (emergency access commands)
    let tracker = Arc::new(Mutex::new(UsageTracker::new(
        Arc::clone(&db),
        Arc::clone(&emergency_access),
        Arc::clone(&focus_manager),
        popup_manager_for_tracker,
    )));
    let tracker_for_state = Arc::clone(&tracker);

    // Shared slot for the background tracker, filled during setup()
    let background_tracker_slot: Arc<Mutex<Option<Arc<UsageTracker>>>> = Arc::new(Mutex::new(None));
    let background_tracker_for_state = Arc::clone(&background_tracker_slot);

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .manage(AppState {
            db,
            break_reminder,
            notification_manager,
            focus_manager,
            goals_state,
            emergency_access: Arc::clone(&tracker_emergency),
            popup_manager: Arc::clone(&popup_manager),
            tracker: tracker_for_state,
            background_tracker: background_tracker_for_state,
        })
        .setup(move |app| {
            // Show main window immediately on normal launch; keep hidden in tray on --background.
            if !start_hidden {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }

            // Initialize system tray
            if let Err(e) = tray::create_tray(app.handle()) {
                tracing::error!(error = %e, "Failed to create system tray");
            }

            // On Windows, allow the asset protocol to serve icon files from
            // common program directories (registry DisplayIcon paths point here).
            #[cfg(target_os = "windows")]
            {
                let asset_scope = app.asset_protocol_scope();
                let win_icon_dirs = [
                    std::env::var("ProgramFiles").ok(),
                    std::env::var("ProgramFiles(x86)").ok(),
                    std::env::var("ProgramW6432").ok(),
                    std::env::var("LocalAppData").ok(),
                    std::env::var("AppData").ok(),
                ];
                for dir in win_icon_dirs.iter().flatten() {
                    let path = std::path::PathBuf::from(dir);
                    if path.exists() {
                        if let Err(e) = asset_scope.allow_directory(&path, true) {
                            tracing::warn!(dir = %path.display(), error = %e, "Failed to allow icon dir");
                        }
                    }
                }
            }

            // On Linux, also allow icon directories at runtime so that $HOME
            // is resolved correctly and covers paths the static config may miss.
            #[cfg(target_os = "linux")]
            {
                let asset_scope = app.asset_protocol_scope();
                let mut linux_icon_dirs: Vec<std::path::PathBuf> = vec![
                    std::path::PathBuf::from("/usr/share"),
                    std::path::PathBuf::from("/usr/share/icons"),
                    std::path::PathBuf::from("/usr/share/pixmaps"),
                    std::path::PathBuf::from("/var/lib/flatpak/exports/share/icons"),
                    std::path::PathBuf::from("/var/lib/flatpak/app"),
                    std::path::PathBuf::from("/app/share"),
                    std::path::PathBuf::from("/opt"),
                ];
                if let Some(home) = dirs::home_dir() {
                    linux_icon_dirs.push(home.join(".local/share/icons"));
                    linux_icon_dirs.push(home.join(".icons"));
                    linux_icon_dirs.push(home.join(".local/share/flatpak/exports/share/icons"));
                    linux_icon_dirs.push(home.join(".local/share/flatpak/app"));
                    linux_icon_dirs.push(home.join(".local/share/applications/icons"));
                }
                for dir in &linux_icon_dirs {
                    if dir.exists() {
                        if let Err(e) = asset_scope.allow_directory(dir, true) {
                            tracing::warn!(dir = %dir.display(), error = %e, "Failed to allow Linux icon dir");
                        }
                    }
                }
            }

            // Create the background tracker with app handle and notification manager
            let handle = app.handle().clone();
            let emergency_for_tracker = Arc::clone(&tracker_emergency);
            let notification_manager_for_tracker = Arc::clone(&notification_manager_clone);

            // Create the background tracker as an Arc so we can share it for shutdown
            let mut background_tracker =
                UsageTracker::new(tracker_db, emergency_for_tracker, Arc::clone(&focus_manager_clone), popup_manager_for_bg);
            background_tracker.set_app_handle(handle.clone());
            background_tracker.set_notification_manager(notification_manager_for_tracker);
            let background_tracker = Arc::new(background_tracker);

            // Store the background tracker for graceful shutdown
            {
                let mut slot = background_tracker_slot.blocking_lock();
                *slot = Some(Arc::clone(&background_tracker));
            }

            let background_tracker_for_task = Arc::clone(&background_tracker);
            if let Some(lock_file) = try_acquire_tracking_lock(&lock_dir) {
                tracing::info!("Acquired tracking lock in GUI process. Spawning window tracker.");
                tauri::async_runtime::spawn(async move {
                    background_tracker_for_task.start_tracking().await;
                });
                std::mem::forget(lock_file);
            } else {
                tracing::info!("Background tracker is already running in another process. Skipping GUI window tracker spawn.");
            }

            // Run data cleanup on startup (delete data older than 90 days)
            tauri::async_runtime::spawn(async move {
                let db = cleanup_db.lock().await;
                match db.cleanup_old_data(DEFAULT_RETENTION_DAYS) {
                    Ok(deleted) if deleted > 0 => {
                        tracing::info!(deleted_sessions = deleted, "Cleaned up old usage sessions");
                    }
                    Err(e) => {
                        tracing::error!(error = %e, "Failed to cleanup old data");
                    }
                    _ => {}
                }
            });

            // Pre-warm the installed-apps cache on the blocking executor so the
            // first Focus/Limits page visit doesn't wait on the initial scan.
            tauri::async_runtime::spawn_blocking(app_scanner::get_installed_apps);

            // Start break reminder background task
            tauri::async_runtime::spawn(async move {
                let mut interval = tokio::time::interval(std::time::Duration::from_secs(60));
                loop {
                    interval.tick().await;
                    if let Some(notification) = break_reminder_clone.tick().await {
                        notification.send();
                        tracing::info!("Break reminder notification sent");
                    }
                }
            });

            // Start focus mode background task (check schedules and session expiry)
            let focus_task_app_handle = app.handle().clone();
            let popup_manager_for_focus = Arc::clone(&popup_manager);
            tauri::async_runtime::spawn(async move {
                let mut interval = tokio::time::interval(std::time::Duration::from_secs(60));
                loop {
                    interval.tick().await;
                    if let Some(event) = focus_manager_clone.tick().await {
                        match event {
                            focus_mode::FocusEvent::ScheduleStarted(schedule) => {
                                tracing::info!(schedule = %schedule.name, "Starting scheduled focus session");
                                focus_manager_clone.start_scheduled_session(&schedule).await;
                                let session = focus_manager_clone.get_session().await;
                                let _ = focus_task_app_handle.emit("focus-session-changed", &session);
                            }
                            focus_mode::FocusEvent::ScheduleEnded => {
                                tracing::info!("Scheduled focus session ended");
                                let session = focus_manager_clone.stop_session().await;
                                if let Some(ctx) = popup_manager_for_focus.get_active_context().await {
                                    if ctx.reason == popup_manager::BlockReason::FocusMode {
                                        popup_manager_for_focus.close_popup(&focus_task_app_handle).await;
                                    }
                                }
                                let _ = focus_task_app_handle.emit("focus-session-changed", &session);
                            }
                            focus_mode::FocusEvent::SessionExpired => {
                                tracing::info!("Focus session expired");
                                let session = focus_manager_clone.stop_session().await;
                                if let Some(ctx) = popup_manager_for_focus.get_active_context().await {
                                    if ctx.reason == popup_manager::BlockReason::FocusMode {
                                        popup_manager_for_focus.close_popup(&focus_task_app_handle).await;
                                    }
                                }
                                let _ = focus_task_app_handle.emit("focus-session-changed", &session);
                            }
                        }
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::usage::get_daily_usage,
            commands::usage::get_weekly_stats,
            commands::limits::set_app_limit,
            commands::limits::get_app_limits,
            commands::limits::get_app_limits_status,
            commands::limits::remove_app_limit,
            commands::limits::get_all_apps,
            commands::usage::record_usage,
            commands::usage::get_hourly_usage,
            commands::usage::get_weekly_hourly_usage,
            commands::usage::get_category_usage,
            commands::limits::set_app_category,
            commands::limits::check_app_blocked,
            commands::limits::get_blocked_apps,
            commands::limits::get_active_block_context,
            commands::limits::grant_emergency_access,
            commands::limits::get_emergency_access_remaining,
            commands::limits::has_emergency_access,
            commands::limits::quit_blocked_app,
            commands::system::get_installed_apps,
            commands::system::get_system_info,
            commands::system::resolve_app_icon,
            commands::system::send_test_notification,
            commands::system::enable_autostart,
            commands::system::disable_autostart,
            commands::system::get_autostart_status,
            commands::usage::wipe_all_data,
            commands::usage::save_export_file,
            commands::usage::export_usage_data,
            commands::usage::import_usage_data,
            commands::usage::get_historical_data,
            commands::system::minimize_to_tray,
            commands::system::show_window,
            commands::focus::get_break_settings,
            commands::focus::set_break_settings,
            commands::focus::get_break_status,
            commands::focus::start_break,
            commands::focus::end_break,
            commands::focus::reset_break_timer,
            commands::focus::get_notification_settings,
            commands::focus::set_notification_settings,
            commands::focus::mute_notifications,
            commands::focus::unmute_notifications,
            commands::focus::is_notifications_muted,
            commands::focus::get_focus_settings,
            commands::focus::set_focus_settings,
            commands::focus::get_focus_session,
            commands::focus::start_focus_session,
            commands::focus::stop_focus_session,
            commands::focus::extend_focus_session,
            commands::focus::is_focus_mode_active,
            commands::focus::should_block_app_focus,
            commands::focus::add_focus_blocked_app,
            commands::focus::remove_focus_blocked_app,
            commands::goals::get_goals,
            commands::goals::add_goal,
            commands::goals::update_goal,
            commands::goals::remove_goal,
            commands::goals::get_goals_progress,
            commands::goals::get_achievements,
            commands::goals::get_goals_stats,
            commands::focus::save_focus_note,
            commands::focus::get_focus_notes,
            commands::goals::init_onboarding_goals,
            commands::system::check_for_update,
            commands::system::install_update
        ])
        .build(tauri::generate_context!());

    let app = match app {
        Ok(app) => app,
        Err(e) => {
            tracing::error!(error = %e, "error while building tauri application");
            return;
        }
    };

    app.run(move |app_handle, event| {
        if let tauri::RunEvent::Exit = event {
            // Graceful shutdown: finalize the current tracking session
            // so we don't lose data for the session that was active at exit time
            tracing::info!("App exiting, finalizing tracking session...");
            let state: tauri::State<'_, AppState> = app_handle.state();
            let bg_tracker = state.background_tracker.clone();
            // Use blocking_lock since we're in the exit handler (not async context)
            let tracker_opt = bg_tracker.blocking_lock();
            if let Some(ref tracker) = *tracker_opt {
                let tracker: Arc<UsageTracker> = Arc::clone(tracker);
                // Run finalization synchronously to ensure it completes before exit
                let rt = tokio::runtime::Handle::try_current();
                match rt {
                    Ok(handle) => {
                        handle.block_on(tracker.finalize_current_session());
                    }
                    Err(_) => {
                        // No runtime available, create one
                        let rt = tokio::runtime::Runtime::new();
                        if let Ok(rt) = rt {
                            rt.block_on(tracker.finalize_current_session());
                        }
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::limits::is_valid_app_name;
    use crate::commands::system::{get_desktop_environment, get_os_name};
    use crate::commands::usage::wipe_all_data_internal;
    use crate::goals::Goal;
    use std::sync::Arc;
    use tokio::sync::Mutex;

    #[test]
    fn test_system_info_fields_not_empty() {
        let os = get_os_name();
        let de = get_desktop_environment();
        assert!(!os.is_empty(), "OS name should not be empty");
        assert!(!de.is_empty(), "Desktop environment should not be empty");
    }

    #[test]
    fn test_valid_app_names() {
        assert!(is_valid_app_name("Firefox"));
        assert!(is_valid_app_name("Visual Studio Code"));
        assert!(is_valid_app_name("my-app"));
        assert!(is_valid_app_name("my_app"));
        assert!(is_valid_app_name("app.name"));
        assert!(is_valid_app_name("App123"));
        assert!(is_valid_app_name("Notepad++"));
        assert!(is_valid_app_name("Google Chrome (64-bit)"));
    }

    #[test]
    fn test_invalid_app_names() {
        // Empty
        assert!(!is_valid_app_name(""));

        // Contains shell metacharacters
        assert!(!is_valid_app_name("app; rm -rf /"));
        assert!(!is_valid_app_name("app && malicious"));
        assert!(!is_valid_app_name("app | cat /etc/passwd"));
        assert!(!is_valid_app_name("$(whoami)"));
        assert!(!is_valid_app_name("`id`"));
        assert!(!is_valid_app_name("app\nmalicious"));

        // Contains special characters
        assert!(!is_valid_app_name("app<>"));
        assert!(!is_valid_app_name("app!@#$%"));
    }

    #[test]
    fn test_app_name_length_limit() {
        // 256 chars is the limit
        let valid_long = "a".repeat(256);
        assert!(is_valid_app_name(&valid_long));

        // 257 chars exceeds limit
        let invalid_long = "a".repeat(257);
        assert!(!is_valid_app_name(&invalid_long));
    }

    #[test]
    fn test_app_name_unicode() {
        // Unicode letters should be valid (alphanumeric includes unicode)
        assert!(is_valid_app_name("アプリ")); // Japanese
        assert!(is_valid_app_name("应用程序")); // Chinese
        assert!(is_valid_app_name("приложение")); // Russian
    }

    #[tokio::test]
    async fn test_tracker_reset_clears_runtime_state() {
        let db = Arc::new(Mutex::new(Database::new_in_memory().expect("in-memory db")));
        let emergency = Arc::new(EmergencyAccessManager::new());
        let focus_manager = Arc::new(FocusManager::new());
        let popup_manager = Arc::new(PopupManager::new());
        let tracker = UsageTracker::new(db, emergency, focus_manager, popup_manager);

        tracker
            .set_test_state(Some("Firefox".to_string()), Some(123), Some(456))
            .await;

        tracker.reset_state().await;
        let snapshot = tracker.test_state_snapshot().await;

        assert!(snapshot.0.is_none());
        assert!(snapshot.1.is_none());
        assert!(snapshot.2.is_none());
        assert_eq!(snapshot.3, 0);
        assert_eq!(snapshot.4, 0);
    }

    #[tokio::test]
    async fn test_wipe_all_data_internal_clears_db_and_runtime_state() {
        let db = Arc::new(Mutex::new(Database::new_in_memory().expect("in-memory db")));
        {
            let db_guard = db.lock().await;
            let app_id = db_guard
                .get_or_create_app("Firefox", None)
                .expect("create app");
            db_guard
                .start_session(app_id, chrono::Utc::now().timestamp() - 60)
                .expect("create session");
            db_guard
                .set_limit_with_block("Firefox", 60, true)
                .expect("set limit");
        }

        let emergency_access = Arc::new(EmergencyAccessManager::new());
        emergency_access.grant_access("Firefox", 600).await;

        let focus_manager = Arc::new(FocusManager::new());
        let popup_manager = Arc::new(PopupManager::new());
        let tracker = Arc::new(Mutex::new(UsageTracker::new(
            Arc::clone(&db),
            Arc::clone(&emergency_access),
            Arc::clone(&focus_manager),
            Arc::clone(&popup_manager),
        )));
        {
            let tracker_guard = tracker.lock().await;
            tracker_guard
                .set_test_state(Some("Firefox".to_string()), Some(1), Some(2))
                .await;
        }

        let background_tracker = Arc::new(UsageTracker::new(
            Arc::clone(&db),
            Arc::clone(&emergency_access),
            Arc::clone(&focus_manager),
            Arc::clone(&popup_manager),
        ));
        background_tracker
            .set_test_state(Some("Code".to_string()), Some(9), Some(10))
            .await;

        let mut goals_state = GoalsState::new();
        goals_state.add_goal(Goal {
            id: "goal-1".to_string(),
            name: "Limit distractions".to_string(),
            goal_type: goals::GoalType::DailyLimit,
            target_minutes: 60,
            days: vec![],
            enabled: true,
            created_at: chrono::Local::now().format("%Y-%m-%d").to_string(),
        });

        let state = AppState {
            db: Arc::clone(&db),
            break_reminder: Arc::new(BreakReminder::new()),
            notification_manager: Arc::new(NotificationManager::new()),
            focus_manager,
            goals_state: Arc::new(Mutex::new(goals_state)),
            emergency_access: Arc::clone(&emergency_access),
            popup_manager,
            tracker: Arc::clone(&tracker),
            background_tracker: Arc::new(Mutex::new(Some(Arc::clone(&background_tracker)))),
        };

        wipe_all_data_internal(&state).await.expect("wipe succeeds");

        {
            let db_guard = db.lock().await;
            assert_eq!(db_guard.get_all_apps().expect("apps").len(), 0);
            assert_eq!(db_guard.get_all_limits().expect("limits").len(), 0);
            assert_eq!(db_guard.get_daily_usage().expect("usage").len(), 0);
        }

        {
            let tracker_guard = tracker.lock().await;
            let snapshot = tracker_guard.test_state_snapshot().await;
            assert!(snapshot.0.is_none());
            assert!(snapshot.1.is_none());
            assert!(snapshot.2.is_none());
            assert_eq!(snapshot.3, 0);
            assert_eq!(snapshot.4, 0);
        }

        let bg_snapshot = background_tracker.test_state_snapshot().await;
        assert!(bg_snapshot.0.is_none());
        assert!(bg_snapshot.1.is_none());
        assert!(bg_snapshot.2.is_none());
        assert_eq!(bg_snapshot.3, 0);
        assert_eq!(bg_snapshot.4, 0);

        assert!(!emergency_access.has_active_access("Firefox").await);

        let goals_guard = state.goals_state.lock().await;
        assert_eq!(goals_guard.goals.len(), 5);
        assert!(!goals_guard.goals.iter().any(|g| g.id == "goal-1"));
    }

    #[test]
    fn test_try_acquire_tracking_lock_prevents_duplicate() {
        let test_dir =
            std::env::temp_dir().join(format!("zenith_test_lock_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&test_dir);

        let lock1 = try_acquire_tracking_lock(&test_dir);
        assert!(lock1.is_some(), "First lock attempt should succeed");

        let lock2 = try_acquire_tracking_lock(&test_dir);
        assert!(
            lock2.is_none(),
            "Second lock attempt should fail while first is held"
        );

        drop(lock1);
        let lock3 = try_acquire_tracking_lock(&test_dir);
        assert!(
            lock3.is_some(),
            "Lock attempt after dropping first lock should succeed"
        );

        drop(lock3);
        let _ = std::fs::remove_dir_all(&test_dir);
    }
}
