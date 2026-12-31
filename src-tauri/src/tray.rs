use crate::state::{start_dictation, AppState};
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let open_item = MenuItem::with_id(app, "open", "AquaGemini を開く", true, None::<&str>)?;
    let dictate_item = MenuItem::with_id(app, "dictate", "音声入力を開始（ハンズフリー）", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", "終了", true, None::<&str>)?;

    let menu = Menu::with_items(app, &[&open_item, &dictate_item, &sep, &quit_item])?;

    let mut builder = TrayIconBuilder::with_id("aquagemini-tray")
        .menu(&menu)
        .tooltip("AquaGemini — AI 音声入力")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main_window(app),
            "dictate" => {
                let _ = start_dictation(app, true, true, None);
            }
            "quit" => {
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    let _tray = builder.build(app)?;

    // Also show idle overlay indicator if enabled
    let state = app.state::<Arc<AppState>>();
    if state.settings().show_idle_indicator {
        crate::state::show_overlay(app, &state.settings());
    }

    Ok(())
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}
