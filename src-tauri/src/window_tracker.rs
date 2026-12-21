use crate::app_scanner::{exec_stem, InstalledApp};
use active_win_pos_rs::get_active_window;
use std::collections::HashMap;
#[cfg(target_os = "linux")]
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::LazyLock;

/// Full metadata about the currently active foreground window.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActiveWindowInfo {
    /// Canonical display name stored in DB and matched by rules (e.g. "Chrome", "Discord").
    pub app_name: String,
    /// Raw window class, app_id, or executable FileDescription.
    pub raw_name: String,
    /// Foreground window title.
    pub title: String,
    /// Executable stem without path or `.exe` suffix (e.g. "chrome", "obs64").
    pub process_name: Option<String>,
    /// Full executable path if available.
    pub process_path: Option<String>,
    /// OS process ID.
    pub pid: Option<u32>,
    /// Platform window handle/address/id (e.g. Hyprland "0x...", Sway con_id, X11 xid, Win32 HWND).
    pub window_id: Option<String>,
}

/// App name mapping configuration
/// Maps lowercase window class/name patterns to display names
struct AppMapping {
    /// Exact match for the lowercase class name
    exact: Option<&'static str>,
    /// Pattern to search for in the lowercase name (contains)
    contains: Option<&'static str>,
    /// The display name to use
    display_name: &'static str,
}

/// Static mapping of window class patterns to app display names
/// This replaces the long if-else chain with a data-driven approach
static APP_MAPPINGS: LazyLock<Vec<AppMapping>> = LazyLock::new(|| {
    vec![
        // Browsers
        AppMapping {
            exact: Some("firefox"),
            contains: Some("firefox"),
            display_name: "Firefox",
        },
        AppMapping {
            exact: Some("google-chrome"),
            contains: Some("chrome"),
            display_name: "Chrome",
        },
        AppMapping {
            exact: Some("chromium"),
            contains: Some("chromium"),
            display_name: "Chromium",
        },
        AppMapping {
            exact: Some("brave-browser"),
            contains: Some("brave"),
            display_name: "Brave",
        },
        AppMapping {
            exact: Some("zen-alpha"),
            contains: Some("zen-"),
            display_name: "Zen Browser",
        },
        AppMapping {
            exact: Some("msedge"),
            contains: Some("edge"),
            display_name: "Microsoft Edge",
        },
        // Code Editors/IDEs
        AppMapping {
            exact: Some("code"),
            contains: Some("visual studio code"),
            display_name: "Visual Studio Code",
        },
        AppMapping {
            exact: Some("vscodium"),
            contains: None,
            display_name: "VSCodium",
        },
        AppMapping {
            exact: Some("zed"),
            contains: None,
            display_name: "Zed",
        },
        AppMapping {
            exact: Some("cursor"),
            contains: None,
            display_name: "Cursor",
        },
        AppMapping {
            exact: None,
            contains: Some("notepad+"),
            display_name: "NotepadPlusPlus",
        },
        AppMapping {
            exact: None,
            contains: Some("sublime_text"),
            display_name: "Sublime Text",
        },
        // Terminals
        AppMapping {
            exact: None,
            contains: Some("alacritty"),
            display_name: "Alacritty",
        },
        AppMapping {
            exact: None,
            contains: Some("kitty"),
            display_name: "kitty",
        },
        AppMapping {
            exact: None,
            contains: Some("ghostty"),
            display_name: "Ghostty",
        },
        AppMapping {
            exact: None,
            contains: Some("foot"),
            display_name: "Foot",
        },
        AppMapping {
            exact: None,
            contains: Some("wezterm"),
            display_name: "WezTerm",
        },
        AppMapping {
            exact: None,
            contains: Some("terminal"),
            display_name: "Terminal",
        },
        AppMapping {
            exact: None,
            contains: Some("konsole"),
            display_name: "Terminal",
        },
        AppMapping {
            exact: None,
            contains: Some("gnome-terminal"),
            display_name: "Terminal",
        },
        AppMapping {
            exact: None,
            contains: Some("windowsterminal"),
            display_name: "Windows Terminal",
        },
        AppMapping {
            exact: Some("cmd"),
            contains: None,
            display_name: "Command Prompt",
        },
        AppMapping {
            exact: Some("powershell"),
            contains: None,
            display_name: "PowerShell",
        },
        // Communication
        AppMapping {
            exact: Some("discord"),
            contains: Some("discord"),
            display_name: "Discord",
        },
        AppMapping {
            exact: Some("slack"),
            contains: None,
            display_name: "Slack",
        },
        AppMapping {
            exact: None,
            contains: Some("telegram"),
            display_name: "Telegram",
        },
        AppMapping {
            exact: None,
            contains: Some("thunderbird"),
            display_name: "Thunderbird",
        },
        AppMapping {
            exact: None,
            contains: Some("teams"),
            display_name: "Microsoft Teams",
        },
        AppMapping {
            exact: None,
            contains: Some("outlook"),
            display_name: "Outlook",
        },
        // Media
        AppMapping {
            exact: Some("spotify"),
            contains: None,
            display_name: "Spotify",
        },
        AppMapping {
            exact: None,
            contains: Some("vlc"),
            display_name: "VLC",
        },
        // Productivity
        AppMapping {
            exact: Some("obsidian"),
            contains: None,
            display_name: "Obsidian",
        },
        AppMapping {
            exact: None,
            contains: Some("libreoffice"),
            display_name: "LibreOffice",
        },
        AppMapping {
            exact: None,
            contains: Some("notion"),
            display_name: "Notion",
        },
        // Windows-specific apps
        AppMapping {
            exact: Some("explorer"),
            contains: None,
            display_name: "File Explorer",
        },
        AppMapping {
            exact: None,
            contains: Some("winword"),
            display_name: "Microsoft Word",
        },
        AppMapping {
            exact: None,
            contains: Some("excel"),
            display_name: "Microsoft Excel",
        },
        AppMapping {
            exact: None,
            contains: Some("powerpnt"),
            display_name: "Microsoft PowerPoint",
        },
        // Graphics
        AppMapping {
            exact: Some("gimp"),
            contains: None,
            display_name: "GIMP",
        },
        AppMapping {
            exact: Some("inkscape"),
            contains: None,
            display_name: "Inkscape",
        },
        AppMapping {
            exact: None,
            contains: Some("blender"),
            display_name: "Blender",
        },
        AppMapping {
            exact: None,
            contains: Some("photoshop"),
            display_name: "Photoshop",
        },
        // File Managers
        AppMapping {
            exact: Some("nautilus"),
            contains: None,
            display_name: "Files",
        },
        AppMapping {
            exact: Some("org.gnome.nautilus"),
            contains: None,
            display_name: "Files",
        },
        AppMapping {
            exact: Some("thunar"),
            contains: None,
            display_name: "Thunar",
        },
        AppMapping {
            exact: Some("dolphin"),
            contains: None,
            display_name: "Dolphin",
        },
        // Gaming
        AppMapping {
            exact: Some("steam"),
            contains: Some("steam"),
            display_name: "Steam",
        },
        // Recording / Streaming
        AppMapping {
            exact: Some("obs64"),
            contains: Some("obs studio"),
            display_name: "OBS Studio",
        },
        AppMapping {
            exact: Some("obs"),
            contains: Some("obsproject"),
            display_name: "OBS Studio",
        },
        // Messaging
        AppMapping {
            exact: Some("whatsapp"),
            contains: Some("whatsapp"),
            display_name: "WhatsApp",
        },
        // Calculators
        AppMapping {
            exact: Some("omacalc"),
            contains: Some("omacalc"),
            display_name: "Calculator",
        },
        AppMapping {
            exact: Some("org.gnome.calculator"),
            contains: None,
            display_name: "Calculator",
        },
        AppMapping {
            exact: Some("gnome-calculator"),
            contains: Some("gnome-calculator"),
            display_name: "Calculator",
        },
        AppMapping {
            exact: Some("kcalc"),
            contains: None,
            display_name: "Calculator",
        },
        AppMapping {
            exact: Some("org.kde.kcalc"),
            contains: None,
            display_name: "Calculator",
        },
        AppMapping {
            exact: Some("qalculate"),
            contains: Some("qalculate"),
            display_name: "Calculator",
        },
        AppMapping {
            exact: Some("galculator"),
            contains: Some("galculator"),
            display_name: "Calculator",
        },
        AppMapping {
            exact: Some("calculatorapp"),
            contains: Some("calculatorapp"),
            display_name: "Calculator",
        },
        AppMapping {
            exact: Some("microsoft.windowscalculator"),
            contains: Some("windowscalculator"),
            display_name: "Calculator",
        },
        AppMapping {
            exact: Some("calculator"),
            contains: None,
            display_name: "Calculator",
        },
        // Our app
        AppMapping {
            exact: Some("zenith"),
            contains: None,
            display_name: "Zenith",
        },
        // Development Tools
        AppMapping {
            exact: None,
            contains: Some("opencode"),
            display_name: "OpenCode",
        },
    ]
});

/// Exact match lookup for common apps (faster path)
static EXACT_MATCH_MAP: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    let mut map = HashMap::new();
    for mapping in APP_MAPPINGS.iter() {
        if let Some(exact) = mapping.exact {
            map.insert(exact, mapping.display_name);
        }
    }
    map
});

/// Detection backend: 0 = unknown, 1 = wayland-hyprland, 2 = wayland-sway, 3 = x11
#[cfg(target_os = "linux")]
static DETECTION_BACKEND: AtomicU8 = AtomicU8::new(0);

/// Get the name of the currently active window (cross-platform)
///
/// On Linux, detects the session type and uses:
/// - Hyprland: `hyprctl activewindow -j`
/// - Sway: `swaymsg -t get_tree`
/// - X11 / KWin: `active-win-pos-rs`
///
/// On Windows/macOS, uses `active-win-pos-rs` directly.
#[allow(dead_code)]
pub fn get_active_window_name() -> Result<Option<String>, String> {
    Ok(get_active_window_info()?.map(|info| info.raw_name))
}

/// Get rich metadata for the currently active window (cross-platform).
pub fn get_active_window_info() -> Result<Option<ActiveWindowInfo>, String> {
    #[cfg(target_os = "linux")]
    {
        let backend = DETECTION_BACKEND.load(Ordering::Relaxed);
        match backend {
            0 => {
                // First call: detect which backend to use
                let is_wayland = std::env::var("WAYLAND_DISPLAY").is_ok()
                    || std::env::var("XDG_SESSION_TYPE").unwrap_or_default() == "wayland";

                if is_wayland {
                    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
                        .unwrap_or_default()
                        .to_lowercase();
                    if desktop.contains("hyprland") || which_exists("hyprctl") {
                        DETECTION_BACKEND.store(1, Ordering::Relaxed);
                        tracing::info!("Window detection: using Hyprland (hyprctl)");
                        return get_active_window_hyprland();
                    } else if desktop.contains("sway") || which_exists("swaymsg") {
                        DETECTION_BACKEND.store(2, Ordering::Relaxed);
                        tracing::info!("Window detection: using Sway (swaymsg)");
                        return get_active_window_sway();
                    }
                }
                // Fall through to X11 / KWin Wayland via active-win-pos-rs
                DETECTION_BACKEND.store(3, Ordering::Relaxed);
                tracing::info!("Window detection: using X11/Wayland (active-win-pos-rs)");
                get_active_window_x11()
            }
            1 => get_active_window_hyprland(),
            2 => get_active_window_sway(),
            _ => get_active_window_x11(),
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        get_active_window_x11()
    }
}

/// Check if a command exists on PATH
#[cfg(target_os = "linux")]
fn which_exists(cmd: &str) -> bool {
    std::process::Command::new("which")
        .arg(cmd)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn proc_process_info(pid: u32) -> (Option<String>, Option<String>) {
    let exe_path = std::fs::read_link(format!("/proc/{}/exe", pid))
        .ok()
        .map(|p| p.to_string_lossy().to_string());
    let comm = std::fs::read_to_string(format!("/proc/{}/comm", pid))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let stem = exe_path
        .as_deref()
        .and_then(|p| std::path::Path::new(p).file_stem())
        .and_then(|s| s.to_str())
        .map(|s| s.to_string())
        .or(comm);
    (stem, exe_path)
}

/// Hyprland: get active window via `hyprctl activewindow -j`
#[cfg(target_os = "linux")]
fn get_active_window_hyprland() -> Result<Option<ActiveWindowInfo>, String> {
    let output = std::process::Command::new("hyprctl")
        .args(["activewindow", "-j"])
        .output()
        .map_err(|e| format!("Failed to run hyprctl: {}", e))?;

    if !output.status.success() {
        return Ok(None);
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let json: serde_json::Value = serde_json::from_str(&stdout)
        .map_err(|e| format!("Failed to parse hyprctl JSON: {}", e))?;

    let class = json.get("class").and_then(|v| v.as_str()).unwrap_or("");
    let initial_class = json
        .get("initialClass")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let title = json.get("title").and_then(|v| v.as_str()).unwrap_or("");
    let address = json
        .get("address")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty());
    let pid = json
        .get("pid")
        .and_then(|v| v.as_i64())
        .and_then(|p| u32::try_from(p).ok())
        .filter(|&p| p > 0);

    let raw_name = if !class.is_empty() {
        class.to_string()
    } else if !initial_class.is_empty() {
        initial_class.to_string()
    } else if !title.is_empty() {
        title.to_string()
    } else {
        return Ok(None);
    };

    let (process_name, process_path) = pid.map(proc_process_info).unwrap_or((None, None));
    let app_name = match extract_app_name(&raw_name)
        .or_else(|| process_name.as_deref().and_then(extract_app_name))
    {
        Some(name) => name,
        None => return Ok(None),
    };

    Ok(Some(ActiveWindowInfo {
        app_name,
        raw_name,
        title: title.to_string(),
        process_name,
        process_path,
        pid,
        window_id: address,
    }))
}

/// Sway: get active window via `swaymsg -t get_tree`
#[cfg(target_os = "linux")]
fn get_active_window_sway() -> Result<Option<ActiveWindowInfo>, String> {
    let output = std::process::Command::new("swaymsg")
        .args(["-t", "get_tree"])
        .output()
        .map_err(|e| format!("Failed to run swaymsg: {}", e))?;

    if !output.status.success() {
        return Ok(None);
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let tree: serde_json::Value =
        serde_json::from_str(&stdout).map_err(|e| format!("Failed to parse sway tree: {}", e))?;

    Ok(find_sway_focused(&tree))
}

/// Recursively find the focused node in sway's tree
#[cfg(target_os = "linux")]
fn find_sway_focused(node: &serde_json::Value) -> Option<ActiveWindowInfo> {
    if node
        .get("focused")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        let app_id = node
            .get("app_id")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty());
        let xclass = node
            .get("window_properties")
            .and_then(|p| p.get("class"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty());
        let title = node.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let pid = node
            .get("pid")
            .and_then(|v| v.as_i64())
            .and_then(|p| u32::try_from(p).ok())
            .filter(|&p| p > 0);
        let window_id = node
            .get("id")
            .and_then(|v| v.as_i64())
            .map(|id| id.to_string());

        let raw_name = app_id
            .or(xclass)
            .or(if title.is_empty() { None } else { Some(title) })
            .map(|s| s.to_string());

        if let Some(raw_name) = raw_name {
            let (process_name, process_path) = pid.map(proc_process_info).unwrap_or((None, None));
            let app_name = extract_app_name(&raw_name)
                .or_else(|| process_name.as_deref().and_then(extract_app_name))?;
            return Some(ActiveWindowInfo {
                app_name,
                raw_name,
                title: title.to_string(),
                process_name,
                process_path,
                pid,
                window_id,
            });
        }
    }

    // Recurse into child nodes
    if let Some(nodes) = node.get("nodes").and_then(|v| v.as_array()) {
        for child in nodes {
            if let Some(result) = find_sway_focused(child) {
                return Some(result);
            }
        }
    }
    if let Some(nodes) = node.get("floating_nodes").and_then(|v| v.as_array()) {
        for child in nodes {
            if let Some(result) = find_sway_focused(child) {
                return Some(result);
            }
        }
    }

    None
}

/// X11 / Windows / macOS: use active-win-pos-rs
fn get_active_window_x11() -> Result<Option<ActiveWindowInfo>, String> {
    match get_active_window() {
        Ok(window) => {
            let process_path_str = window.process_path.to_string_lossy().to_string();
            let process_stem = window
                .process_path
                .file_stem()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string())
                .filter(|s| !s.is_empty());

            // Prefer the app_name (process name / window class / FileDescription), fall back to stem or title
            let raw_name = if !window.app_name.is_empty() {
                window.app_name
            } else if let Some(ref stem) = process_stem {
                stem.clone()
            } else if !window.title.is_empty() {
                window.title.clone()
            } else {
                return Ok(None);
            };

            // On Windows, strip the .exe / .EXE extension from raw names
            #[cfg(target_os = "windows")]
            let raw_name = if raw_name.to_lowercase().ends_with(".exe") {
                raw_name[..raw_name.len() - 4].to_string()
            } else {
                raw_name
            };

            let app_name = match canonical_app_name(&raw_name, process_stem.as_deref()) {
                Some(name) => name,
                None => return Ok(None),
            };

            let pid = u32::try_from(window.process_id).ok().filter(|&p| p > 0);
            let window_id = if window.window_id.is_empty() {
                None
            } else {
                Some(window.window_id)
            };

            Ok(Some(ActiveWindowInfo {
                app_name,
                raw_name,
                title: window.title,
                process_name: process_stem,
                process_path: if process_path_str.is_empty() {
                    None
                } else {
                    Some(process_path_str)
                },
                pid,
                window_id,
            }))
        }
        Err(e) => {
            // Log the first few failures so silent breakage is visible.
            // Use a counter to avoid spamming logs every second.
            use std::sync::atomic::{AtomicU32, Ordering};
            static FAIL_COUNT: AtomicU32 = AtomicU32::new(0);
            let count = FAIL_COUNT.fetch_add(1, Ordering::Relaxed);
            if count < 5 {
                tracing::warn!(
                    "get_active_window failed (occurrence {}): {:?}",
                    count + 1,
                    e
                );
            } else if count == 5 {
                tracing::warn!("get_active_window failed 5 times, suppressing further warnings");
            }
            Ok(None)
        }
    }
}

/// Resolve an application display/class name plus optional executable hint into
/// its canonical tracked app name.
pub fn canonical_app_name(raw: &str, exec_hint: Option<&str>) -> Option<String> {
    if let Some(stem) = exec_hint.and_then(exec_stem) {
        if let Some(mapped) = match_known_mapping(&stem) {
            return sanitize_app_name(mapped);
        }
    }
    extract_app_name(raw)
}

/// Check whether a rule name (from Focus blocklist or App Limits, which may be an
/// `InstalledApp.name` like "Google Chrome" or a tracked name like "Chrome") matches
/// the currently active window.
pub fn matches_app_rule(
    rule_name: &str,
    info: &ActiveWindowInfo,
    installed_apps: &[InstalledApp],
) -> bool {
    let rule_trimmed = rule_name.trim();
    if rule_trimmed.is_empty() {
        return false;
    }

    if rule_trimmed.eq_ignore_ascii_case(&info.app_name)
        || rule_trimmed.eq_ignore_ascii_case(&info.raw_name)
    {
        return true;
    }

    let rule_no_exe = rule_trimmed
        .strip_suffix(".exe")
        .or_else(|| rule_trimmed.strip_suffix(".EXE"))
        .unwrap_or(rule_trimmed);

    if let Some(ref proc_name) = info.process_name {
        if proc_name.eq_ignore_ascii_case(rule_no_exe) {
            return true;
        }
    }

    if let Some(canonical_rule) = canonical_app_name(rule_trimmed, None) {
        if canonical_rule.eq_ignore_ascii_case(&info.app_name) {
            return true;
        }
    }

    for app in installed_apps {
        let name_matches = app.name.eq_ignore_ascii_case(rule_trimmed)
            || app
                .tracked_name
                .as_deref()
                .is_some_and(|t| t.eq_ignore_ascii_case(rule_trimmed));
        if !name_matches {
            continue;
        }
        if let Some(ref tracked) = app.tracked_name {
            if tracked.eq_ignore_ascii_case(&info.app_name) {
                return true;
            }
        }
        if let Some(stem) = app.exec.as_deref().and_then(exec_stem) {
            if info
                .process_name
                .as_deref()
                .is_some_and(|p| p.eq_ignore_ascii_case(&stem))
            {
                return true;
            }
            if let Some(mapped) = match_known_mapping(&stem) {
                if mapped.eq_ignore_ascii_case(&info.app_name) {
                    return true;
                }
            }
        }
    }

    false
}

fn match_known_mapping(name: &str) -> Option<&'static str> {
    let lower = name.to_lowercase();
    if let Some(&display_name) = EXACT_MATCH_MAP.get(lower.as_str()) {
        return Some(display_name);
    }
    if lower.contains('.') {
        for segment in lower.split('.') {
            if segment.is_empty() {
                continue;
            }
            if let Some(&display_name) = EXACT_MATCH_MAP.get(segment) {
                return Some(display_name);
            }
            for mapping in APP_MAPPINGS.iter() {
                if let Some(pattern) = mapping.contains {
                    if segment.contains(pattern) {
                        return Some(mapping.display_name);
                    }
                }
            }
        }
    }
    for mapping in APP_MAPPINGS.iter() {
        if let Some(pattern) = mapping.contains {
            if lower.contains(pattern) {
                return Some(mapping.display_name);
            }
        }
    }
    None
}

/// Extract application name from window class or title
pub fn extract_app_name(window_name: &str) -> Option<String> {
    if window_name.is_empty() {
        return None;
    }

    // Normalize the name
    let name_lower = window_name.to_lowercase();

    // Ignore Zenith background binary and Windows system lock screen processes
    if name_lower == "zenith-dw"
        || name_lower == "lockapp"
        || name_lower == "logonui"
        || name_lower == "shellexperiencehost"
        || name_lower == "searchhost"
        || name_lower == "searchapp"
        || name_lower == "startmenuexperiencehost"
        || name_lower == "taskhostw"
        || name_lower == "dwm"
    {
        return None;
    }

    // Fast path: try exact match first (handles X11 class names like "firefox", "discord")
    if let Some(&display_name) = EXACT_MATCH_MAP.get(name_lower.as_str()) {
        return sanitize_app_name(display_name);
    }

    // Special case for VS Code (check window title pattern)
    if window_name.contains("- Code") {
        return sanitize_app_name("Visual Studio Code");
    }

    // Special case for Zenith (check window title)
    if window_name.contains("Zenith") {
        return sanitize_app_name("Zenith");
    }

    if let Some(display_name) = match_known_mapping(window_name) {
        return sanitize_app_name(display_name);
    }

    // Fallback: for reverse-DNS names, use the last segment capitalized
    // e.g. "Dev.zed.Zed" -> "Zed", "org.telegram.desktop" would already be caught above
    if window_name.contains('.') {
        let last = window_name.rsplit('.').next().unwrap_or(window_name);
        let app_name = capitalize_first(last);
        if app_name.len() < 2 {
            return None;
        }
        return sanitize_app_name(&app_name);
    }

    // Generic fallback: capitalize first letter
    let app_name = capitalize_first(window_name);

    if app_name.len() < 2 {
        None
    } else {
        sanitize_app_name(&app_name)
    }
}

/// Strip characters unsafe for DB storage from an app name
fn sanitize_app_name(name: &str) -> Option<String> {
    let sanitized: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-' || *c == '_' || *c == '.')
        .collect();
    if sanitized.is_empty() || sanitized.len() > 256 {
        None
    } else {
        Some(sanitized)
    }
}

/// Capitalize the first character of a string
fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_app_name_exact_matches() {
        assert_eq!(extract_app_name("firefox"), Some("Firefox".to_string()));
        assert_eq!(extract_app_name("discord"), Some("Discord".to_string()));
        assert_eq!(extract_app_name("spotify"), Some("Spotify".to_string()));
        assert_eq!(
            extract_app_name("code"),
            Some("Visual Studio Code".to_string())
        );
        assert_eq!(extract_app_name("zed"), Some("Zed".to_string()));
    }

    #[test]
    fn test_extract_app_name_contains_patterns() {
        assert_eq!(
            extract_app_name("Mozilla Firefox"),
            Some("Firefox".to_string())
        );
        assert_eq!(
            extract_app_name("alacritty-terminal"),
            Some("Alacritty".to_string())
        );
        assert_eq!(
            extract_app_name("org.telegram.desktop"),
            Some("Telegram".to_string())
        );
    }

    #[test]
    fn test_extract_app_name_wayland_reverse_dns() {
        // Wayland apps report reverse-DNS class names
        assert_eq!(
            extract_app_name("com.mitchellh.ghostty"),
            Some("Ghostty".to_string())
        );
        assert_eq!(
            extract_app_name("org.gnome.Nautilus"),
            Some("Files".to_string())
        );
        assert_eq!(extract_app_name("Dev.zed.Zed"), Some("Zed".to_string()));
        assert_eq!(
            extract_app_name("org.mozilla.firefox"),
            Some("Firefox".to_string())
        );
        assert_eq!(
            extract_app_name("com.spotify.Client"),
            Some("Spotify".to_string())
        );
        // Unknown reverse-DNS should use last segment
        assert_eq!(
            extract_app_name("com.example.MyApp"),
            Some("MyApp".to_string())
        );
    }

    #[test]
    fn test_extract_app_name_vscode_window_title() {
        assert_eq!(
            extract_app_name("main.rs - Zenith - Code"),
            Some("Visual Studio Code".to_string())
        );
    }

    #[test]
    fn test_extract_app_name_zenith() {
        assert_eq!(extract_app_name("Zenith"), Some("Zenith".to_string()));
    }

    #[test]
    fn test_extract_app_name_fallback() {
        // Unknown apps should have first letter capitalized
        assert_eq!(
            extract_app_name("unknownapp"),
            Some("Unknownapp".to_string())
        );
        assert_eq!(
            extract_app_name("myCustomApp"),
            Some("MyCustomApp".to_string())
        );
    }

    #[test]
    fn test_extract_app_name_empty() {
        assert_eq!(extract_app_name(""), None);
    }

    #[test]
    fn test_extract_app_name_excluded() {
        assert_eq!(extract_app_name("Zenith-dw"), None);
        assert_eq!(extract_app_name("zenith-dw"), None);
    }

    #[test]
    fn test_extract_app_name_single_char() {
        // Single character app names are rejected
        assert_eq!(extract_app_name("a"), None);
    }

    #[test]
    fn test_capitalize_first() {
        assert_eq!(capitalize_first("hello"), "Hello");
        assert_eq!(capitalize_first("HELLO"), "HELLO");
        assert_eq!(capitalize_first("hELLO"), "HELLO");
        assert_eq!(capitalize_first(""), "");
        assert_eq!(capitalize_first("a"), "A");
    }

    #[test]
    fn test_case_insensitive_matching() {
        assert_eq!(extract_app_name("FIREFOX"), Some("Firefox".to_string()));
        assert_eq!(extract_app_name("Firefox"), Some("Firefox".to_string()));
        assert_eq!(extract_app_name("DISCORD"), Some("Discord".to_string()));
    }

    #[test]
    fn test_browser_detection() {
        assert_eq!(
            extract_app_name("google-chrome"),
            Some("Chrome".to_string())
        );
        assert_eq!(extract_app_name("chromium"), Some("Chromium".to_string()));
        assert_eq!(extract_app_name("brave-browser"), Some("Brave".to_string()));
    }

    #[test]
    fn test_terminal_detection() {
        assert_eq!(extract_app_name("kitty"), Some("kitty".to_string()));
        assert_eq!(extract_app_name("ghostty"), Some("Ghostty".to_string()));
        assert_eq!(extract_app_name("foot"), Some("Foot".to_string()));
        assert_eq!(extract_app_name("wezterm-gui"), Some("WezTerm".to_string()));
    }

    #[test]
    fn test_sanitize_app_name_normal() {
        assert_eq!(sanitize_app_name("Firefox"), Some("Firefox".to_string()));
        assert_eq!(
            sanitize_app_name("Visual Studio Code"),
            Some("Visual Studio Code".to_string())
        );
        assert_eq!(
            sanitize_app_name("NotepadPlusPlus"),
            Some("NotepadPlusPlus".to_string())
        );
    }

    #[test]
    fn test_sanitize_app_name_strips_special_chars() {
        assert_eq!(sanitize_app_name("Notepad++"), Some("Notepad".to_string()));
        assert_eq!(
            sanitize_app_name("bash;rm -rf /"),
            Some("bashrm -rf ".to_string())
        );
    }

    #[test]
    fn test_sanitize_app_name_empty_after_strip() {
        assert_eq!(sanitize_app_name("+++;;;"), None);
    }

    #[test]
    fn test_sanitize_app_name_notepad_mapping() {
        assert_eq!(
            extract_app_name("notepad++"),
            Some("NotepadPlusPlus".to_string())
        );
    }

    #[test]
    fn test_windows_app_detection() {
        assert_eq!(
            extract_app_name("explorer"),
            Some("File Explorer".to_string())
        );
        assert_eq!(extract_app_name("cmd"), Some("Command Prompt".to_string()));
        assert_eq!(
            extract_app_name("powershell"),
            Some("PowerShell".to_string())
        );
    }

    #[test]
    fn test_canonical_app_name_with_exec_hint() {
        assert_eq!(
            canonical_app_name(
                "Google Chrome",
                Some(r"C:\Program Files\Google\Chrome\Application\chrome.exe")
            ),
            Some("Chrome".to_string())
        );
        assert_eq!(
            canonical_app_name("Mozilla Firefox", Some("/usr/bin/firefox")),
            Some("Firefox".to_string())
        );
        assert_eq!(
            canonical_app_name(
                "OBS Studio",
                Some(r"C:\Program Files\obs-studio\bin\64bit\obs64.exe")
            ),
            Some("OBS Studio".to_string())
        );
    }

    #[test]
    fn test_matches_app_rule_cross_platform() {
        let chrome_win = ActiveWindowInfo {
            app_name: "Chrome".to_string(),
            raw_name: "Google Chrome".to_string(),
            title: "Docs".to_string(),
            process_name: Some("chrome".to_string()),
            process_path: Some(
                r"C:\Program Files\Google\Chrome\Application\chrome.exe".to_string(),
            ),
            pid: Some(1234),
            window_id: Some("HWND(1)".to_string()),
        };
        let zoom_win = ActiveWindowInfo {
            app_name: "Zoom Workplace".to_string(),
            raw_name: "Zoom Workplace".to_string(),
            title: "Meeting".to_string(),
            process_name: Some("Zoom".to_string()),
            process_path: Some(r"C:\Users\me\AppData\Roaming\Zoom\bin\Zoom.exe".to_string()),
            pid: Some(5678),
            window_id: Some("HWND(2)".to_string()),
        };
        let installed = vec![InstalledApp {
            name: "Zoom Workplace (64-bit)".to_string(),
            exec: Some(r"C:\Users\me\AppData\Roaming\Zoom\bin\Zoom.exe".to_string()),
            icon: None,
            desktop_file: "zoom.lnk".to_string(),
            categories: vec![],
            tracked_name: Some("Zoom Workplace (64-bit)".to_string()),
        }];

        assert!(matches_app_rule("Google Chrome", &chrome_win, &installed));
        assert!(matches_app_rule("chrome", &chrome_win, &installed));
        assert!(matches_app_rule(
            "Zoom Workplace (64-bit)",
            &zoom_win,
            &installed
        ));
        assert!(!matches_app_rule("Discord", &chrome_win, &installed));
    }
}
