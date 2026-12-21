#[cfg(target_os = "linux")]
use super::IDLE_THRESHOLD_SECONDS;

/// Get user idle time in seconds, cross-platform.
///
/// - Linux (X11): uses `user-idle` crate (requires libxss)
/// - Linux (Wayland): uses logind DBus IdleHint for idle detection
/// - Windows/macOS: uses `user-idle` crate natively
pub(super) fn get_idle_seconds() -> u64 {
    #[cfg(target_os = "linux")]
    {
        let is_wayland = std::env::var("WAYLAND_DISPLAY").is_ok()
            || std::env::var("XDG_SESSION_TYPE").unwrap_or_default() == "wayland";
        if is_wayland {
            return get_idle_seconds_wayland();
        }
    }

    match user_idle::UserIdle::get_time() {
        Ok(idle) => idle.as_seconds(),
        Err(e) => {
            tracing::trace!("Failed to get idle time: {}", e);
            0
        }
    }
}

/// Wayland idle detection via logind DBus IdleHint.
///
/// Calls `busctl` to get `IdleSinceHint` (monotonic timestamp in microseconds)
/// and falls back to `IdleHint` boolean if the timestamp approach fails.
#[cfg(target_os = "linux")]
fn get_idle_seconds_wayland() -> u64 {
    use std::process::Command;
    use std::time::SystemTime;

    // First try: get IdleSinceHint (microseconds since epoch of idle start)
    if let Ok(output) = Command::new("busctl")
        .args([
            "--user",
            "get-property",
            "org.freedesktop.login1",
            "/org/freedesktop/login1/session/auto",
            "org.freedesktop.login1.Session",
            "IdleSinceHint",
        ])
        .output()
    {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            // Output format: "t <microseconds>\n"
            if let Some(value) = stdout.trim().strip_prefix("t ") {
                if let Ok(idle_since_us) = value.parse::<u64>() {
                    if idle_since_us == 0 {
                        // 0 means not idle
                        return 0;
                    }
                    // Convert to seconds since epoch and compare to now
                    if let Ok(now) = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH) {
                        let now_us = now.as_micros() as u64;
                        if now_us > idle_since_us {
                            return (now_us - idle_since_us) / 1_000_000;
                        }
                    }
                }
            }
        }
    }

    // Fallback: just check the boolean IdleHint
    if let Ok(output) = Command::new("busctl")
        .args([
            "--user",
            "get-property",
            "org.freedesktop.login1",
            "/org/freedesktop/login1/session/auto",
            "org.freedesktop.login1.Session",
            "IdleHint",
        ])
        .output()
    {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            // Output format: "b true\n" or "b false\n"
            if stdout.contains("true") {
                // We know user is idle but don't know for how long.
                // Return the threshold + 1 to trigger idle detection.
                return IDLE_THRESHOLD_SECONDS + 1;
            }
            return 0;
        }
    }

    // If all methods fail, assume active (conservative - better to over-track than miss data)
    tracing::trace!("Wayland idle detection failed, assuming active");
    0
}
