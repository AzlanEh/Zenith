use crate::tracker::BLOCK_POPUP_TITLE;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tokio::sync::Mutex;

const POPUP_COOLDOWN_SECONDS: i64 = 2;
pub const POPUP_WINDOW_LABEL: &str = "limit-popup";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BlockReason {
    FocusMode,
    DailyLimit,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveBlockContext {
    pub app_name: String,
    pub reason: BlockReason,
    pub pid: Option<u32>,
    pub window_id: Option<String>,
    pub process_name: Option<String>,
    pub used_seconds: i64,
    pub limit_minutes: Option<i32>,
    pub focus_remaining_seconds: Option<i64>,
    pub schedule_name: Option<String>,
}

pub struct PopupManager {
    /// Current active block context shown in the popup (None if no popup is open).
    active_context: Arc<Mutex<Option<ActiveBlockContext>>>,
    /// Cooldown tracker: app_name (lowercase) -> last popup show timestamp.
    cooldown_map: Arc<Mutex<HashMap<String, i64>>>,
}

impl PopupManager {
    pub fn new() -> Self {
        Self {
            active_context: Arc::new(Mutex::new(None)),
            cooldown_map: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub async fn get_active_context(&self) -> Option<ActiveBlockContext> {
        self.active_context.lock().await.clone()
    }

    /// Show or update the blocking popup window. Returns true if a new window was created.
    pub async fn show_popup(&self, handle: &AppHandle, ctx: ActiveBlockContext) -> bool {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        let app_key = ctx.app_name.to_lowercase();

        let mut active = self.active_context.lock().await;
        if let Some(window) = handle.get_webview_window(POPUP_WINDOW_LABEL) {
            let changed = active
                .as_ref()
                .is_none_or(|prev| prev.app_name != ctx.app_name || prev.reason != ctx.reason);
            *active = Some(ctx.clone());
            drop(active);

            if changed {
                let _ = handle.emit("blocked-app-changed", &ctx);
            }
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_always_on_top(true);
            let _ = window.set_focus();
            self.cooldown_map.lock().await.insert(app_key, now);
            return false;
        }

        // Window no longer exists; clear stale active context
        *active = None;

        let mut cooldowns = self.cooldown_map.lock().await;
        if let Some(&last_shown) = cooldowns.get(&app_key) {
            if now - last_shown < POPUP_COOLDOWN_SECONDS {
                tracing::debug!(app_name = %ctx.app_name, "Popup in cooldown, skipping");
                return false;
            }
        }

        let encoded_app = urlencoding::encode(&ctx.app_name);
        let reason_str = match ctx.reason {
            BlockReason::FocusMode => "focus_mode",
            BlockReason::DailyLimit => "daily_limit",
        };
        let url: WebviewUrl = WebviewUrl::App(
            format!("/limit-popup?app={}&reason={}", encoded_app, reason_str).into(),
        );

        match WebviewWindowBuilder::new(handle, POPUP_WINDOW_LABEL, url)
            .title(BLOCK_POPUP_TITLE)
            .inner_size(440.0, 420.0)
            .resizable(false)
            .decorations(false)
            .always_on_top(true)
            .center()
            .focused(true)
            .build()
        {
            Ok(window) => {
                tracing::info!(app_name = %ctx.app_name, reason = reason_str, "Created block popup window");
                *active = Some(ctx.clone());
                cooldowns.insert(app_key, now);

                let active_state = Arc::clone(&self.active_context);
                window.on_window_event(move |event| {
                    if matches!(event, WindowEvent::Destroyed) {
                        if let Ok(mut guard) = active_state.try_lock() {
                            *guard = None;
                        }
                    }
                });

                let _ = handle.emit("blocked-app-changed", &ctx);
                true
            }
            Err(e) => {
                tracing::error!(error = %e, app_name = %ctx.app_name, "Failed to create block popup window");
                false
            }
        }
    }

    pub async fn close_popup(&self, handle: &AppHandle) {
        if let Some(window) = handle.get_webview_window(POPUP_WINDOW_LABEL) {
            if let Err(e) = window.close() {
                tracing::error!(error = %e, "Failed to close popup window");
            } else {
                tracing::info!("Closed block popup window");
            }
        }
        *self.active_context.lock().await = None;
    }
}
