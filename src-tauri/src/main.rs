// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;

fn has_graphical_session() -> bool {
    #[cfg(target_os = "linux")]
    {
        env::var_os("DISPLAY").is_some() || env::var_os("WAYLAND_DISPLAY").is_some()
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();

    // Check for --background flag for autostart / tray mode
    if args.contains(&"--background".to_string()) || args.contains(&"-b".to_string()) {
        if has_graphical_session() {
            // Run full Tauri tray app with main window hidden so single-instance,
            // focus mode, and block popups work seamlessly across platforms.
            zenith_lib::run_with_options(true);
        } else {
            zenith_lib::run_background();
        }
    } else {
        zenith_lib::run();
    }
}
