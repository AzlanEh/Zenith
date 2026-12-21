use super::CmdResult;
use crate::app_scanner::{self, InstalledApp};
use crate::autostart::{self, AutostartStatus};
use crate::error::WellbeingError;
use crate::notifications;
use tauri::Emitter;
use tauri_plugin_updater::UpdaterExt;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SystemInfo {
    pub os: String,
    pub desktop_environment: String,
    pub app_version: String,
}

pub fn get_os_name() -> String {
    #[cfg(target_os = "linux")]
    {
        if let Ok(content) = std::fs::read_to_string("/etc/os-release") {
            for line in content.lines() {
                if let Some(name) = line.strip_prefix("PRETTY_NAME=") {
                    return name.trim_matches('"').to_string();
                }
            }
        }
        "Linux".to_string()
    }
    #[cfg(target_os = "windows")]
    {
        "Windows".to_string()
    }
    #[cfg(target_os = "macos")]
    {
        "macOS".to_string()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        std::env::consts::OS.to_string()
    }
}

pub fn get_desktop_environment() -> String {
    #[cfg(target_os = "linux")]
    {
        let desktop = std::env::var("XDG_CURRENT_DESKTOP")
            .or_else(|_| std::env::var("DESKTOP_SESSION"))
            .unwrap_or_else(|_| "Unknown".to_string());
        let session_type = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
        if !session_type.is_empty() {
            format!("{} ({})", desktop, session_type)
        } else {
            desktop
        }
    }
    #[cfg(target_os = "windows")]
    {
        "Windows Desktop".to_string()
    }
    #[cfg(target_os = "macos")]
    {
        "Aqua".to_string()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        "Unknown".to_string()
    }
}

#[tauri::command]
pub fn get_system_info(app_handle: tauri::AppHandle) -> CmdResult<SystemInfo> {
    let app_version = app_handle.package_info().version.to_string();
    Ok(SystemInfo {
        os: get_os_name(),
        desktop_environment: get_desktop_environment(),
        app_version,
    })
}

#[tauri::command]
pub async fn get_installed_apps() -> CmdResult<Vec<InstalledApp>> {
    // spawn_blocking: the Windows scan reads the registry and COM shortcuts; even as an
    // async command a blocking body can starve the runtime on current-thread
    // setups, which froze the UI for the whole scan. Run it on the dedicated
    // blocking executor instead.
    tauri::async_runtime::spawn_blocking(app_scanner::get_installed_apps)
        .await
        .map_err(|e| WellbeingError::Other(format!("App scan task failed: {e}")))
}

#[tauri::command]
pub async fn resolve_app_icon(icon_name: String) -> CmdResult<Option<String>> {
    tauri::async_runtime::spawn_blocking(move || app_scanner::resolve_icon_path(&icon_name))
        .await
        .map_err(|e| WellbeingError::Other(format!("Icon resolution task failed: {e}")))
}

#[tauri::command]
pub async fn send_test_notification() -> CmdResult<()> {
    if notifications::send_notification(
        "Zenith",
        "Notifications are working! You will receive alerts when approaching or exceeding app limits.",
    ) {
        Ok(())
    } else {
        Err(WellbeingError::Notification(
            "Failed to send test notification. Check that your system notification service is available.".into(),
        ))
    }
}

#[tauri::command]
pub async fn enable_autostart() -> CmdResult<String> {
    autostart::install_autostart().map_err(WellbeingError::Autostart)
}

#[tauri::command]
pub async fn disable_autostart() -> CmdResult<String> {
    autostart::uninstall_autostart().map_err(WellbeingError::Autostart)
}

#[tauri::command]
pub async fn get_autostart_status() -> CmdResult<AutostartStatus> {
    Ok(autostart::get_autostart_status())
}

/// Default data retention period in days
pub(crate) const DEFAULT_RETENTION_DAYS: i64 = 90;

#[tauri::command]
pub async fn minimize_to_tray(window: tauri::Window) -> CmdResult<()> {
    window
        .hide()
        .map_err(|e| WellbeingError::Other(e.to_string()))?;
    Ok(())
}

#[tauri::command]
pub async fn show_window(window: tauri::Window) -> CmdResult<()> {
    window
        .show()
        .map_err(|e| WellbeingError::Other(e.to_string()))?;
    window
        .set_focus()
        .map_err(|e| WellbeingError::Other(e.to_string()))?;
    Ok(())
}

#[derive(serde::Serialize)]
pub struct UpdateInfo {
    pub version: String,
    pub body: Option<String>,
    pub date: Option<String>,
}

/// Check if a new app version is available.
/// Returns Some(UpdateInfo) if an update exists, None if already up to date or
/// if the update endpoint is unreachable / has no release yet.
#[tauri::command]
pub async fn check_for_update(app: tauri::AppHandle) -> Result<Option<UpdateInfo>, String> {
    let updater = app
        .updater()
        .map_err(|e: tauri_plugin_updater::Error| e.to_string())?;

    match updater.check().await {
        Ok(Some(update)) => Ok(Some(UpdateInfo {
            version: update.version.clone(),
            body: update.body.clone(),
            date: update.date.as_ref().map(|d| format!("{}", d)),
        })),
        Ok(None) => Ok(None),
        Err(e) => {
            let msg = e.to_string();
            // Treat "no valid release JSON" as "no update" — this happens when no
            // release has been published yet or the endpoint returns a non-200.
            if msg.contains("did not respond with a successful status code")
                || msg.contains("no valid release JSON")
                || msg.contains("invalid status code")
                || msg.contains("404")
            {
                tracing::debug!(error = %msg, "Update endpoint returned no release, treating as up-to-date");
                Ok(None)
            } else {
                Err(msg)
            }
        }
    }
}

/// Download and install the pending update, emitting progress events.
/// After installation completes the app will relaunch automatically.
#[tauri::command]
pub async fn install_update(app: tauri::AppHandle) -> Result<(), String> {
    let updater = app
        .updater()
        .map_err(|e: tauri_plugin_updater::Error| e.to_string())?;

    let update = updater
        .check()
        .await
        .map_err(|e: tauri_plugin_updater::Error| e.to_string())?
        .ok_or_else(|| "No update available".to_string())?;

    let app_handle = app.clone();
    update
        .download_and_install(
            move |chunk_length: usize, content_length: Option<u64>| {
                let _ = app_handle.emit(
                    "update-download-progress",
                    serde_json::json!({
                        "chunkLength": chunk_length,
                        "contentLength": content_length,
                    }),
                );
            },
            || {},
        )
        .await
        .map_err(|e: tauri_plugin_updater::Error| e.to_string())?;

    app.restart();
}
