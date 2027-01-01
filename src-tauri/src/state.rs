use crate::audio::{encode_wav_16k_mono, has_speech, CaptureSession};
use crate::audio_mute::MuteGuard;
use crate::gemini::{transcribe_wav, LiveTranscribeHandle, TranscriptionParams};
use crate::input_win::{
    capture_selected_text, get_active_window_title, paste_text_into_active_window,
    reset_hotkey_session_flags,
};
use crate::storage::{
    load_data, make_history_item, push_history, save_data, AppSettings, OverlayPosition,
    PersistedData, TranscriptionHistoryItem,
};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DictationPhase {
    Idle,
    Recording,
    Processing,
    Done,
    Error,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlaySnapshot {
    pub phase: DictationPhase,
    pub is_edit_mode: bool,
    pub selected_chars: usize,
    pub is_live: bool,
    pub hands_free: bool,
    pub level: f32,
    pub preview_final: String,
    pub preview_interim: String,
    pub status_message: String,
    pub target_app: Option<String>,
}

impl Default for OverlaySnapshot {
    fn default() -> Self {
        Self {
            phase: DictationPhase::Idle,
            is_edit_mode: false,
            selected_chars: 0,
            is_live: false,
            hands_free: false,
            level: 0.0,
            preview_final: String::new(),
            preview_interim: String::new(),
            status_message: String::new(),
            target_app: None,
        }
    }
}

struct ActiveSession {
    capture: CaptureSession,
    live: Option<Arc<Mutex<Option<LiveTranscribeHandle>>>>,
    started_at: Instant,
    source_text: Option<String>,
    original_clipboard: Option<String>,
    target_app: Option<String>,
    settings_snapshot: AppSettings,
    hands_free: bool,
    paste_on_finish: bool,
    mute_guard: Arc<Mutex<Option<MuteGuard>>>,
    mute_cancelled: Arc<AtomicBool>,
}

fn restore_audio_and_play(
    mute_cancelled: &AtomicBool,
    mute_guard: &Mutex<Option<MuteGuard>>,
    play_sound: bool,
    cue: crate::sound::SoundCue,
) {
    mute_cancelled.store(true, Ordering::SeqCst);
    if let Some(guard) = mute_guard.lock().unwrap().take() {
        guard.restore();
    }
    if play_sound {
        crate::sound::play_cue(cue);
    }
}

pub struct AppState {
    pub data: Mutex<PersistedData>,
    pub http_client: reqwest::Client,
    active: Mutex<Option<ActiveSession>>,
    snapshot: Mutex<OverlaySnapshot>,
    last_pasted_text: Mutex<String>,
}

impl AppState {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(18))
            .build()
            .expect("failed to build reqwest client");
        Self {
            data: Mutex::new(load_data()),
            http_client: client,
            active: Mutex::new(None),
            snapshot: Mutex::new(OverlaySnapshot::default()),
            last_pasted_text: Mutex::new(String::new()),
        }
    }

    pub fn settings(&self) -> AppSettings {
        self.data.lock().unwrap().settings.clone()
    }

    pub fn history(&self) -> Vec<TranscriptionHistoryItem> {
        self.data.lock().unwrap().history.clone()
    }

    pub fn snapshot(&self) -> OverlaySnapshot {
        self.snapshot.lock().unwrap().clone()
    }

    pub fn update_data<F>(&self, f: F) -> Result<PersistedData, String>
    where
        F: FnOnce(&mut PersistedData),
    {
        let mut guard = self.data.lock().unwrap();
        f(&mut guard);
        save_data(&guard)?;
        Ok(guard.clone())
    }
}

pub fn emit_snapshot(app: &AppHandle, snap: &OverlaySnapshot) {
    let _ = app.emit("aquagemini://state", snap);
}

pub fn position_overlay_window(app: &AppHandle, position: OverlayPosition) {
    let Some(win) = app.get_webview_window("overlay") else {
        return;
    };
    let Ok(Some(monitor)) = win.current_monitor().or_else(|_| win.primary_monitor()) else {
        return;
    };
    let mon_size = monitor.size();
    let mon_pos = monitor.position();
    let win_size = win.outer_size().unwrap_or(tauri::PhysicalSize {
        width: 380,
        height: 120,
    });
    let margin = 44_i32;

    let (x, y) = match position {
        OverlayPosition::BottomCenter => (
            mon_pos.x + (mon_size.width as i32 - win_size.width as i32) / 2,
            mon_pos.y + mon_size.height as i32 - win_size.height as i32 - margin,
        ),
        OverlayPosition::TopCenter => (
            mon_pos.x + (mon_size.width as i32 - win_size.width as i32) / 2,
            mon_pos.y + 32,
        ),
        OverlayPosition::BottomRight => (
            mon_pos.x + mon_size.width as i32 - win_size.width as i32 - 24,
            mon_pos.y + mon_size.height as i32 - win_size.height as i32 - margin,
        ),
    };

    let _ = win.set_position(PhysicalPosition::new(x, y));
}

pub fn show_overlay(app: &AppHandle, settings: &AppSettings) {
    position_overlay_window(app, settings.overlay_position);
    if let Some(win) = app.get_webview_window("overlay") {
        let _ = win.show();
    }
}

pub fn hide_overlay_if_idle(app: &AppHandle) {
    let state = app.state::<Arc<AppState>>();
    let show_idle = state.settings().show_idle_indicator;
    let phase = state.snapshot().phase;
    if phase == DictationPhase::Idle && !show_idle {
        if let Some(win) = app.get_webview_window("overlay") {
            let _ = win.hide();
        }
    }
}

pub fn start_dictation(
    app: &AppHandle,
    hands_free: bool,
    paste_on_finish: bool,
    explicit_source_text: Option<String>,
) -> Result<(), String> {
    let state = app.state::<Arc<AppState>>();
    if state.active.lock().unwrap().is_some() {
        return Ok(());
    }

    let settings = state.settings();
    if settings.api_key.trim().is_empty() {
        let snap = OverlaySnapshot {
            phase: DictationPhase::Error,
            status_message: "Gemini API キーが未設定です。設定画面から入力してください。".to_string(),
            ..Default::default()
        };
        *state.snapshot.lock().unwrap() = snap.clone();
        emit_snapshot(app, &snap);
        show_overlay(app, &settings);
        schedule_hide(app.clone(), 2_600);
        return Err(snap.status_message);
    }

    let target_app = if paste_on_finish {
        get_active_window_title()
    } else {
        Some("AquaGemini テストパッド".to_string())
    };

    let (source_text, original_clipboard) = if let Some(src) = explicit_source_text {
        let trimmed = src.trim().to_string();
        (if trimmed.is_empty() { None } else { Some(trimmed) }, None)
    } else if paste_on_finish {
        let last_pasted = state.last_pasted_text.lock().unwrap().clone();
        let last_opt = if last_pasted.is_empty() {
            None
        } else {
            Some(last_pasted.as_str())
        };
        capture_selected_text(settings.edit_mode_enabled, last_opt)
    } else {
        (None, None)
    };

    let is_edit_mode = source_text.is_some();
    let selected_chars = source_text.as_ref().map(|s| s.chars().count()).unwrap_or(0);

    // Prepare Live WebSocket session if enabled
    let live_handle_slot: Option<Arc<Mutex<Option<LiveTranscribeHandle>>>> =
        if settings.realtime_mode {
            let params = TranscriptionParams {
                api_key: settings.api_key.clone(),
                mode: settings.mode,
                language_code: settings.language_code.clone(),
                custom_vocabulary: settings.custom_vocabulary.clone(),
                source_text: source_text.clone(),
                replacements: settings.replacements.clone(),
            };
            let app_prev = app.clone();
            let app_err = app.clone();
            match LiveTranscribeHandle::start(
                params,
                move |finalized, interim| {
                    let st = app_prev.state::<Arc<AppState>>();
                    let snap = {
                        let mut s = st.snapshot.lock().unwrap();
                        s.preview_final = finalized;
                        s.preview_interim = interim;
                        s.clone()
                    };
                    emit_snapshot(&app_prev, &snap);
                },
                move |err| {
                    let st = app_err.state::<Arc<AppState>>();
                    let snap = {
                        let mut s = st.snapshot.lock().unwrap();
                        if s.phase == DictationPhase::Recording || s.phase == DictationPhase::Processing {
                            s.status_message = err;
                        }
                        s.clone()
                    };
                    emit_snapshot(&app_err, &snap);
                },
            ) {
                Ok(h) => Some(Arc::new(Mutex::new(Some(h)))),
                Err(_) => None,
            }
        } else {
            None
        };

    let app_lvl = app.clone();
    let live_chunk_slot = live_handle_slot.clone();
    let capture = CaptureSession::start(
        settings.microphone_name.clone(),
        move |level| {
            let _ = app_lvl.emit("aquagemini://level", level);
        },
        move |pcm_bytes| {
            if let Some(ref slot) = live_chunk_slot {
                if let Some(ref handle) = *slot.lock().unwrap() {
                    handle.send_pcm_chunk(pcm_bytes);
                }
            }
        },
    )
    .map_err(|e| {
        if let Some(slot) = live_handle_slot.clone() {
            if let Some(h) = slot.lock().unwrap().take() {
                h.cancel();
            }
        }
        let snap = OverlaySnapshot {
            phase: DictationPhase::Error,
            status_message: e.clone(),
            ..Default::default()
        };
        *state.snapshot.lock().unwrap() = snap.clone();
        emit_snapshot(app, &snap);
        show_overlay(app, &settings);
        schedule_hide(app.clone(), 2_600);
        e
    })?;

    let snap = OverlaySnapshot {
        phase: DictationPhase::Recording,
        is_edit_mode,
        selected_chars,
        is_live: live_handle_slot.is_some(),
        hands_free,
        level: 0.0,
        preview_final: String::new(),
        preview_interim: String::new(),
        status_message: if is_edit_mode {
            format!("EDIT · {}文字を選択中", selected_chars)
        } else if hands_free {
            "ハンズフリー録音中…".to_string()
        } else {
            "聞き取り中…".to_string()
        },
        target_app: target_app.clone(),
    };

    let mute_guard = Arc::new(Mutex::new(None::<MuteGuard>));
    let mute_cancelled = Arc::new(AtomicBool::new(false));

    *state.active.lock().unwrap() = Some(ActiveSession {
        capture,
        live: live_handle_slot,
        started_at: Instant::now(),
        source_text,
        original_clipboard,
        target_app,
        settings_snapshot: settings.clone(),
        hands_free,
        paste_on_finish,
        mute_guard: Arc::clone(&mute_guard),
        mute_cancelled: Arc::clone(&mute_cancelled),
    });

    *state.snapshot.lock().unwrap() = snap.clone();
    emit_snapshot(app, &snap);
    show_overlay(app, &settings);

    if settings.mute_audio_while_recording {
        let guard_slot = Arc::clone(&mute_guard);
        let cancelled = Arc::clone(&mute_cancelled);
        let play_start = settings.sound_feedback;
        std::thread::Builder::new()
            .name("aquagemini-start-chime-mute".to_string())
            .spawn(move || {
                if play_start {
                    // Finish playing the start chime before muting output.
                    crate::sound::play_cue_sync(crate::sound::SoundCue::Start);
                }
                if cancelled.load(Ordering::SeqCst) {
                    return;
                }
                let guard = MuteGuard::acquire();
                // Double-check after acquiring in case recording stopped during acquisition.
                if cancelled.load(Ordering::SeqCst) {
                    guard.restore();
                } else {
                    *guard_slot.lock().unwrap() = Some(guard);
                }
            })
            .ok();
    } else if settings.sound_feedback {
        crate::sound::play_cue(crate::sound::SoundCue::Start);
    }

    Ok(())
}

pub fn stop_and_transcribe(app: &AppHandle) {
    let state = app.state::<Arc<AppState>>();
    let Some(session) = state.active.lock().unwrap().take() else {
        return;
    };

    reset_hotkey_session_flags();

    let duration_ms = session.started_at.elapsed().as_millis() as u64;
    let output = session.capture.stop();

    // Cancel immediately on silence, ambient-only noise, or ultra-short accidental tap
    let has_live_preview = {
        let s = state.snapshot.lock().unwrap();
        !s.preview_final.trim().is_empty() || !s.preview_interim.trim().is_empty()
    };
    let is_silent = !has_live_preview
        && (output.pcm_i16.len() < 2_400
            || output.max_rms < session.settings_snapshot.silence_threshold
            || !has_speech(&output.pcm_i16, session.settings_snapshot.silence_threshold));
    if is_silent {
        if let Some(live_slot) = session.live {
            if let Some(h) = live_slot.lock().unwrap().take() {
                h.cancel();
            }
        }
        if let Some(orig) = session.original_clipboard {
            crate::input_win::set_clipboard_text(&orig);
        }
        // Unmute output FIRST, then play the cancel chime.
        restore_audio_and_play(
            &session.mute_cancelled,
            &session.mute_guard,
            session.settings_snapshot.sound_feedback,
            crate::sound::SoundCue::Cancel,
        );
        let snap = OverlaySnapshot::default();
        *state.snapshot.lock().unwrap() = snap.clone();
        emit_snapshot(app, &snap);
        hide_overlay_if_idle(app);
        return;
    }

    // Unmute output FIRST, then play the stop chime.
    restore_audio_and_play(
        &session.mute_cancelled,
        &session.mute_guard,
        session.settings_snapshot.sound_feedback,
        crate::sound::SoundCue::Stop,
    );

    let processing_snap = {
        let mut s = state.snapshot.lock().unwrap();
        s.phase = DictationPhase::Processing;
        s.status_message = if session.source_text.is_some() {
            "編集中…".to_string()
        } else {
            "文字起こし中…".to_string()
        };
        s.clone()
    };
    emit_snapshot(app, &processing_snap);

    let app_clone = app.clone();
    tauri::async_runtime::spawn(async move {
        let st = app_clone.state::<Arc<AppState>>();
        let settings = session.settings_snapshot;

        let result: Result<String, String> = if let Some(live_slot) = session.live {
            let handle_opt = live_slot.lock().unwrap().take();
            if let Some(handle) = handle_opt {
                if is_silent {
                    handle.cancel();
                    Ok(String::new())
                } else {
                    match handle.finish().await {
                        Ok(text) => Ok(text),
                        Err(_) if !output.pcm_i16.is_empty() && !is_silent => {
                            // Automatic fallback to batch REST transcription
                            let wav = encode_wav_16k_mono(&output.pcm_i16);
                            let params = TranscriptionParams {
                                api_key: settings.api_key.clone(),
                                mode: settings.mode,
                                language_code: settings.language_code.clone(),
                                custom_vocabulary: settings.custom_vocabulary.clone(),
                                source_text: session.source_text.clone(),
                                replacements: settings.replacements.clone(),
                            };
                            transcribe_wav(&st.http_client, &wav, &params).await
                        }
                        Err(e) => Err(e),
                    }
                }
            } else {
                Err("ライブセッションの初期化に失敗しました。".to_string())
            }
        } else {
            let wav = encode_wav_16k_mono(&output.pcm_i16);
            let params = TranscriptionParams {
                api_key: settings.api_key.clone(),
                mode: settings.mode,
                language_code: settings.language_code.clone(),
                custom_vocabulary: settings.custom_vocabulary.clone(),
                source_text: session.source_text.clone(),
                replacements: settings.replacements.clone(),
            };
            transcribe_wav(&st.http_client, &wav, &params).await
        };

        match result {
            Ok(text) => {
                let final_text = text.trim().to_string();
                if final_text.is_empty() && session.source_text.is_none() {
                    let idle = OverlaySnapshot::default();
                    *st.snapshot.lock().unwrap() = idle.clone();
                    emit_snapshot(&app_clone, &idle);
                    hide_overlay_if_idle(&app_clone);
                    return;
                }

                // Record history
                let item = make_history_item(
                    final_text.clone(),
                    session.source_text.clone(),
                    session.target_app.clone(),
                    duration_ms,
                    settings.mode,
                    settings.realtime_mode,
                );
                let _ = st.update_data(|d| {
                    push_history(&mut d.history, item.clone());
                });
                let _ = app_clone.emit("aquagemini://transcript", serde_json::json!({
                    "text": final_text,
                    "isEditMode": session.source_text.is_some(),
                    "pasteOnFinish": session.paste_on_finish,
                }));

                // Auto-paste into active app
                if session.paste_on_finish && settings.auto_paste {
                    *st.last_pasted_text.lock().unwrap() = final_text.clone();
                    let _ = paste_text_into_active_window(
                        &final_text,
                        session.original_clipboard,
                        settings.restore_clipboard,
                    );
                }

                let done = OverlaySnapshot {
                    phase: DictationPhase::Done,
                    is_edit_mode: session.source_text.is_some(),
                    preview_final: final_text,
                    status_message: if session.source_text.is_some() {
                        "編集を反映しました".to_string()
                    } else {
                        "入力しました".to_string()
                    },
                    ..Default::default()
                };
                *st.snapshot.lock().unwrap() = done.clone();
                emit_snapshot(&app_clone, &done);
                schedule_hide(app_clone.clone(), 900);
            }
            Err(err) => {
                let err_snap = OverlaySnapshot {
                    phase: DictationPhase::Error,
                    status_message: err,
                    ..Default::default()
                };
                *st.snapshot.lock().unwrap() = err_snap.clone();
                emit_snapshot(&app_clone, &err_snap);
                schedule_hide(app_clone.clone(), 3_000);
            }
        }
    });
}

pub fn cancel_dictation(app: &AppHandle) {
    let state = app.state::<Arc<AppState>>();
    let session_opt = state.active.lock().unwrap().take();
    reset_hotkey_session_flags();

    // Update UI immediately so cancellation never feels frozen.
    let idle = OverlaySnapshot::default();
    *state.snapshot.lock().unwrap() = idle.clone();
    emit_snapshot(app, &idle);
    hide_overlay_if_idle(app);

    if let Some(session) = session_opt {
        restore_audio_and_play(
            &session.mute_cancelled,
            &session.mute_guard,
            session.settings_snapshot.sound_feedback,
            crate::sound::SoundCue::Cancel,
        );
        if let Some(live_slot) = session.live {
            if let Some(h) = live_slot.lock().unwrap().take() {
                h.cancel();
            }
        }
        let _ = session.capture.stop();
        // Restore clipboard if we cleared it during Edit Mode check
        if let Some(orig) = session.original_clipboard {
            crate::input_win::set_clipboard_text(&orig);
        }
    }
}

fn schedule_hide(app: AppHandle, delay_ms: u64) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(delay_ms)).await;
        let st = app.state::<Arc<AppState>>();
        let current_phase = st.snapshot().phase;
        if current_phase == DictationPhase::Done || current_phase == DictationPhase::Error {
            let idle = OverlaySnapshot::default();
            *st.snapshot.lock().unwrap() = idle.clone();
            emit_snapshot(&app, &idle);
            hide_overlay_if_idle(&app);
        }
    });
}
