#[cfg(target_os = "linux")]
use std::process::Command;

/// Helper to check if an app name matches Zenith itself
pub(super) fn is_self_app(app: &str) -> bool {
    let lower = app.to_lowercase();
    lower == "zenith" || lower == "zenith-dw" || lower == "limit-popup"
}

/// Linux-specific app blocking with multiple strategies.
#[cfg(target_os = "linux")]
pub(super) fn block_app_linux(app_lower: &str, app_original: &str) -> Result<(), String> {
    let is_wayland = std::env::var("WAYLAND_DISPLAY").is_ok()
        || std::env::var("XDG_SESSION_TYPE").unwrap_or_default() == "wayland";

    // 1. Wayland window closing strategies (Hyprland / Sway)
    if is_wayland {
        if let Ok(true) = which_cmd("hyprctl") {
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
                            if class.to_lowercase().contains(app_lower)
                                || title.to_lowercase().contains(app_lower)
                                || initial_class.to_lowercase().contains(app_lower)
                            {
                                let address = client
                                    .get("address")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or(class);
                                let _ = Command::new("hyprctl")
                                    .args([
                                        "dispatch",
                                        "closewindow",
                                        &format!("address:{}", address),
                                    ])
                                    .output();
                                let _ = Command::new("hyprctl")
                                    .args(["dispatch", "closewindow", class])
                                    .output();
                            }
                        }
                    }
                }
            }
        }

        if let Ok(true) = which_cmd("swaymsg") {
            let _ = Command::new("swaymsg")
                .args([format!("[class=\"(?i){}\"]", app_original).as_str(), "kill"])
                .output();
            let _ = Command::new("swaymsg")
                .args([format!("[title=\"(?i){}\"]", app_original).as_str(), "kill"])
                .output();
        }
    }

    // 2. X11 window closing strategies (wmctrl / xdotool)
    if let Ok(output) = Command::new("wmctrl").args(["-l"]).output() {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for line in stdout.lines() {
                let parts: Vec<&str> = line.splitn(4, ' ').collect();
                if parts.len() >= 4 {
                    let window_id = parts[0];
                    let title = parts[3];
                    if title.to_lowercase().contains(app_lower) {
                        let _ = Command::new("wmctrl")
                            .args(["-i", "-c", window_id])
                            .output();
                    }
                }
            }
        }
    }

    if let Ok(output) = Command::new("xdotool")
        .args(["search", "--name", &format!("(?i){}", app_lower)])
        .output()
    {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for window_id in stdout.trim().lines() {
                if !window_id.is_empty() {
                    let _ = Command::new("xdotool")
                        .args(["windowclose", window_id])
                        .output();
                }
            }
        }
    }

    if let Ok(output) = Command::new("xdotool")
        .args(["search", "--class", &format!("(?i){}", app_lower)])
        .output()
    {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for window_id in stdout.trim().lines() {
                if !window_id.is_empty() {
                    let _ = Command::new("xdotool")
                        .args(["windowclose", window_id])
                        .output();
                }
            }
        }
    }

    // 3. Process termination candidates
    let mut targets = vec![app_original.to_string(), app_lower.to_string()];

    // Add candidates based on known app mappings
    match app_lower {
        "visual studio code" | "code" => {
            targets.push("code".to_string());
            targets.push("code-oss".to_string());
        }
        "chrome" | "google chrome" | "google-chrome" => {
            targets.push("chrome".to_string());
            targets.push("google-chrome".to_string());
            targets.push("google-chrome-stable".to_string());
        }
        "chromium" => {
            targets.push("chromium".to_string());
            targets.push("chromium-browser".to_string());
        }
        "brave" | "brave browser" | "brave-browser" => {
            targets.push("brave".to_string());
            targets.push("brave-browser".to_string());
        }
        "firefox" | "mozilla firefox" => {
            targets.push("firefox".to_string());
            targets.push("firefox-esr".to_string());
        }
        "microsoft edge" | "edge" => {
            targets.push("msedge".to_string());
            targets.push("microsoft-edge".to_string());
        }
        "zen browser" | "zen" => {
            targets.push("zen-alpha".to_string());
            targets.push("zen".to_string());
        }
        "vscodium" => {
            targets.push("vscodium".to_string());
            targets.push("codium".to_string());
        }
        "sublime text" => {
            targets.push("sublime_text".to_string());
            targets.push("subl".to_string());
        }
        "telegram" => {
            targets.push("telegram-desktop".to_string());
            targets.push("telegram".to_string());
        }
        "discord" => {
            targets.push("discord".to_string());
            targets.push("vesktop".to_string());
            targets.push("webcord".to_string());
        }
        "slack" => {
            targets.push("slack".to_string());
        }
        "spotify" => {
            targets.push("spotify".to_string());
        }
        _ => {}
    }

    if app_lower.contains(' ') {
        targets.push(app_lower.replace(' ', "-"));
        targets.push(app_lower.replace(' ', ""));
        targets.push(app_lower.replace(' ', "_"));
    }

    // De-duplicate targets and remove any that match "zenith"
    targets.retain(|t| {
        let t_lower = t.to_lowercase();
        !t_lower.is_empty() && t_lower != "zenith" && t_lower != "zenith-dw"
    });

    for target in &targets {
        // Try pkill -9 -x (exact process name)
        let _ = Command::new("pkill").args(["-9", "-x", target]).output();

        // Try pkill -9 -f (case insensitive full command line pattern)
        let _ = Command::new("pkill")
            .args(["-9", "-f", &format!("(?i){}", target)])
            .output();

        // Try killall -9
        let _ = Command::new("killall").args(["-9", target]).output();
    }

    Ok(())
}

#[cfg(target_os = "linux")]
fn which_cmd(cmd: &str) -> Result<bool, String> {
    std::process::Command::new("which")
        .arg(cmd)
        .output()
        .map(|o| o.status.success())
        .map_err(|e| format!("Failed to check for {}: {}", cmd, e))
}
