use serde::{Deserialize, Serialize};
use std::sync::{LazyLock, Mutex};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "windows")]
mod windows;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledApp {
    pub name: String,
    pub exec: Option<String>,
    pub icon: Option<String>,
    pub desktop_file: String,
    pub categories: Vec<String>,
    #[serde(default)]
    pub tracked_name: Option<String>,
}

/// Resolve an icon name or path to an absolute file path.
/// Returns None if the icon cannot be found.
pub fn resolve_icon_path(icon: &str) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        linux::resolve_icon_path_linux(icon)
    }

    #[cfg(target_os = "windows")]
    {
        windows::resolve_icon_path_windows(icon)
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = icon;
        None
    }
}

/// Cached installed apps — scanned once, served forever.
static INSTALLED_APPS_CACHE: LazyLock<Mutex<Option<Vec<InstalledApp>>>> =
    LazyLock::new(|| Mutex::new(None));

/// Flag: a scan is already in progress on another thread.
static SCAN_IN_PROGRESS: LazyLock<(Mutex<bool>, std::sync::Condvar)> =
    LazyLock::new(|| (Mutex::new(false), std::sync::Condvar::new()));

/// Get all installed applications (cross-platform), cached after first call.
///
/// The cache mutex is NOT held during the (slow) scan — only during the brief
/// check and store operations. A condvar prevents duplicate concurrent scans:
/// the first caller runs the scan while latecomers wait on the condvar and then
/// read the freshly cached result.
pub fn get_installed_apps() -> Vec<InstalledApp> {
    // Fast path: cache is already populated.
    {
        let cache = INSTALLED_APPS_CACHE.lock().unwrap();
        if let Some(ref cached) = *cache {
            return cached.clone();
        }
    }

    let (lock, cvar) = &*SCAN_IN_PROGRESS;
    let mut scanning = lock.lock().unwrap();

    // Another thread may have populated the cache while we waited for the flag.
    {
        let cache = INSTALLED_APPS_CACHE.lock().unwrap();
        if let Some(ref cached) = *cache {
            return cached.clone();
        }
    }

    if *scanning {
        // A scan is already running on another thread — wait for it.
        while *scanning {
            scanning = cvar.wait(scanning).unwrap();
        }
        // The scan finished; the cache should be populated now.
        let cache = INSTALLED_APPS_CACHE.lock().unwrap();
        return cache.as_ref().cloned().unwrap_or_default();
    }

    // We are the first caller — claim the scan.
    *scanning = true;
    drop(scanning);

    let start = std::time::Instant::now();
    let mut apps = scan_installed_apps();
    for app in &mut apps {
        app.tracked_name =
            crate::window_tracker::canonical_app_name(&app.name, app.exec.as_deref());
    }
    tracing::info!(
        elapsed_ms = start.elapsed().as_millis(),
        count = apps.len(),
        "Installed apps scan complete"
    );

    // Store result and clear the flag.
    {
        let mut cache = INSTALLED_APPS_CACHE.lock().unwrap();
        *cache = Some(apps.clone());
    }
    {
        let mut scanning = lock.lock().unwrap();
        *scanning = false;
        cvar.notify_all();
    }

    apps
}

/// Return cached installed apps immediately without triggering a cold scan.
pub fn get_cached_installed_apps() -> Vec<InstalledApp> {
    INSTALLED_APPS_CACHE
        .lock()
        .ok()
        .and_then(|cache| cache.clone())
        .unwrap_or_default()
}

/// Extract an executable stem (lowercase, without path/args/.exe) from an InstalledApp's exec string.
pub fn exec_stem(exec: &str) -> Option<String> {
    let trimmed = exec.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Strip leading quote if quoted path, otherwise split on whitespace
    let binary = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next().unwrap_or(trimmed)
    } else {
        trimmed.split_whitespace().next().unwrap_or(trimmed)
    };
    let filename = binary.rsplit(['/', '\\']).next().unwrap_or(binary);
    let stem = filename
        .strip_suffix(".exe")
        .or_else(|| filename.strip_suffix(".EXE"))
        .unwrap_or(filename);
    let clean = stem.trim();
    if clean.is_empty() {
        None
    } else {
        Some(clean.to_string())
    }
}

fn scan_installed_apps() -> Vec<InstalledApp> {
    #[cfg(target_os = "linux")]
    {
        linux::get_installed_apps_linux()
    }

    #[cfg(target_os = "windows")]
    {
        windows::get_installed_apps_windows()
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Vec::new()
    }
}

/// Map app categories from .desktop to our simplified categories
#[allow(dead_code)]
pub fn map_category(desktop_categories: &[String]) -> Option<String> {
    for cat in desktop_categories {
        let cat_lower = cat.to_lowercase();

        // Development
        if cat_lower.contains("development")
            || cat_lower.contains("ide")
            || cat_lower.contains("texteditor")
        {
            return Some("Development".to_string());
        }

        // Communication
        if cat_lower.contains("email")
            || cat_lower.contains("instantmessaging")
            || cat_lower.contains("chat")
            || cat_lower.contains("telephony")
        {
            return Some("Communication".to_string());
        }

        // Entertainment/Media
        if cat_lower.contains("video")
            || cat_lower.contains("audio")
            || cat_lower.contains("music")
            || cat_lower.contains("player")
        {
            return Some("Entertainment".to_string());
        }

        // Gaming
        if cat_lower.contains("game") {
            return Some("Gaming".to_string());
        }

        // Graphics
        if cat_lower.contains("graphics") || cat_lower.contains("photography") {
            return Some("Productivity".to_string());
        }

        // Office
        if cat_lower.contains("office")
            || cat_lower.contains("wordprocessor")
            || cat_lower.contains("spreadsheet")
            || cat_lower.contains("presentation")
        {
            return Some("Productivity".to_string());
        }

        // Education
        if cat_lower.contains("education") || cat_lower.contains("science") {
            return Some("Education".to_string());
        }

        // Network/Web
        if cat_lower.contains("webbrowser") || cat_lower.contains("network") {
            return Some("Productivity".to_string());
        }

        // Social
        if cat_lower.contains("social") {
            return Some("Social Media".to_string());
        }

        // Utilities
        if cat_lower.contains("utility") || cat_lower.contains("system") {
            return Some("Utilities".to_string());
        }
    }

    None
}
