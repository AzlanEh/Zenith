use crate::tracker::BLOCK_POPUP_TITLE;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

const POPUP_COOLDOWN_SECONDS: i64 = 2;
pub const POPUP_WINDOW_LABEL: &str = "limit-popup";
pub const HUD_WIDTH: f64 = 440.0;
pub const HUD_HEIGHT: f64 = 248.0;
pub const HUD_TOP_MARGIN: f64 = 20.0;

pub const HUD_TRANSPARENT_SUPPORTED: bool = !cfg!(target_os = "macos");

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HudAnchorInput {
    pub work_area_x: i32,
    pub work_area_y: i32,
    pub work_area_width: u32,
    pub work_area_height: u32,
    pub scale_factor: f64,
    pub hud_width: f64,
    pub hud_height: f64,
    pub top_margin: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShowPopupOutcome {
    Created,
    Updated,
    Cooldown,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BlockReason {
    FocusMode,
    DailyLimit,
}

impl BlockReason {
    fn as_query_str(&self) -> &'static str {
        match self {
            BlockReason::FocusMode => "focus_mode",
            BlockReason::DailyLimit => "daily_limit",
        }
    }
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

pub fn compute_hud_top_center_logical(input: &HudAnchorInput) -> Option<(f64, f64)> {
    if !input.scale_factor.is_finite()
        || input.scale_factor <= 0.0
        || input.work_area_width == 0
        || input.work_area_height == 0
        || !input.hud_width.is_finite()
        || !input.hud_height.is_finite()
        || !input.top_margin.is_finite()
    {
        return None;
    }

    let wa_x = f64::from(input.work_area_x) / input.scale_factor;
    let wa_y = f64::from(input.work_area_y) / input.scale_factor;
    let wa_w = f64::from(input.work_area_width) / input.scale_factor;
    let wa_h = f64::from(input.work_area_height) / input.scale_factor;

    let hud_w = input.hud_width.max(0.0);
    let hud_h = input.hud_height.max(0.0);
    let top_margin = input.top_margin.max(0.0);

    let raw_x = wa_x + ((wa_w - hud_w) / 2.0).max(0.0);
    let raw_y = wa_y + top_margin.min((wa_h - hud_h).max(0.0));

    let x = if wa_w > hud_w {
        raw_x.clamp(wa_x, wa_x + wa_w - hud_w)
    } else {
        raw_x
    };
    let y = if wa_h > hud_h {
        raw_y.clamp(wa_y, wa_y + wa_h - hud_h)
    } else {
        raw_y
    };

    Some((x, y))
}

pub fn build_popup_url(ctx: &ActiveBlockContext, transparent: bool) -> String {
    let encoded_app = urlencoding::encode(&ctx.app_name);
    let reason_str = ctx.reason.as_query_str();
    let alpha = if transparent { 1 } else { 0 };
    format!(
        "/limit-popup?app={}&reason={}&alpha={}",
        encoded_app, reason_str, alpha
    )
}

pub fn should_sync_context(prev: Option<&ActiveBlockContext>, next: &ActiveBlockContext) -> bool {
    let Some(prev) = prev else {
        return true;
    };

    if prev.app_name != next.app_name
        || prev.reason != next.reason
        || prev.used_seconds != next.used_seconds
        || prev.limit_minutes != next.limit_minutes
        || prev.schedule_name != next.schedule_name
    {
        return true;
    }

    match (prev.focus_remaining_seconds, next.focus_remaining_seconds) {
        (None, None) => false,
        (Some(_), None) | (None, Some(_)) => true,
        (Some(a), Some(b)) => a.abs_diff(b) > 2,
    }
}

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct PopupManager {
    /// Current active block context shown in the popup (None if no popup is open).
    active_context: Arc<Mutex<Option<ActiveBlockContext>>>,
    /// Cooldown tracker: app_name (lowercase) -> last popup show timestamp.
    cooldown_map: Arc<Mutex<HashMap<String, i64>>>,
}

impl Default for PopupManager {
    fn default() -> Self {
        Self::new()
    }
}

impl PopupManager {
    pub fn new() -> Self {
        Self {
            active_context: Arc::new(Mutex::new(None)),
            cooldown_map: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub async fn get_active_context(&self) -> Option<ActiveBlockContext> {
        lock_unpoisoned(&self.active_context).clone()
    }

    pub async fn show_popup(
        &self,
        handle: &AppHandle,
        ctx: ActiveBlockContext,
    ) -> ShowPopupOutcome {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        let app_key = ctx.app_name.to_lowercase();

        if let Some(window) = handle.get_webview_window(POPUP_WINDOW_LABEL) {
            let changed = {
                let mut active = lock_unpoisoned(&self.active_context);
                let changed = should_sync_context(active.as_ref(), &ctx);
                *active = Some(ctx.clone());
                changed
            };

            if changed {
                let _ = handle.emit("blocked-app-changed", &ctx);
            }
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_always_on_top(true);
            let _ = window.set_visible_on_all_workspaces(true);
            let _ = window.set_skip_taskbar(true);
            let _ = window.set_focus();
            lock_unpoisoned(&self.cooldown_map).insert(app_key, now);
            return ShowPopupOutcome::Updated;
        }

        *lock_unpoisoned(&self.active_context) = None;

        {
            let cooldowns = lock_unpoisoned(&self.cooldown_map);
            if let Some(&last_shown) = cooldowns.get(&app_key) {
                if now - last_shown < POPUP_COOLDOWN_SECONDS {
                    tracing::debug!(app_name = %ctx.app_name, "Popup in cooldown, skipping");
                    return ShowPopupOutcome::Cooldown;
                }
            }
        }

        let reason_str = ctx.reason.as_query_str();
        let url: WebviewUrl =
            WebviewUrl::App(build_popup_url(&ctx, HUD_TRANSPARENT_SUPPORTED).into());

        let monitor = handle
            .get_webview_window("main")
            .filter(|w| w.is_visible().unwrap_or(false))
            .and_then(|w| w.current_monitor().ok().flatten())
            .or_else(|| handle.primary_monitor().ok().flatten())
            .or_else(|| {
                handle
                    .available_monitors()
                    .ok()
                    .and_then(|mut m| m.drain(..).next())
            });

        let position = monitor.and_then(|m| {
            let work_area = m.work_area();
            compute_hud_top_center_logical(&HudAnchorInput {
                work_area_x: work_area.position.x,
                work_area_y: work_area.position.y,
                work_area_width: work_area.size.width,
                work_area_height: work_area.size.height,
                scale_factor: m.scale_factor(),
                hud_width: HUD_WIDTH,
                hud_height: HUD_HEIGHT,
                top_margin: HUD_TOP_MARGIN,
            })
        });

        let mut builder = WebviewWindowBuilder::new(handle, POPUP_WINDOW_LABEL, url)
            .title(BLOCK_POPUP_TITLE)
            .inner_size(HUD_WIDTH, HUD_HEIGHT)
            .min_inner_size(320.0, 210.0)
            .resizable(false)
            .maximizable(false)
            .minimizable(false)
            .decorations(false)
            .shadow(false)
            .always_on_top(true)
            .visible_on_all_workspaces(true)
            .skip_taskbar(true)
            .focused(true);

        #[cfg(not(target_os = "macos"))]
        {
            builder = builder
                .transparent(true)
                .background_color(tauri::window::Color(0, 0, 0, 0));
        }

        builder = match position {
            Some((x, y)) => builder.position(x, y),
            None => builder.center(),
        };

        match builder.build() {
            Ok(window) => {
                tracing::info!(app_name = %ctx.app_name, reason = reason_str, "Created block popup window");
                *lock_unpoisoned(&self.active_context) = Some(ctx.clone());
                lock_unpoisoned(&self.cooldown_map).insert(app_key, now);

                let active_state = Arc::clone(&self.active_context);
                window.on_window_event(move |event| {
                    if matches!(event, WindowEvent::Destroyed) {
                        *lock_unpoisoned(&active_state) = None;
                    }
                });

                let _ = handle.emit("blocked-app-changed", &ctx);
                ShowPopupOutcome::Created
            }
            Err(e) => {
                tracing::error!(error = %e, app_name = %ctx.app_name, "Failed to create block popup window");
                ShowPopupOutcome::Failed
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
        *lock_unpoisoned(&self.active_context) = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_context() -> ActiveBlockContext {
        ActiveBlockContext {
            app_name: "Slack".to_string(),
            reason: BlockReason::FocusMode,
            pid: Some(4242),
            window_id: Some("0x123".to_string()),
            process_name: Some("slack".to_string()),
            used_seconds: 1800,
            limit_minutes: Some(30),
            focus_remaining_seconds: Some(600),
            schedule_name: Some("Deep Work".to_string()),
        }
    }

    #[test]
    fn hud_anchor_places_top_center_on_1080p() {
        let pos = compute_hud_top_center_logical(&HudAnchorInput {
            work_area_x: 0,
            work_area_y: 0,
            work_area_width: 1920,
            work_area_height: 1080,
            scale_factor: 1.0,
            hud_width: HUD_WIDTH,
            hud_height: HUD_HEIGHT,
            top_margin: HUD_TOP_MARGIN,
        });
        assert_eq!(pos, Some((740.0, 20.0)));
    }

    #[test]
    fn hud_anchor_scales_hidpi_2x_and_respects_work_area_offsets() {
        let pos = compute_hud_top_center_logical(&HudAnchorInput {
            work_area_x: 80,
            work_area_y: 50,
            work_area_width: 3760,
            work_area_height: 2060,
            scale_factor: 2.0,
            hud_width: HUD_WIDTH,
            hud_height: HUD_HEIGHT,
            top_margin: HUD_TOP_MARGIN,
        });
        assert_eq!(pos, Some((760.0, 45.0)));
    }

    #[test]
    fn hud_anchor_handles_negative_monitor_coordinates() {
        let pos = compute_hud_top_center_logical(&HudAnchorInput {
            work_area_x: -1920,
            work_area_y: -120,
            work_area_width: 1920,
            work_area_height: 1080,
            scale_factor: 1.0,
            hud_width: HUD_WIDTH,
            hud_height: HUD_HEIGHT,
            top_margin: HUD_TOP_MARGIN,
        });
        assert_eq!(pos, Some((-1180.0, -100.0)));
    }

    #[test]
    fn hud_anchor_rejects_invalid_scale_and_zero_dimensions() {
        let base = HudAnchorInput {
            work_area_x: 0,
            work_area_y: 0,
            work_area_width: 1920,
            work_area_height: 1080,
            scale_factor: 1.0,
            hud_width: HUD_WIDTH,
            hud_height: HUD_HEIGHT,
            top_margin: HUD_TOP_MARGIN,
        };
        assert_eq!(
            compute_hud_top_center_logical(&HudAnchorInput {
                scale_factor: 0.0,
                ..base
            }),
            None
        );
        assert_eq!(
            compute_hud_top_center_logical(&HudAnchorInput {
                scale_factor: -1.5,
                ..base
            }),
            None
        );
        assert_eq!(
            compute_hud_top_center_logical(&HudAnchorInput {
                scale_factor: f64::NAN,
                ..base
            }),
            None
        );
        assert_eq!(
            compute_hud_top_center_logical(&HudAnchorInput {
                scale_factor: f64::INFINITY,
                ..base
            }),
            None
        );
        assert_eq!(
            compute_hud_top_center_logical(&HudAnchorInput {
                work_area_width: 0,
                ..base
            }),
            None
        );
        assert_eq!(
            compute_hud_top_center_logical(&HudAnchorInput {
                work_area_height: 0,
                ..base
            }),
            None
        );
    }

    #[test]
    fn hud_anchor_clamps_within_small_monitors() {
        let short = compute_hud_top_center_logical(&HudAnchorInput {
            work_area_x: 10,
            work_area_y: 20,
            work_area_width: 600,
            work_area_height: 258,
            scale_factor: 1.0,
            hud_width: HUD_WIDTH,
            hud_height: HUD_HEIGHT,
            top_margin: HUD_TOP_MARGIN,
        });
        assert_eq!(short, Some((90.0, 30.0)));

        let tiny = compute_hud_top_center_logical(&HudAnchorInput {
            work_area_x: 100,
            work_area_y: 50,
            work_area_width: 320,
            work_area_height: 200,
            scale_factor: 1.0,
            hud_width: HUD_WIDTH,
            hud_height: HUD_HEIGHT,
            top_margin: HUD_TOP_MARGIN,
        });
        assert_eq!(tiny, Some((100.0, 50.0)));
    }

    #[test]
    fn popup_url_encodes_app_reason_and_alpha() {
        let mut ctx = sample_context();
        ctx.app_name = "Zen Browser & Dev".to_string();
        assert_eq!(
            build_popup_url(&ctx, true),
            "/limit-popup?app=Zen%20Browser%20%26%20Dev&reason=focus_mode&alpha=1"
        );

        ctx.reason = BlockReason::DailyLimit;
        assert_eq!(
            build_popup_url(&ctx, false),
            "/limit-popup?app=Zen%20Browser%20%26%20Dev&reason=daily_limit&alpha=0"
        );
    }

    #[test]
    fn sync_context_detects_visible_changes_and_ignores_minor_timer_ticks() {
        let base = sample_context();
        assert!(should_sync_context(None, &base));
        assert!(!should_sync_context(Some(&base), &base));

        let meta_only = ActiveBlockContext {
            pid: Some(9999),
            window_id: Some("0x999".to_string()),
            process_name: Some("slack-bin".to_string()),
            ..base.clone()
        };
        assert!(!should_sync_context(Some(&base), &meta_only));

        let tick_2s = ActiveBlockContext {
            focus_remaining_seconds: Some(598),
            ..base.clone()
        };
        assert!(!should_sync_context(Some(&base), &tick_2s));

        let jump_3s = ActiveBlockContext {
            focus_remaining_seconds: Some(597),
            ..base.clone()
        };
        assert!(should_sync_context(Some(&base), &jump_3s));

        let toggled_none = ActiveBlockContext {
            focus_remaining_seconds: None,
            ..base.clone()
        };
        assert!(should_sync_context(Some(&base), &toggled_none));
        assert!(should_sync_context(Some(&toggled_none), &base));

        assert!(should_sync_context(
            Some(&base),
            &ActiveBlockContext {
                app_name: "Discord".to_string(),
                ..base.clone()
            }
        ));
        assert!(should_sync_context(
            Some(&base),
            &ActiveBlockContext {
                reason: BlockReason::DailyLimit,
                ..base.clone()
            }
        ));
        assert!(should_sync_context(
            Some(&base),
            &ActiveBlockContext {
                used_seconds: 1805,
                ..base.clone()
            }
        ));
        assert!(should_sync_context(
            Some(&base),
            &ActiveBlockContext {
                limit_minutes: Some(45),
                ..base.clone()
            }
        ));
        assert!(should_sync_context(
            Some(&base),
            &ActiveBlockContext {
                schedule_name: Some("Evening".to_string()),
                ..base.clone()
            }
        ));
    }
}
