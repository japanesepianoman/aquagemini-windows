use chrono::Utc;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use uuid::Uuid;

pub const MAX_VOCABULARY_TERMS: usize = 1000;
pub const MAX_HISTORY_ITEMS: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TranscriptionMode {
    Smart,
    Verbatim,
}

impl Default for TranscriptionMode {
    fn default() -> Self {
        Self::Smart
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OverlayPosition {
    BottomCenter,
    TopCenter,
    BottomRight,
}

impl Default for OverlayPosition {
    fn default() -> Self {
        Self::BottomCenter
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplacementRule {
    pub id: String,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptionHistoryItem {
    pub id: String,
    pub timestamp_millis: i64,
    pub text: String,
    pub source_text: Option<String>,
    pub target_app: Option<String>,
    pub duration_ms: u64,
    pub mode: TranscriptionMode,
    pub is_live: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub api_key: String,
    pub mode: TranscriptionMode,
    pub language_code: String,
    pub custom_vocabulary: Vec<String>,
    pub replacements: Vec<ReplacementRule>,
    pub realtime_mode: bool,
    pub push_to_talk_enabled: bool,
    pub double_tap_handsfree: bool,
    pub edit_mode_enabled: bool,
    pub hotkey: String,
    pub microphone_name: Option<String>,
    pub overlay_position: OverlayPosition,
    pub show_idle_indicator: bool,
    pub auto_paste: bool,
    pub restore_clipboard: bool,
    pub sound_feedback: bool,
    pub mute_audio_while_recording: bool,
    pub live_font_size: u32,
    pub live_box_width: u32,
    pub live_box_height: u32,
    pub silence_threshold: f32,
    pub launch_at_startup: bool,
    pub privacy_mode: bool,
    pub voice_send_enabled: bool,
    pub send_enter_keyword: String,
    pub send_ctrl_enter_keyword: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            mode: TranscriptionMode::Smart,
            language_code: "ja-JP".to_string(),
            custom_vocabulary: Vec::new(),
            replacements: Vec::new(),
            realtime_mode: false,
            push_to_talk_enabled: true,
            double_tap_handsfree: false,
            edit_mode_enabled: true,
            hotkey: "RightAlt".to_string(),
            microphone_name: None,
            overlay_position: OverlayPosition::BottomCenter,
            show_idle_indicator: false,
            auto_paste: true,
            restore_clipboard: true,
            sound_feedback: true,
            mute_audio_while_recording: true,
            live_font_size: 15,
            live_box_width: 640,
            live_box_height: 156,
            silence_threshold: 0.014,
            launch_at_startup: false,
            privacy_mode: false,
            voice_send_enabled: true,
            send_enter_keyword: "送信して".to_string(),
            send_ctrl_enter_keyword: "コントロール送信".to_string(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PersistedData {
    pub settings: AppSettings,
    pub history: Vec<TranscriptionHistoryItem>,
}

fn data_dir() -> PathBuf {
    if let Some(proj) = ProjectDirs::from("com", "aquagemini", "AquaGemini") {
        let dir = proj.data_local_dir().to_path_buf();
        let _ = fs::create_dir_all(&dir);
        dir
    } else {
        let dir = PathBuf::from(".aquagemini_data");
        let _ = fs::create_dir_all(&dir);
        dir
    }
}

fn data_file_path() -> PathBuf {
    data_dir().join("aquagemini_data.json")
}

pub fn load_data() -> PersistedData {
    let path = data_file_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return PersistedData::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_data(data: &PersistedData) -> Result<(), String> {
    let path = data_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("保存先フォルダ作成に失敗: {e}"))?;
    }
    let json = serde_json::to_string_pretty(data)
        .map_err(|e| format!("設定データのシリアライズに失敗: {e}"))?;
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, json).map_err(|e| format!("一時ファイル書き込みに失敗: {e}"))?;
    fs::rename(&tmp_path, &path).map_err(|e| format!("設定ファイル保存に失敗: {e}"))?;
    Ok(())
}

pub fn sanitize_vocabulary(terms: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for term in terms {
        let trimmed = term.trim().to_string();
        if !trimmed.is_empty() && seen.insert(trimmed.clone()) {
            out.push(trimmed);
            if out.len() >= MAX_VOCABULARY_TERMS {
                break;
            }
        }
    }
    out
}

pub fn make_history_item(
    text: String,
    source_text: Option<String>,
    target_app: Option<String>,
    duration_ms: u64,
    mode: TranscriptionMode,
    is_live: bool,
) -> TranscriptionHistoryItem {
    TranscriptionHistoryItem {
        id: Uuid::new_v4().to_string(),
        timestamp_millis: Utc::now().timestamp_millis(),
        text,
        source_text,
        target_app,
        duration_ms,
        mode,
        is_live,
    }
}

pub fn push_history(history: &mut Vec<TranscriptionHistoryItem>, item: TranscriptionHistoryItem) {
    history.insert(0, item);
    if history.len() > MAX_HISTORY_ITEMS {
        history.truncate(MAX_HISTORY_ITEMS);
    }
}
