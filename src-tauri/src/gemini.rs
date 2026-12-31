use crate::storage::{ReplacementRule, TranscriptionMode};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::Message;

pub const REST_ENDPOINT: &str = "https://generativelanguage.googleapis.com/v1beta/interactions";
pub const REST_MODEL_NAME: &str = "gemini-transcribe-1";

pub const WS_ENDPOINT: &str =
    "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";
pub const LIVE_MODEL_NAME: &str = "models/gemini-transcribe-live-1";

pub const MAX_CUSTOM_VOCABULARY_TERMS: usize = 1000;
pub const MAX_SOURCE_TEXT_BYTES: usize = 65_536;
const PCM_MIME_TYPE: &str = "audio/pcm;rate=16000";
const MAX_BUFFERED_PCM_BYTES: usize = 16_000 * 2 * 10;

#[derive(Debug, Clone)]
pub struct TranscriptionParams {
    pub api_key: String,
    pub mode: TranscriptionMode,
    pub language_code: String,
    pub custom_vocabulary: Vec<String>,
    pub source_text: Option<String>,
    pub replacements: Vec<ReplacementRule>,
}

/// Truncates a string so its UTF-8 encoding does not exceed `max_bytes`,
/// without splitting a multi-byte UTF-8 character.
pub fn truncate_utf8_bytes(text: &str, max_bytes: usize) -> String {
    if max_bytes == 0 || text.is_empty() {
        return String::new();
    }
    if text.len() <= max_bytes {
        return text.to_string();
    }
    let mut end = 0;
    for (idx, ch) in text.char_indices() {
        let next = idx + ch.len_utf8();
        if next > max_bytes {
            break;
        }
        end = next;
    }
    text[..end].to_string()
}

/// Applies user-configured text replacement rules sequentially.
pub fn apply_replacements(text: &str, replacements: &[ReplacementRule]) -> String {
    if text.is_empty() || replacements.is_empty() {
        return text.to_string();
    }
    let mut result = text.to_string();
    for rule in replacements {
        if !rule.from.is_empty() {
            result = result.replace(&rule.from, &rule.to);
        }
    }
    result
}

fn clean_vocab(vocab: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for term in vocab {
        let trimmed = term.trim();
        if !trimmed.is_empty() && seen.insert(trimmed.to_string()) {
            out.push(trimmed.to_string());
            if out.len() >= MAX_CUSTOM_VOCABULARY_TERMS {
                break;
            }
        }
    }
    out
}

/// Builds the `v1beta/interactions` JSON request body for `gemini-transcribe-1`.
pub fn build_rest_request_json(wav_bytes: &[u8], params: &TranscriptionParams) -> Value {
    let audio_base64 = BASE64.encode(wav_bytes);
    let mut transcription_config = json!({});

    match params.mode {
        TranscriptionMode::Smart => {
            if let Some(src) = params.source_text.as_deref().filter(|s| !s.trim().is_empty()) {
                transcription_config["mode"] = json!({
                    "type": "smart",
                    "source_text": truncate_utf8_bytes(src, MAX_SOURCE_TEXT_BYTES)
                });
            } else {
                transcription_config["mode"] = json!("smart");
            }
        }
        TranscriptionMode::Verbatim => {
            transcription_config["mode"] = json!({ "type": "verbatim" });
        }
    }

    let vocab = clean_vocab(&params.custom_vocabulary);
    if !vocab.is_empty() {
        transcription_config["custom_vocabulary"] = json!(vocab);
    }

    let lang = params.language_code.trim();
    if !lang.is_empty() {
        transcription_config["language_codes"] = json!([lang]);
    }

    json!({
        "model": REST_MODEL_NAME,
        "input": [{
            "type": "audio",
            "data": audio_base64,
            "mime_type": "audio/wav"
        }],
        "generation_config": {
            "transcription_config": transcription_config
        }
    })
}

/// Extracts the final transcript text from a `v1beta/interactions` JSON response.
/// Concatenates text content parts from the trailing consecutive `model_output` steps.
pub fn parse_rest_response_text(root: &Value) -> String {
    let Some(steps) = root.get("steps").and_then(|v| v.as_array()) else {
        return String::new();
    };
    if steps.is_empty() {
        return String::new();
    }

    let mut last_idx: Option<usize> = None;
    for (i, step) in steps.iter().enumerate().rev() {
        if step.get("type").and_then(|v| v.as_str()) == Some("model_output") {
            last_idx = Some(i);
            break;
        }
    }
    let Some(last) = last_idx else {
        return String::new();
    };

    let mut first = last;
    while first > 0 {
        if steps[first - 1].get("type").and_then(|v| v.as_str()) == Some("model_output") {
            first -= 1;
        } else {
            break;
        }
    }

    let mut out = String::new();
    for step in &steps[first..=last] {
        if let Some(content) = step.get("content").and_then(|v| v.as_array()) {
            for item in content {
                if item.get("type").and_then(|v| v.as_str()) == Some("text") {
                    if let Some(t) = item.get("text").and_then(|v| v.as_str()) {
                        out.push_str(t);
                    }
                }
            }
        }
    }
    out
}

fn extract_interaction_failure(root: &Value) -> Option<String> {
    let status = root.get("status").and_then(|v| v.as_str()).unwrap_or("");
    if status == "failed" || status == "cancelled" {
        let detail = root
            .get("error")
            .and_then(|e| e.get("message").and_then(|m| m.as_str()).or_else(|| e.as_str()))
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(status);
        return Some(detail.to_string());
    }
    None
}

fn format_http_error(status: u16, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body).ok().and_then(|v| {
        v.get("error")
            .and_then(|e| e.get("message"))
            .and_then(|m| m.as_str())
            .or_else(|| v.get("message").and_then(|m| m.as_str()))
            .map(|s| s.to_string())
    });

    let base = match status {
        400 => "リクエストが無効です (400)。音声データや設定を確認してください。",
        401 => "APIキーが無効です (401)。設定画面で Gemini API キーを確認してください。",
        403 => "APIへのアクセスが拒否されました (403)。APIキーの権限を確認してください。",
        404 => "APIエンドポイントまたはモデルが見つかりません (404)。",
        413 => "音声データが大きすぎます (413)。短い録音でお試しください。",
        429 => "リクエスト上限に達しました (429)。しばらく待ってから再度お試しください。",
        500..=599 => "Gemini サーバーで一時的なエラーが発生しました。しばらく待ってから再試行してください。",
        _ => "文字起こし API エラーが発生しました。",
    };

    match detail {
        Some(d) if !d.trim().is_empty() => format!("{base}\n詳細: {d}"),
        _ => format!("{base} (HTTP {status})"),
    }
}

/// Calls `gemini-transcribe-1` over the Gemini Interactions REST API.
pub async fn transcribe_wav(
    client: &reqwest::Client,
    wav_bytes: &[u8],
    params: &TranscriptionParams,
) -> Result<String, String> {
    let key = params.api_key.trim();
    if key.is_empty() {
        return Err("Gemini API キーが設定されていません。設定画面から API キーを入力してください。".to_string());
    }
    if wav_bytes.is_empty() {
        return Err("録音データが空です。もう一度話しかけてください。".to_string());
    }

    let payload = build_rest_request_json(wav_bytes, params);
    let response = client
        .post(REST_ENDPOINT)
        .header("Accept", "application/json")
        .header("x-goog-api-key", key)
        .json(&payload)
        .send()
        .await
        .map_err(|e| {
            if e.is_timeout() {
                "通信がタイムアウトしました。ネットワーク環境を確認してください。".to_string()
            } else {
                format!("通信エラーが発生しました: {e}")
            }
        })?;

    let status = response.status().as_u16();
    let body = response
        .text()
        .await
        .map_err(|e| format!("レスポンス読み取りエラー: {e}"))?;

    if !(200..300).contains(&status) {
        return Err(format_http_error(status, &body));
    }

    let root: Value = serde_json::from_str(&body)
        .map_err(|e| format!("API レスポンスの JSON 解析に失敗しました: {e}"))?;

    if let Some(failure) = extract_interaction_failure(&root) {
        return Err(format!("文字起こし処理が失敗しました: {failure}"));
    }

    let raw_text = parse_rest_response_text(&root);
    Ok(apply_replacements(&raw_text, &params.replacements))
}

// =========================================================================
// Live Streaming API (`gemini-transcribe-live-1`)
// =========================================================================

#[derive(Debug, Default, PartialEq, Eq)]
pub struct LiveServerUpdate {
    pub is_setup_complete: bool,
    pub interim_text: Option<String>,
    pub final_text: Option<String>,
    pub has_final_field: bool,
    pub is_turn_complete: bool,
    pub is_generation_complete: bool,
}

pub fn build_live_setup_json(params: &TranscriptionParams) -> String {
    let mut input_cfg = json!({
        "mode": match params.mode {
            TranscriptionMode::Smart => "SMART",
            TranscriptionMode::Verbatim => "VERBATIM",
        }
    });

    let vocab = clean_vocab(&params.custom_vocabulary);
    if !vocab.is_empty() {
        input_cfg["customVocabulary"] = json!(vocab);
    }

    let lang = params.language_code.trim();
    if !lang.is_empty() {
        input_cfg["languageCodes"] = json!([lang]);
    }

    if params.mode == TranscriptionMode::Smart {
        if let Some(src) = params.source_text.as_deref().filter(|s| !s.trim().is_empty()) {
            input_cfg["sourceText"] = json!(truncate_utf8_bytes(src, MAX_SOURCE_TEXT_BYTES));
        }
    }

    json!({
        "setup": {
            "model": LIVE_MODEL_NAME,
            "generationConfig": {
                "responseModalities": ["TEXT"]
            },
            "inputAudioTranscription": input_cfg
        }
    })
    .to_string()
}

pub fn build_live_audio_chunk_json(pcm_bytes: &[u8]) -> String {
    json!({
        "realtimeInput": {
            "audio": {
                "mimeType": PCM_MIME_TYPE,
                "data": BASE64.encode(pcm_bytes)
            }
        }
    })
    .to_string()
}

pub fn build_live_audio_end_json() -> String {
    json!({
        "realtimeInput": {
            "audioStreamEnd": true
        }
    })
    .to_string()
}

pub fn parse_live_server_message(raw_json: &str) -> LiveServerUpdate {
    let Ok(root) = serde_json::from_str::<Value>(raw_json) else {
        return LiveServerUpdate::default();
    };
    if root.get("setupComplete").is_some() {
        return LiveServerUpdate {
            is_setup_complete: true,
            ..Default::default()
        };
    }
    let Some(sc) = root.get("serverContent") else {
        return LiveServerUpdate::default();
    };

    let interim_text = sc
        .get("interimInputTranscription")
        .and_then(|o| o.get("text"))
        .and_then(|t| t.as_str())
        .map(|s| s.to_string());

    let has_final_field = sc
        .get("inputTranscription")
        .map(|v| !v.is_null())
        .unwrap_or(false);
    let final_text = if has_final_field {
        Some(
            sc.get("inputTranscription")
                .and_then(|o| o.get("text"))
                .and_then(|t| t.as_str())
                .unwrap_or("")
                .to_string(),
        )
    } else {
        None
    };

    LiveServerUpdate {
        is_setup_complete: false,
        interim_text,
        final_text,
        has_final_field,
        is_turn_complete: sc
            .get("turnComplete")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        is_generation_complete: sc
            .get("generationComplete")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
    }
}

pub fn join_segments(a: &str, b: &str) -> String {
    let left = a.trim_end();
    let right = b.trim_start();
    if left.is_empty() {
        right.to_string()
    } else if right.is_empty() {
        left.to_string()
    } else {
        format!("{left}{right}")
    }
}

pub fn merge_finalized_transcript(
    current: &str,
    incoming: &str,
    mode: TranscriptionMode,
) -> String {
    match mode {
        TranscriptionMode::Smart => incoming.to_string(),
        TranscriptionMode::Verbatim => join_segments(current, incoming),
    }
}

enum LiveCommand {
    Pcm(Vec<u8>),
    Finish(oneshot::Sender<Result<String, String>>),
    Cancel,
}

#[derive(Default)]
struct LiveBufferState {
    setup_complete: bool,
    finish_requested: bool,
    has_audio_since_last_final: bool,
    finalized: String,
    interim: String,
    pending_pcm: VecDeque<Vec<u8>>,
    pending_bytes: usize,
    failure: Option<String>,
}

impl LiveBufferState {
    fn current_text(&self, replacements: &[ReplacementRule]) -> String {
        let raw = if !self.finalized.trim().is_empty() && !self.interim.trim().is_empty() {
            join_segments(&self.finalized, &self.interim)
        } else if !self.finalized.trim().is_empty() {
            self.finalized.clone()
        } else {
            self.interim.clone()
        };
        apply_replacements(raw.trim(), replacements)
    }
}

pub struct LiveTranscribeHandle {
    tx: mpsc::UnboundedSender<LiveCommand>,
}

impl LiveTranscribeHandle {
    pub fn start<F, E>(
        params: TranscriptionParams,
        on_preview: F,
        on_error: E,
    ) -> Result<Self, String>
    where
        F: Fn(String, String) + Send + Sync + 'static,
        E: Fn(String) + Send + Sync + 'static,
    {
        let api_key = params.api_key.trim().to_string();
        if api_key.is_empty() {
            return Err("Gemini API キーが設定されていません。".to_string());
        }

        let (tx, mut rx) = mpsc::unbounded_channel::<LiveCommand>();
        let state = Arc::new(Mutex::new(LiveBufferState::default()));
        let on_preview = Arc::new(on_preview);
        let on_error = Arc::new(on_error);

        tauri::async_runtime::spawn(async move {
            let mut request = match WS_ENDPOINT.into_client_request() {
                Ok(r) => r,
                Err(e) => {
                    let msg = format!("WebSocket リクエスト作成エラー: {e}");
                    state.lock().unwrap().failure = Some(msg.clone());
                    on_error(msg);
                    return;
                }
            };
            if let Ok(hv) = HeaderValue::from_str(&api_key) {
                request.headers_mut().insert("x-goog-api-key", hv);
            }

            let ws_stream = match tokio_tungstenite::connect_async(request).await {
                Ok((stream, _)) => stream,
                Err(e) => {
                    let msg = format!("ライブ接続エラー: {e}");
                    state.lock().unwrap().failure = Some(msg.clone());
                    on_error(msg.clone());
                    // Drain any finish waiter
                    while let Ok(cmd) = rx.try_recv() {
                        if let LiveCommand::Finish(reply) = cmd {
                            let _ = reply.send(Err(msg.clone()));
                        }
                    }
                    return;
                }
            };

            let (mut write, mut read) = ws_stream.split();
            let setup_json = build_live_setup_json(&params);
            if let Err(e) = write.send(Message::Text(setup_json)).await {
                let msg = format!("ライブ初期化送信エラー: {e}");
                state.lock().unwrap().failure = Some(msg.clone());
                on_error(msg);
                return;
            }

            let mut finish_waiter: Option<oneshot::Sender<Result<String, String>>> = None;

            loop {
                tokio::select! {
                    cmd = rx.recv() => {
                        match cmd {
                            Some(LiveCommand::Pcm(chunk)) => {
                                let should_send = {
                                    let mut st = state.lock().unwrap();
                                    if st.finish_requested {
                                        false
                                    } else {
                                        st.has_audio_since_last_final = true;
                                        if st.setup_complete {
                                            true
                                        } else {
                                            if st.pending_bytes + chunk.len() <= MAX_BUFFERED_PCM_BYTES {
                                                st.pending_bytes += chunk.len();
                                                st.pending_pcm.push_back(chunk.clone());
                                            }
                                            false
                                        }
                                    }
                                };
                                if should_send {
                                    let _ = write.send(Message::Text(build_live_audio_chunk_json(&chunk))).await;
                                }
                            }
                            Some(LiveCommand::Finish(reply)) => {
                                let (immediate, send_end, failure_msg) = {
                                    let mut st = state.lock().unwrap();
                                    st.finish_requested = true;
                                    if let Some(f) = st.failure.clone() {
                                        (None, false, Some(f))
                                    } else if !st.finalized.trim().is_empty() && st.interim.trim().is_empty() && !st.has_audio_since_last_final {
                                        (Some(st.current_text(&params.replacements)), false, None)
                                    } else {
                                        (None, st.setup_complete, None)
                                    }
                                };
                                if let Some(text) = immediate {
                                    let _ = write.send(Message::Close(None)).await;
                                    let _ = reply.send(Ok(text));
                                    break;
                                }
                                if let Some(err) = failure_msg {
                                    let _ = reply.send(Err(err));
                                    break;
                                }
                                if send_end {
                                    let _ = write.send(Message::Text(build_live_audio_end_json())).await;
                                }
                                finish_waiter = Some(reply);
                                // Safety timeout so Finish never hangs forever
                                let timeout_state = Arc::clone(&state);
                                let timeout_replacements = params.replacements.clone();
                                let tx_timeout = None::<()>;
                                let _ = (timeout_state, timeout_replacements, tx_timeout);
                                break_after_await_or_read(
                                    &mut read,
                                    &mut write,
                                    &state,
                                    &params,
                                    &on_preview,
                                    finish_waiter.take().unwrap(),
                                ).await;
                                break;
                            }
                            Some(LiveCommand::Cancel) | None => {
                                let _ = write.send(Message::Close(None)).await;
                                break;
                            }
                        }
                    }
                    msg = read.next() => {
                        match msg {
                            Some(Ok(Message::Text(text))) => {
                                handle_live_msg(&text, &mut write, &state, &params, &on_preview).await;
                            }
                            Some(Ok(Message::Binary(bin))) => {
                                if let Ok(text) = String::from_utf8(bin) {
                                    handle_live_msg(&text, &mut write, &state, &params, &on_preview).await;
                                }
                            }
                            Some(Ok(Message::Close(_))) | None => {
                                if let Some(reply) = finish_waiter.take() {
                                    let text = state.lock().unwrap().current_text(&params.replacements);
                                    if !text.is_empty() {
                                        let _ = reply.send(Ok(text));
                                    } else {
                                        let _ = reply.send(Err("ライブ接続が終了しました。".to_string()));
                                    }
                                }
                                break;
                            }
                            Some(Err(e)) => {
                                let err_msg = format!("ライブ受信エラー: {e}");
                                state.lock().unwrap().failure = Some(err_msg.clone());
                                on_error(err_msg.clone());
                                if let Some(reply) = finish_waiter.take() {
                                    let text = state.lock().unwrap().current_text(&params.replacements);
                                    if !text.is_empty() {
                                        let _ = reply.send(Ok(text));
                                    } else {
                                        let _ = reply.send(Err(err_msg));
                                    }
                                }
                                break;
                            }
                            _ => {}
                        }
                    }
                }
            }
        });

        Ok(Self { tx })
    }

    pub fn send_pcm_chunk(&self, pcm_bytes: Vec<u8>) {
        if !pcm_bytes.is_empty() {
            let _ = self.tx.send(LiveCommand::Pcm(pcm_bytes));
        }
    }

    pub async fn finish(self) -> Result<String, String> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(LiveCommand::Finish(reply_tx))
            .map_err(|_| "ライブセッションがすでに終了しています。".to_string())?;
        tokio::time::timeout(Duration::from_millis(2_500), reply_rx)
            .await
            .map_err(|_| "リアルタイム文字起こしの応答がタイムアウトしました。".to_string())?
            .map_err(|_| "ライブセッションからの応答がありませんでした。".to_string())?
    }

    pub fn cancel(self) {
        let _ = self.tx.send(LiveCommand::Cancel);
    }
}

async fn handle_live_msg<W>(
    raw: &str,
    write: &mut W,
    state: &Arc<Mutex<LiveBufferState>>,
    params: &TranscriptionParams,
    on_preview: &Arc<impl Fn(String, String) + Send + Sync + 'static>,
) -> bool
where
    W: SinkExt<Message> + Unpin,
{
    let update = parse_live_server_message(raw);
    if update.is_setup_complete {
        let (buffered, should_send_end) = {
            let mut st = state.lock().unwrap();
            st.setup_complete = true;
            let chunks: Vec<Vec<u8>> = st.pending_pcm.drain(..).collect();
            st.pending_bytes = 0;
            (chunks, st.finish_requested)
        };
        for chunk in buffered {
            let _ = write.send(Message::Text(build_live_audio_chunk_json(&chunk))).await;
        }
        if should_send_end {
            let _ = write.send(Message::Text(build_live_audio_end_json())).await;
        }
        return false;
    }

    let mut notify = false;
    let mut finalized_snapshot = String::new();
    let mut interim_snapshot = String::new();
    let mut should_complete = false;

    {
        let mut st = state.lock().unwrap();
        if update.has_final_field {
            let incoming = update.final_text.unwrap_or_default();
            st.finalized = merge_finalized_transcript(&st.finalized, &incoming, params.mode);
            st.interim.clear();
            st.has_audio_since_last_final = false;
            notify = true;
        }
        if let Some(interim) = update.interim_text {
            st.interim = interim;
            notify = true;
        }
        if notify {
            finalized_snapshot = apply_replacements(&st.finalized, &params.replacements);
            interim_snapshot = st.interim.clone();
        }
        if st.finish_requested
            && (update.has_final_field || update.is_turn_complete || update.is_generation_complete)
        {
            should_complete = true;
        }
    }

    if notify {
        on_preview(finalized_snapshot, interim_snapshot);
    }

    should_complete
}

async fn break_after_await_or_read<R, W>(
    read: &mut R,
    write: &mut W,
    state: &Arc<Mutex<LiveBufferState>>,
    params: &TranscriptionParams,
    on_preview: &Arc<impl Fn(String, String) + Send + Sync + 'static>,
    reply: oneshot::Sender<Result<String, String>>,
) where
    R: StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
    W: SinkExt<Message> + Unpin,
{
    let deadline = tokio::time::sleep(Duration::from_millis(2_000));
    tokio::pin!(deadline);

    loop {
        tokio::select! {
            _ = &mut deadline => {
                let text = state.lock().unwrap().current_text(&params.replacements);
                let _ = write.send(Message::Close(None)).await;
                if !text.is_empty() {
                    let _ = reply.send(Ok(text));
                } else {
                    let _ = reply.send(Err("リアルタイム文字起こしの応答がタイムアウトしました。".to_string()));
                }
                break;
            }
            msg = read.next() => {
                match msg {
                    Some(Ok(Message::Text(text))) => {
                        if handle_live_msg(&text, write, state, params, on_preview).await {
                            let final_text = state.lock().unwrap().current_text(&params.replacements);
                            let _ = write.send(Message::Close(None)).await;
                            let _ = reply.send(Ok(final_text));
                            break;
                        }
                    }
                    Some(Ok(Message::Binary(bin))) => {
                        if let Ok(text) = String::from_utf8(bin) {
                            if handle_live_msg(&text, write, state, params, on_preview).await {
                                let final_text = state.lock().unwrap().current_text(&params.replacements);
                                let _ = write.send(Message::Close(None)).await;
                                let _ = reply.send(Ok(final_text));
                                break;
                            }
                        }
                    }
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => {
                        let text = state.lock().unwrap().current_text(&params.replacements);
                        if !text.is_empty() {
                            let _ = reply.send(Ok(text));
                        } else {
                            let _ = reply.send(Err("ライブ接続が終了しました。".to_string()));
                        }
                        break;
                    }
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_params(mode: TranscriptionMode, source_text: Option<&str>) -> TranscriptionParams {
        TranscriptionParams {
            api_key: "test-key".to_string(),
            mode,
            language_code: "ja-JP".to_string(),
            custom_vocabulary: vec!["AquaGemini".to_string(), "  AquaGemini ".to_string(), "Gemini".to_string()],
            source_text: source_text.map(|s| s.to_string()),
            replacements: vec![ReplacementRule {
                id: "1".to_string(),
                from: "アクアジェミニ".to_string(),
                to: "AquaGemini".to_string(),
            }],
        }
    }

    #[test]
    fn rest_request_smart_dictation_and_edit() {
        let p = sample_params(TranscriptionMode::Smart, None);
        let j = build_rest_request_json(&[1, 2, 3], &p);
        assert_eq!(j["model"], REST_MODEL_NAME);
        assert_eq!(j["generation_config"]["transcription_config"]["mode"], "smart");
        assert_eq!(
            j["generation_config"]["transcription_config"]["custom_vocabulary"],
            json!(["AquaGemini", "Gemini"])
        );

        let pe = sample_params(TranscriptionMode::Smart, Some("元の文章です"));
        let je = build_rest_request_json(&[1, 2, 3], &pe);
        assert_eq!(
            je["generation_config"]["transcription_config"]["mode"]["type"],
            "smart"
        );
        assert_eq!(
            je["generation_config"]["transcription_config"]["mode"]["source_text"],
            "元の文章です"
        );
    }

    #[test]
    fn rest_response_trailing_model_output() {
        let resp = json!({
            "steps": [
                { "type": "user_input", "content": [{ "type": "text", "text": "ignored" }] },
                { "type": "model_output", "content": [{ "type": "text", "text": "old" }] },
                { "type": "thought", "content": [{ "type": "text", "text": "thinking" }] },
                { "type": "model_output", "content": [{ "type": "text", "text": "こんにち" }] },
                { "type": "model_output", "content": [{ "type": "text", "text": "は。" }] }
            ]
        });
        assert_eq!(parse_rest_response_text(&resp), "こんにちは。");
    }

    #[test]
    fn truncate_utf8_respects_multibyte_boundaries() {
        let s = "あいうえお"; // 15 bytes
        assert_eq!(truncate_utf8_bytes(s, 7), "あい");
        assert_eq!(truncate_utf8_bytes(s, 6), "あい");
        assert_eq!(truncate_utf8_bytes(s, 15), "あいうえお");
    }

    #[test]
    fn replacements_apply_sequentially() {
        let rules = vec![
            ReplacementRule {
                id: "1".into(),
                from: "アクアジェミニ".into(),
                to: "AquaGemini".into(),
            },
            ReplacementRule {
                id: "2".into(),
                from: "。".into(),
                to: "！".into(),
            },
        ];
        assert_eq!(
            apply_replacements("アクアジェミニです。", &rules),
            "AquaGeminiです！"
        );
    }

    #[test]
    fn live_message_parsing_and_merge() {
        let setup = parse_live_server_message(r#"{"setupComplete":{}}"#);
        assert!(setup.is_setup_complete);

        let interim = parse_live_server_message(
            r#"{"serverContent":{"interimInputTranscription":{"text":"テスト中"}}}"#,
        );
        assert_eq!(interim.interim_text.as_deref(), Some("テスト中"));

        let final_msg = parse_live_server_message(
            r#"{"serverContent":{"inputTranscription":{"text":"完了しました。"},"turnComplete":true}}"#,
        );
        assert!(final_msg.has_final_field);
        assert!(final_msg.is_turn_complete);
        assert_eq!(final_msg.final_text.as_deref(), Some("完了しました。"));

        assert_eq!(
            merge_finalized_transcript("古い", "新しい全文", TranscriptionMode::Smart),
            "新しい全文"
        );
        assert_eq!(
            merge_finalized_transcript("最初。", "次。", TranscriptionMode::Verbatim),
            "最初。次。"
        );
    }
}
