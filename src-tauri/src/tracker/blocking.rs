use crate::window_tracker::ActiveWindowInfo;
#[cfg(target_os = "linux")]
use std::process::Command;

/// Popup window title used by compositor rules and Win32 focus helpers.
pub const BLOCK_POPUP_TITLE: &str = "Zenith - App Blocked";

/// Helper to check if an app or executable name matches Zenith itself.
pub(super) fn is_self_app(app: &str) -> bool {
    let lower = app.trim().to_lowercase();
    let lower = lower.strip_suffix(".exe").unwrap_or(&lower);
    lower == "zenith" || lower == "zenith-dw" || lower == "limit-popup" || lower == "zenith_lib"
}

/// Immediately interrupt access to a blocked foreground window without destroying
/// unsaved work: minimize/defocus the target window and raise Zenith's block popup.
pub(super) fn enforce_block_interrupt(
    info: &ActiveWindowInfo,
    _app_handle: Option<&tauri::AppHandle>,
) {
    if info.pid == Some(std::process::id())
        || is_self_app(&info.app_name)
        || is_self_app(&info.raw_name)
        || info.process_name.as_deref().is_some_and(is_self_app)
    {
        return;
    }

    #[cfg(target_os = "windows")]
    {
        enforce_block_windows(info);
    }

    #[cfg(target_os = "linux")]
    {
        enforce_block_linux(info, _app_handle);
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = _app_handle;
    }
}

/// Close/quit a blocked application cleanly on the current platform.
pub(super) fn quit_app_native(
    app_name: &str,
    pid: Option<u32>,
    window_id: Option<&str>,
    process_name: Option<&str>,
    installed_exec_stem: Option<&str>,
) -> Result<(), String> {
    if is_self_app(app_name)
        || process_name.is_some_and(is_self_app)
        || installed_exec_stem.is_some_and(is_self_app)
    {
        tracing::warn!(app = %app_name, "Refusing to quit Zenith process");
        return Ok(());
    }

    #[cfg(target_os = "linux")]
    {
        quit_app_linux(app_name, pid, window_id, process_name, installed_exec_stem)
    }

    #[cfg(target_os = "windows")]
    {
        quit_app_windows(app_name, pid, window_id, process_name, installed_exec_stem)
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (pid, window_id, process_name, installed_exec_stem);
        Ok(())
    }
}

// ============================================================
// Linux implementation
// ============================================================

#[cfg(target_os = "linux")]
fn is_wayland_session() -> bool {
    std::env::var("WAYLAND_DISPLAY").is_ok()
        || std::env::var("XDG_SESSION_TYPE").unwrap_or_default() == "wayland"
}

#[cfg(any(target_os = "linux", test))]
pub(crate) struct HyprlandMonitorArea {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub scale: f64,
    pub reserved_top: i32,
    pub reserved_left: i32,
    pub reserved_right: i32,
}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn compute_hyprland_hud_coords(
    monitor: &HyprlandMonitorArea,
    hud_width: f64,
    top_margin: f64,
) -> Option<(i32, i32)> {
    if monitor.width <= 0
        || monitor.height <= 0
        || !monitor.scale.is_finite()
        || monitor.scale <= 0.0
        || !hud_width.is_finite()
        || !top_margin.is_finite()
    {
        return None;
    }

    let logical_width = f64::from(monitor.width) / monitor.scale;
    let logical_height = f64::from(monitor.height) / monitor.scale;
    let left = f64::from(monitor.reserved_left.max(0));
    let right = f64::from(monitor.reserved_right.max(0));
    let top = f64::from(monitor.reserved_top.max(0));
    let hud_w = hud_width.max(0.0);
    let margin = top_margin.max(0.0);

    let usable_width = (logical_width - left - right).max(0.0);
    let x = f64::from(monitor.x) + left + ((usable_width - hud_w) / 2.0).max(0.0);
    let y = f64::from(monitor.y)
        + top.min(logical_height)
        + margin.min((logical_height - top).max(0.0));

    Some((x.round() as i32, y.round() as i32))
}

#[cfg(any(target_os = "linux", test))]
fn select_hyprland_hud_coords(
    client_monitor_id: Option<i64>,
    monitors: &[serde_json::Value],
) -> Option<(i32, i32)> {
    let monitor = client_monitor_id
        .and_then(|id| {
            monitors
                .iter()
                .find(|m| m.get("id").and_then(|v| v.as_i64()) == Some(id))
        })
        .or_else(|| {
            monitors
                .iter()
                .find(|m| m.get("focused").and_then(|v| v.as_bool()).unwrap_or(false))
        })?;

    let mon_x = monitor
        .get("x")
        .and_then(|v| v.as_i64())
        .and_then(|v| i32::try_from(v).ok())?;
    let mon_y = monitor
        .get("y")
        .and_then(|v| v.as_i64())
        .and_then(|v| i32::try_from(v).ok())?;
    let mon_width = monitor
        .get("width")
        .and_then(|v| v.as_i64())
        .and_then(|v| i32::try_from(v).ok())?;
    let mon_height = monitor
        .get("height")
        .and_then(|v| v.as_i64())
        .and_then(|v| i32::try_from(v).ok())?;
    let scale = monitor.get("scale").and_then(|v| v.as_f64()).unwrap_or(1.0);
    let reserved = monitor.get("reserved").and_then(|v| v.as_array());
    let reserved_left = reserved
        .and_then(|r| r.first())
        .and_then(|v| v.as_i64())
        .and_then(|v| i32::try_from(v).ok())
        .unwrap_or(0);
    let reserved_top = reserved
        .and_then(|r| r.get(1))
        .and_then(|v| v.as_i64())
        .and_then(|v| i32::try_from(v).ok())
        .unwrap_or(0);
    let reserved_right = reserved
        .and_then(|r| r.get(2))
        .and_then(|v| v.as_i64())
        .and_then(|v| i32::try_from(v).ok())
        .unwrap_or(0);

    compute_hyprland_hud_coords(
        &HyprlandMonitorArea {
            x: mon_x,
            y: mon_y,
            width: mon_width,
            height: mon_height,
            scale,
            reserved_top,
            reserved_left,
            reserved_right,
        },
        crate::popup_manager::HUD_WIDTH,
        crate::popup_manager::HUD_TOP_MARGIN,
    )
}

#[cfg(target_os = "linux")]
fn hyprland_hud_coords_for_client(client: &serde_json::Value) -> Option<(i32, i32)> {
    let output = Command::new("hyprctl")
        .args(["monitors", "-j"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let monitors = serde_json::from_str::<Vec<serde_json::Value>>(&stdout).ok()?;
    let client_monitor_id = client.get("monitor").and_then(|v| v.as_i64());
    select_hyprland_hud_coords(client_monitor_id, &monitors)
}

#[cfg(target_os = "linux")]
fn enforce_block_linux(info: &ActiveWindowInfo, _app_handle: Option<&tauri::AppHandle>) {
    if is_wayland_session() {
        if which_cmd("hyprctl").unwrap_or(false) {
            if let Ok(output) = Command::new("hyprctl").args(["clients", "-j"]).output() {
                if output.status.success() {
                    let stdout = String::from_utf8_lossy(&output.stdout);
                    if let Ok(clients) = serde_json::from_str::<Vec<serde_json::Value>>(&stdout) {
                        for client in &clients {
                            let title = client.get("title").and_then(|v| v.as_str()).unwrap_or("");
                            if title == BLOCK_POPUP_TITLE {
                                if let Some(addr) = client.get("address").and_then(|v| v.as_str()) {
                                    let target = format!("address:{}", addr);
                                    let is_floating = client
                                        .get("floating")
                                        .and_then(|v| v.as_bool())
                                        .unwrap_or(false);
                                    if !is_floating {
                                        let _ = Command::new("hyprctl")
                                            .args(["dispatch", "setfloating", &target])
                                            .output();
                                        let resize_arg = format!(
                                            "exact {} {},{}",
                                            crate::popup_manager::HUD_WIDTH.round() as i32,
                                            crate::popup_manager::HUD_HEIGHT.round() as i32,
                                            target
                                        );
                                        let _ = Command::new("hyprctl")
                                            .args(["dispatch", "resizewindowpixel", &resize_arg])
                                            .output();
                                        if let Some((x, y)) = hyprland_hud_coords_for_client(client)
                                        {
                                            let move_arg = format!("exact {} {},{}", x, y, target);
                                            let _ = Command::new("hyprctl")
                                                .args(["dispatch", "movewindowpixel", &move_arg])
                                                .output();
                                        }
                                    }
                                    let is_pinned = client
                                        .get("pinned")
                                        .and_then(|v| v.as_bool())
                                        .unwrap_or(false);
                                    if !is_pinned {
                                        let _ = Command::new("hyprctl")
                                            .args(["dispatch", "pin", &target])
                                            .output();
                                    }
                                    let _ = Command::new("hyprctl")
                                        .args(["dispatch", "focuswindow", &target])
                                        .output();
                                }
                            }
                        }
                    }
                }
            }
            return;
        }

        if which_cmd("swaymsg").unwrap_or(false) {
            let criteria = format!("[title=\"^{}$\"]", BLOCK_POPUP_TITLE);
            let _ = Command::new("swaymsg")
                .args([
                    &criteria,
                    "floating enable, sticky enable, border none, focus",
                ])
                .output();
            return;
        }
    }

    // X11: minimize the blocked window immediately so user cannot keep interacting with it
    if let Some(ref wid) = info.window_id {
        if which_cmd("xdotool").unwrap_or(false) {
            let _ = Command::new("xdotool")
                .args(["windowminimize", wid])
                .output();
        } else if which_cmd("wmctrl").unwrap_or(false) {
            let _ = Command::new("wmctrl")
                .args(["-i", "-r", wid, "-b", "add,hidden"])
                .output();
        }
    }
}

#[cfg(target_os = "linux")]
fn linux_process_candidates(
    app_name: &str,
    process_name: Option<&str>,
    installed_exec_stem: Option<&str>,
) -> Vec<String> {
    let app_lower = app_name.to_lowercase();
    let mut targets = Vec::new();

    if let Some(p) = process_name {
        targets.push(p.to_string());
    }
    if let Some(s) = installed_exec_stem {
        targets.push(s.to_string());
    }
    targets.push(app_name.to_string());
    targets.push(app_lower.clone());

    match app_lower.as_str() {
        "visual studio code" | "code" => {
            targets.extend(["code".into(), "code-oss".into()]);
        }
        "chrome" | "google chrome" | "google-chrome" => {
            targets.extend([
                "chrome".into(),
                "google-chrome".into(),
                "google-chrome-stable".into(),
            ]);
        }
        "chromium" => {
            targets.extend(["chromium".into(), "chromium-browser".into()]);
        }
        "brave" | "brave browser" | "brave-browser" => {
            targets.extend(["brave".into(), "brave-browser".into()]);
        }
        "firefox" | "mozilla firefox" => {
            targets.extend(["firefox".into(), "firefox-esr".into(), "firefox-bin".into()]);
        }
        "microsoft edge" | "edge" => {
            targets.extend(["msedge".into(), "microsoft-edge".into()]);
        }
        "zen browser" | "zen" => {
            targets.extend(["zen-alpha".into(), "zen-bin".into(), "zen".into()]);
        }
        "vscodium" => {
            targets.extend(["vscodium".into(), "codium".into()]);
        }
        "sublime text" => {
            targets.extend(["sublime_text".into(), "subl".into()]);
        }
        "telegram" | "telegram desktop" => {
            targets.extend([
                "telegram-desktop".into(),
                "Telegram".into(),
                "telegram".into(),
            ]);
        }
        "discord" => {
            targets.extend([
                "Discord".into(),
                "discord".into(),
                "vesktop".into(),
                "webcord".into(),
            ]);
        }
        "obs studio" | "obs" => {
            targets.extend(["obs".into()]);
        }
        "slack" => targets.push("slack".into()),
        "spotify" => targets.push("spotify".into()),
        _ => {}
    }

    if app_lower.contains(' ') {
        targets.push(app_lower.replace(' ', "-"));
        targets.push(app_lower.replace(' ', ""));
        targets.push(app_lower.replace(' ', "_"));
    }

    // Deduplicate and strictly reject anything matching Zenith
    let mut unique = Vec::new();
    for t in targets {
        let trimmed = t.trim();
        let tl = trimmed.to_lowercase();
        if trimmed.is_empty() || is_self_app(trimmed) || tl.contains("zenith") {
            continue;
        }
        if !unique.iter().any(|u: &String| u == trimmed) {
            unique.push(trimmed.to_string());
        }
    }
    unique
}

#[cfg(target_os = "linux")]
fn quit_app_linux(
    app_name: &str,
    pid: Option<u32>,
    window_id: Option<&str>,
    process_name: Option<&str>,
    installed_exec_stem: Option<&str>,
) -> Result<(), String> {
    let app_lower = app_name.to_lowercase();

    // 1. Wayland window close (Hyprland / Sway)
    if is_wayland_session() {
        if which_cmd("hyprctl").unwrap_or(false) {
            if let Some(addr) = window_id.filter(|id| id.starts_with("0x")) {
                let _ = Command::new("hyprctl")
                    .args(["dispatch", "closewindow", &format!("address:{}", addr)])
                    .output();
            }
            if let Ok(output) = Command::new("hyprctl").args(["clients", "-j"]).output() {
                if output.status.success() {
                    let stdout = String::from_utf8_lossy(&output.stdout);
                    if let Ok(clients) = serde_json::from_str::<Vec<serde_json::Value>>(&stdout) {
                        for client in &clients {
                            let class = client.get("class").and_then(|v| v.as_str()).unwrap_or("");
                            let title = client.get("title").and_then(|v| v.as_str()).unwrap_or("");
                            let initial_class = client
                                .get("initialClass")
                                .and_then(|v| v.as_str())
                                .unwrap_or("");
                            if is_self_app(class) || title == BLOCK_POPUP_TITLE {
                                continue;
                            }
                            if class.to_lowercase().contains(&app_lower)
                                || initial_class.to_lowercase().contains(&app_lower)
                                || process_name.is_some_and(|p| class.eq_ignore_ascii_case(p))
                            {
                                if let Some(addr) = client.get("address").and_then(|v| v.as_str()) {
                                    let _ = Command::new("hyprctl")
                                        .args([
                                            "dispatch",
                                            "closewindow",
                                            &format!("address:{}", addr),
                                        ])
                                        .output();
                                }
                            }
                        }
                    }
                }
            }
        }

        if which_cmd("swaymsg").unwrap_or(false) {
            if let Some(con_id) = window_id {
                let _ = Command::new("swaymsg")
                    .args([format!("[con_id={}]", con_id).as_str(), "kill"])
                    .output();
            }
            let escaped = regex_escape_literal(app_name);
            let _ = Command::new("swaymsg")
                .args([format!("[app_id=\"(?i){}\"]", escaped).as_str(), "kill"])
                .output();
            let _ = Command::new("swaymsg")
                .args([format!("[class=\"(?i){}\"]", escaped).as_str(), "kill"])
                .output();
        }
    }

    // 2. X11 graceful window close
    if let Some(wid) = window_id {
        if which_cmd("xdotool").unwrap_or(false) {
            let _ = Command::new("xdotool").args(["windowclose", wid]).output();
        }
        if which_cmd("wmctrl").unwrap_or(false) {
            let _ = Command::new("wmctrl").args(["-i", "-c", wid]).output();
        }
    }

    // 3. Exact PID termination (SIGTERM then SIGKILL if still alive)
    if let Some(target_pid) = pid.filter(|&p| p > 1 && p != std::process::id()) {
        let comm = std::fs::read_to_string(format!("/proc/{}/comm", target_pid))
            .unwrap_or_default()
            .trim()
            .to_lowercase();
        if !comm.is_empty() && !is_self_app(&comm) && !comm.contains("zenith") {
            let pid_str = target_pid.to_string();
            let _ = Command::new("kill").args(["-TERM", &pid_str]).output();
            std::thread::sleep(std::time::Duration::from_millis(250));
            if std::path::Path::new(&format!("/proc/{}", target_pid)).exists() {
                let _ = Command::new("kill").args(["-KILL", &pid_str]).output();
            }
        }
    }

    // 4. Exact binary name termination for multi-process apps (never pkill -f!)
    let targets = linux_process_candidates(app_name, process_name, installed_exec_stem);
    for target in &targets {
        let _ = Command::new("pkill").args(["-TERM", "-x", target]).output();
    }
    std::thread::sleep(std::time::Duration::from_millis(150));
    for target in &targets {
        let _ = Command::new("pkill").args(["-KILL", "-x", target]).output();
    }

    Ok(())
}

#[cfg(target_os = "linux")]
fn regex_escape_literal(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if "\\.^$|?*+()[]{}".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(target_os = "linux")]
fn which_cmd(cmd: &str) -> Result<bool, String> {
    std::process::Command::new("which")
        .arg(cmd)
        .output()
        .map(|o| o.status.success())
        .map_err(|e| format!("Failed to check for {}: {}", cmd, e))
}

// ============================================================
// Windows implementation
// ============================================================

#[cfg(target_os = "windows")]
const WINDOWS_EXE_ALIASES: &[(&str, &str)] = &[
    ("visual studio code", "Code"),
    ("code", "Code"),
    ("google chrome", "chrome"),
    ("chrome", "chrome"),
    ("mozilla firefox", "firefox"),
    ("firefox", "firefox"),
    ("microsoft edge", "msedge"),
    ("edge", "msedge"),
    ("windows terminal", "WindowsTerminal"),
    ("notepad++", "notepad++"),
    ("notepadplusplus", "notepad++"),
    ("sublime text", "sublime_text"),
    ("slack", "slack"),
    ("spotify", "Spotify"),
    ("discord", "Discord"),
    ("steam", "steam"),
    ("brave", "brave"),
    ("brave browser", "brave"),
    ("vscodium", "codium"),
    ("zed", "zed"),
    ("telegram", "Telegram"),
    ("telegram desktop", "Telegram"),
    ("vlc", "vlc"),
    ("vlc media player", "vlc"),
    ("obs studio", "obs64"),
    ("cursor", "Cursor"),
    ("whatsapp", "WhatsApp"),
];

#[cfg(target_os = "windows")]
fn enforce_block_windows(info: &ActiveWindowInfo) {
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, BringWindowToTop, EnumWindows, FindWindowW, GetForegroundWindow,
        GetWindowThreadProcessId, IsWindowVisible, SetForegroundWindow, SetWindowPos, ShowWindow,
        ASFW_ANY, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_MINIMIZE, SW_RESTORE,
    };

    unsafe {
        // 1. Minimize all visible top-level windows belonging to the blocked process
        if let Some(target_pid) = info.pid.filter(|&p| p != std::process::id()) {
            struct EnumCtx {
                target_pid: u32,
            }
            unsafe extern "system" fn enum_minimize(hwnd: HWND, lparam: LPARAM) -> BOOL {
                let ctx = &*(lparam as *const EnumCtx);
                if IsWindowVisible(hwnd) != 0 {
                    let mut win_pid: u32 = 0;
                    GetWindowThreadProcessId(hwnd, &mut win_pid);
                    if win_pid == ctx.target_pid {
                        ShowWindow(hwnd, SW_MINIMIZE);
                    }
                }
                1
            }
            let ctx = EnumCtx { target_pid };
            EnumWindows(Some(enum_minimize), &ctx as *const EnumCtx as LPARAM);
        }

        // Also check foreground window in case UWP/child process ownership differs
        let fg = GetForegroundWindow();
        if !fg.is_null() {
            let mut fg_pid: u32 = 0;
            GetWindowThreadProcessId(fg, &mut fg_pid);
            if fg_pid != std::process::id() && info.pid == Some(fg_pid) {
                ShowWindow(fg, SW_MINIMIZE);
            }
        }

        // 2. Force-focus our popup window if it already exists (overcomes Windows foreground lock)
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let wide_title: Vec<u16> = BLOCK_POPUP_TITLE
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let popup_hwnd = FindWindowW(std::ptr::null(), wide_title.as_ptr());
        if !popup_hwnd.is_null() {
            let current_fg = GetForegroundWindow();
            let cur_tid = GetCurrentThreadId();
            let fg_tid = if !current_fg.is_null() {
                GetWindowThreadProcessId(current_fg, std::ptr::null_mut())
            } else {
                0
            };
            if fg_tid != 0 && fg_tid != cur_tid {
                AttachThreadInput(cur_tid, fg_tid, 1);
            }
            ShowWindow(popup_hwnd, SW_RESTORE);
            SetWindowPos(
                popup_hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
            BringWindowToTop(popup_hwnd);
            SetForegroundWindow(popup_hwnd);
            if fg_tid != 0 && fg_tid != cur_tid {
                AttachThreadInput(cur_tid, fg_tid, 0);
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn quit_app_windows(
    app_name: &str,
    pid: Option<u32>,
    _window_id: Option<&str>,
    process_name: Option<&str>,
    installed_exec_stem: Option<&str>,
) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
    };

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    // 1. Send graceful WM_CLOSE to all windows owned by the active PID
    if let Some(target_pid) = pid.filter(|&p| p != std::process::id()) {
        unsafe {
            struct CloseCtx {
                target_pid: u32,
            }
            unsafe extern "system" fn enum_close(hwnd: HWND, lparam: LPARAM) -> BOOL {
                let ctx = &*(lparam as *const CloseCtx);
                let mut win_pid: u32 = 0;
                GetWindowThreadProcessId(hwnd, &mut win_pid);
                if win_pid == ctx.target_pid {
                    PostMessageW(hwnd, WM_CLOSE, 0, 0);
                }
                1
            }
            let ctx = CloseCtx { target_pid };
            EnumWindows(Some(enum_close), &ctx as *const CloseCtx as LPARAM);
        }

        std::thread::sleep(std::time::Duration::from_millis(250));
        let pid_str = target_pid.to_string();
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid_str])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }

    // 2. Also close/terminate sibling processes by exact executable name (Chrome, Discord, etc.)
    let app_lower = app_name.to_lowercase();
    let mut exe_candidates: Vec<String> = Vec::new();
    if let Some(p) = process_name {
        exe_candidates.push(p.to_string());
    }
    if let Some(s) = installed_exec_stem {
        exe_candidates.push(s.to_string());
    }
    if let Some(&(_, alias)) = WINDOWS_EXE_ALIASES
        .iter()
        .find(|(d, _)| *d == app_lower.as_str())
    {
        exe_candidates.push(alias.to_string());
    }
    exe_candidates.push(app_name.to_string());

    let mut seen = Vec::new();
    for raw_exe in exe_candidates {
        let trimmed = raw_exe.trim();
        let clean = trimmed
            .strip_suffix(".exe")
            .or_else(|| trimmed.strip_suffix(".EXE"))
            .unwrap_or(trimmed);
        if clean.is_empty() || is_self_app(clean) || clean.to_lowercase().contains("zenith") {
            continue;
        }
        if seen.iter().any(|s: &String| s.eq_ignore_ascii_case(clean)) {
            continue;
        }
        seen.push(clean.to_string());
        let exe_full = format!("{}.exe", clean);
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/IM", &exe_full])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn self_app_detection_blocks_zenith_variants() {
        assert!(is_self_app("Zenith"));
        assert!(is_self_app("zenith.exe"));
        assert!(is_self_app("zenith-dw"));
        assert!(is_self_app("limit-popup"));
        assert!(!is_self_app("zen"));
        assert!(!is_self_app("Zen Browser"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_candidates_never_include_zenith() {
        let candidates = linux_process_candidates("Zen Browser", Some("zen-bin"), Some("zen"));
        assert!(candidates
            .iter()
            .all(|c| !c.to_lowercase().contains("zenith")));
        assert!(candidates.contains(&"zen-bin".to_string()));
        assert!(candidates.contains(&"zen".to_string()));
    }

    #[test]
    fn hyprland_hud_coords_handle_scale_and_reserved_bars() {
        assert_eq!(
            compute_hyprland_hud_coords(
                &HyprlandMonitorArea {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1080,
                    scale: 1.0,
                    reserved_top: 28,
                    reserved_left: 0,
                    reserved_right: 0,
                },
                440.0,
                20.0,
            ),
            Some((740, 48))
        );

        assert_eq!(
            compute_hyprland_hud_coords(
                &HyprlandMonitorArea {
                    x: 1920,
                    y: 0,
                    width: 3840,
                    height: 2160,
                    scale: 2.0,
                    reserved_top: 32,
                    reserved_left: 80,
                    reserved_right: 0,
                },
                440.0,
                20.0,
            ),
            Some((2700, 52))
        );

        assert_eq!(
            compute_hyprland_hud_coords(
                &HyprlandMonitorArea {
                    x: -1920,
                    y: -100,
                    width: 1920,
                    height: 1080,
                    scale: 1.0,
                    reserved_top: 24,
                    reserved_left: 0,
                    reserved_right: 40,
                },
                440.0,
                20.0,
            ),
            Some((-1200, -56))
        );
    }

    #[test]
    fn hyprland_hud_coords_reject_invalid_monitor_geometry() {
        let base = HyprlandMonitorArea {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
            scale: 1.0,
            reserved_top: 0,
            reserved_left: 0,
            reserved_right: 0,
        };
        assert_eq!(
            compute_hyprland_hud_coords(&HyprlandMonitorArea { width: 0, ..base }, 440.0, 20.0,),
            None
        );
        assert_eq!(
            compute_hyprland_hud_coords(&HyprlandMonitorArea { height: 0, ..base }, 440.0, 20.0,),
            None
        );
        assert_eq!(
            compute_hyprland_hud_coords(&HyprlandMonitorArea { scale: 0.0, ..base }, 440.0, 20.0,),
            None
        );
        assert_eq!(
            compute_hyprland_hud_coords(
                &HyprlandMonitorArea {
                    scale: -2.0,
                    ..base
                },
                440.0,
                20.0,
            ),
            None
        );
    }

    #[test]
    fn hyprland_monitor_selection_prefers_client_monitor_then_focused() {
        let monitors = vec![
            serde_json::json!({
                "id": 0,
                "x": 0,
                "y": 0,
                "width": 1920,
                "height": 1080,
                "scale": 1.0,
                "reserved": [0, 30, 0, 0],
                "focused": true
            }),
            serde_json::json!({
                "id": 1,
                "x": 1920,
                "y": 0,
                "width": 3840,
                "height": 2160,
                "scale": 2.0,
                "reserved": [0, 40, 0, 0],
                "focused": false
            }),
        ];

        assert_eq!(
            select_hyprland_hud_coords(Some(1), &monitors),
            Some((2660, 60))
        );
        assert_eq!(
            select_hyprland_hud_coords(Some(99), &monitors),
            Some((740, 50))
        );
        assert_eq!(select_hyprland_hud_coords(None, &monitors), Some((740, 50)));
    }
}
