#[cfg(target_os = "linux")]
use std::process::Command;

/// Send a desktop notification using platform-native tools.
///
/// This provides a cross-platform notification fallback that works
/// without requiring a Tauri AppHandle (e.g., in background mode).
///
/// - Linux: uses `notify-send` (libnotify)
/// - Windows: uses native Win32 `Shell_NotifyIconW` toast/balloon notifications
/// - macOS: uses `osascript` display notification
pub fn send_notification(title: &str, body: &str) -> bool {
    send_notification_with_urgency(title, body, "normal")
}

/// Send a notification with a specific urgency level.
/// Urgency: "low", "normal", or "critical"
pub fn send_notification_with_urgency(title: &str, body: &str, urgency: &str) -> bool {
    #[cfg(target_os = "linux")]
    {
        let result = Command::new("notify-send")
            .args([
                "--app-name=Zenith",
                &format!("--urgency={}", urgency),
                "--icon=dialog-information",
                title,
                body,
            ])
            .output();

        match result {
            Ok(output) => {
                if output.status.success() {
                    return true;
                }
                tracing::warn!(
                    stderr = %String::from_utf8_lossy(&output.stderr),
                    "notify-send failed"
                );
            }
            Err(e) => {
                tracing::debug!(error = %e, "notify-send not available");
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        send_notification_windows(title, body, urgency)
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (title, body, urgency);
        false
    }
}

#[cfg(target_os = "windows")]
fn to_wide_fixed<const N: usize>(s: &str) -> [u16; N] {
    let mut buf = [0u16; N];
    for (i, unit) in s.encode_utf16().take(N.saturating_sub(1)).enumerate() {
        buf[i] = unit;
    }
    buf
}

#[cfg(target_os = "windows")]
fn send_notification_windows(title: &str, body: &str, urgency: &str) -> bool {
    use std::mem::size_of;
    use std::ptr::{null, null_mut};
    use std::sync::mpsc;
    use windows_sys::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_TIP, NIIF_ERROR, NIIF_INFO,
        NIIF_RESPECT_QUIET_TIME, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, LoadIconW, HWND_MESSAGE, IDI_ERROR, IDI_INFORMATION,
    };

    let title = title.to_string();
    let body = body.to_string();
    let is_critical = urgency == "critical";
    let (tx, rx) = mpsc::sync_channel(1);

    std::thread::spawn(move || unsafe {
        let class_name: [u16; 7] = [
            b'S' as u16,
            b'T' as u16,
            b'A' as u16,
            b'T' as u16,
            b'I' as u16,
            b'C' as u16,
            0,
        ];
        let empty: [u16; 1] = [0];

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            empty.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            null_mut(),
            null(),
        );

        if hwnd.is_null() {
            let _ = tx.send(false);
            return;
        }

        let icon_id = if is_critical {
            IDI_ERROR
        } else {
            IDI_INFORMATION
        };
        let info_flags = if is_critical { NIIF_ERROR } else { NIIF_INFO } | NIIF_RESPECT_QUIET_TIME;

        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_INFO | NIF_ICON | NIF_TIP;
        nid.hIcon = LoadIconW(null_mut(), icon_id);
        nid.szTip = to_wide_fixed("Zenith");
        nid.szInfoTitle = to_wide_fixed(&title);
        nid.szInfo = to_wide_fixed(&body);
        nid.dwInfoFlags = info_flags;

        let ok = Shell_NotifyIconW(NIM_ADD, &nid) != 0;
        let _ = tx.send(ok);

        if ok {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }

        Shell_NotifyIconW(NIM_DELETE, &nid);
        DestroyWindow(hwnd);
    });

    rx.recv().unwrap_or(false)
}
