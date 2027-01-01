mod audio;
mod audio_mute;
mod gemini;
mod input_win;
mod sound;
mod state;
mod storage;
mod tray;
mod updater;

use input_win::{install_global_hotkey, update_global_hotkey_config, HotkeyEvent};
use state::{
    cancel_dictation, emit_snapshot, hide_overlay_if_idle, position_overlay_window,
    show_overlay, start_dictation, stop_and_transcribe, AppState, OverlaySnapshot,
};
use std::sync::Arc;
use storage::{sanitize_vocabulary, AppSettings, ReplacementRule, TranscriptionHistoryItem};
use tauri::{AppHandle, State, WindowEvent};
use uuid::Uuid;

#[tauri::command]
fn get_settings(state: State<'_, Arc<AppState>>) -> AppSettings {
    state.settings()
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    let mut sanitized = settings;
    sanitized.api_key = sanitized.api_key.trim().to_string();
    sanitized.language_code = sanitized.language_code.trim().to_string();
    sanitized.custom_vocabulary = sanitize_vocabulary(sanitized.custom_vocabulary);

    let updated = state.update_data(|d| {
        d.settings = sanitized.clone();
    })?;

    update_global_hotkey_config(
        &updated.settings.hotkey,
        updated.settings.push_to_talk_enabled,
        updated.settings.double_tap_handsfree,
    );

    position_overlay_window(&app, updated.settings.overlay_position);
    if updated.settings.show_idle_indicator {
        show_overlay(&app, &updated.settings);
    } else {
        hide_overlay_if_idle(&app);
    }

    Ok(updated.settings)
}

#[tauri::command]
fn add_vocabulary_term(
    state: State<'_, Arc<AppState>>,
    term: String,
) -> Result<Vec<String>, String> {
    let cleaned = term.trim().to_string();
    if cleaned.is_empty() {
        return Ok(state.settings().custom_vocabulary);
    }
    let updated = state.update_data(|d| {
        let mut list = d.settings.custom_vocabulary.clone();
        list.push(cleaned);
        d.settings.custom_vocabulary = sanitize_vocabulary(list);
    })?;
    Ok(updated.settings.custom_vocabulary)
}

#[tauri::command]
fn remove_vocabulary_term(
    state: State<'_, Arc<AppState>>,
    term: String,
) -> Result<Vec<String>, String> {
    let updated = state.update_data(|d| {
        d.settings.custom_vocabulary.retain(|t| t != &term);
    })?;
    Ok(updated.settings.custom_vocabulary)
}

#[tauri::command]
fn add_replacement_rule(
    state: State<'_, Arc<AppState>>,
    from: String,
    to: String,
) -> Result<Vec<ReplacementRule>, String> {
    let f = from.trim().to_string();
    if f.is_empty() {
        return Ok(state.settings().replacements);
    }
    let updated = state.update_data(|d| {
        d.settings.replacements.push(ReplacementRule {
            id: Uuid::new_v4().to_string(),
            from: f,
            to,
        });
    })?;
    Ok(updated.settings.replacements)
}

#[tauri::command]
fn remove_replacement_rule(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<Vec<ReplacementRule>, String> {
    let updated = state.update_data(|d| {
        d.settings.replacements.retain(|r| r.id != id);
    })?;
    Ok(updated.settings.replacements)
}

#[tauri::command]
fn get_history(state: State<'_, Arc<AppState>>) -> Vec<TranscriptionHistoryItem> {
    state.history()
}

#[tauri::command]
fn delete_history_item(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<Vec<TranscriptionHistoryItem>, String> {
    let updated = state.update_data(|d| {
        d.history.retain(|item| item.id != id);
    })?;
    Ok(updated.history)
}

#[tauri::command]
fn clear_history(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    state.update_data(|d| {
        d.history.clear();
    })?;
    Ok(())
}

#[tauri::command]
fn list_microphones() -> Vec<String> {
    audio::list_input_devices()
}

#[tauri::command]
fn get_overlay_snapshot(state: State<'_, Arc<AppState>>) -> OverlaySnapshot {
    state.snapshot()
}

#[tauri::command]
fn start_recording(
    app: AppHandle,
    hands_free: bool,
    paste_on_finish: bool,
    source_text: Option<String>,
) -> Result<(), String> {
    start_dictation(&app, hands_free, paste_on_finish, source_text)
}

#[tauri::command]
fn stop_recording(app: AppHandle) {
    stop_and_transcribe(&app);
}

#[tauri::command]
fn cancel_recording(app: AppHandle) {
    cancel_dictation(&app);
}

#[tauri::command]
fn copy_text(text: String) {
    input_win::set_clipboard_text(&text);
}

#[tauri::command]
fn preview_overlay(app: AppHandle, state: State<'_, Arc<AppState>>) {
    let settings = state.settings();
    let snap = OverlaySnapshot {
        phase: state::DictationPhase::Recording,
        is_edit_mode: false,
        selected_chars: 0,
        is_live: true,
        hands_free: false,
        level: 0.45,
        preview_final: "ここにリアルタイム字幕が表示されます。文章が長くなると横幅が広がり、上限を超えると文字サイズを自動調整します。".to_string(),
        preview_interim: "（サイズ確認中…）".to_string(),
        status_message: "オーバーレイ表示テスト".to_string(),
        target_app: None,
        live_font_size: settings.live_font_size.clamp(12, 28),
        live_box_width: settings.live_box_width.clamp(360, 920),
    };
    emit_snapshot(&app, &snap);
    show_overlay(&app, &settings);
    let app_clone = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(2_400)).await;
        let idle = OverlaySnapshot::default();
        emit_snapshot(&app_clone, &idle);
        hide_overlay_if_idle(&app_clone);
    });
}

#[tauri::command]
async fn check_for_updates(
    state: State<'_, Arc<AppState>>,
) -> Result<updater::UpdateCheckResult, String> {
    updater::check_for_updates(&state.http_client).await
}

#[tauri::command]
async fn download_and_install_update(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    url: String,
    file_name: String,
) -> Result<(), String> {
    updater::download_and_install_update(&app, &state.http_client, url, file_name).await
}

#[tauri::command]
fn play_sound_cue(cue: String) {
    match cue.as_str() {
        "start" => sound::play_cue(sound::SoundCue::Start),
        "stop" => sound::play_cue(sound::SoundCue::Stop),
        "cancel" => sound::play_cue(sound::SoundCue::Cancel),
        _ => {}
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app_state = Arc::new(AppState::new());
    let initial_settings = app_state.settings();

    tauri::Builder::default()
        .manage(Arc::clone(&app_state))
        .setup(move |app| {
            let handle = app.handle().clone();
            tray::setup_tray(&handle)?;

            let hk_handle = handle.clone();
            install_global_hotkey(
                initial_settings.hotkey.clone(),
                initial_settings.push_to_talk_enabled,
                initial_settings.double_tap_handsfree,
                move |event| match event {
                    HotkeyEvent::PressStart => {
                        let _ = start_dictation(&hk_handle, false, true, None);
                    }
                    HotkeyEvent::PressStop => {
                        stop_and_transcribe(&hk_handle);
                    }
                    HotkeyEvent::HandsFreeStart => {
                        let _ = start_dictation(&hk_handle, true, true, None);
                    }
                    HotkeyEvent::HandsFreeStop => {
                        stop_and_transcribe(&hk_handle);
                    }
                    HotkeyEvent::Cancel => {
                        cancel_dictation(&hk_handle);
                    }
                },
            );

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    // Minimize to system tray instead of quitting so global hotkey keeps working.
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            add_vocabulary_term,
            remove_vocabulary_term,
            add_replacement_rule,
            remove_replacement_rule,
            get_history,
            delete_history_item,
            clear_history,
            list_microphones,
            get_overlay_snapshot,
            start_recording,
            stop_recording,
            cancel_recording,
            copy_text,
            preview_overlay,
            check_for_updates,
            download_and_install_update,
            play_sound_cue,
        ])
        .run(tauri::generate_context!())
        .expect("error while running AquaGemini");
}
