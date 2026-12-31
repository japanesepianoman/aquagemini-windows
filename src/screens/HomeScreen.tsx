import { useState } from "react";
import { api } from "../api";
import { MicIcon, StopIcon, WaveIcon } from "../components/Icons";
import type { AppSettings, OverlaySnapshot } from "../types";

interface HomeScreenProps {
  settings: AppSettings;
  snapshot: OverlaySnapshot;
  padText: string;
  onPadTextChange: (val: string) => void;
  onUpdateSettings: (patch: Partial<AppSettings>) => Promise<void>;
  onNavigateSettings: () => void;
  onNotify: (msg: string) => void;
}

export function HomeScreen({
  settings,
  snapshot,
  padText,
  onPadTextChange,
  onUpdateSettings,
  onNavigateSettings,
  onNotify,
}: HomeScreenProps) {
  const [padOpen, setPadOpen] = useState(true);
  const hasApiKey = settings.apiKey.trim().length > 0;
  const isRecording = snapshot.phase === "RECORDING";
  const isProcessing = snapshot.phase === "PROCESSING";

  const handleTestToggle = async () => {
    try {
      if (isRecording) {
        await api.stopRecording();
      } else {
        const selectedSource =
          settings.mode === "SMART" && padText.trim().length > 0
            ? padText
            : null;
        await api.startRecording(true, false, selectedSource);
      }
    } catch (e) {
      onNotify(String(e));
    }
  };

  return (
    <div>
      <div className="page-header">
        <div>
          <h1 className="page-title">ホーム</h1>
          <p className="page-desc">
            どのアプリでもホットキーひとつで高精度な音声入力＆選択テキスト編集ができます。
          </p>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <button
            className="btn btn-sm"
            onClick={() => api.previewOverlay().catch((e) => onNotify(String(e)))}
          >
            オーバーレイ確認
          </button>
        </div>
      </div>

      {!hasApiKey && (
        <div
          className="card"
          style={{
            borderColor: "rgba(251, 191, 36, 0.4)",
            background: "rgba(251, 191, 36, 0.06)",
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 12,
          }}
        >
          <div>
            <div style={{ fontSize: 13.5, fontWeight: 600, color: "var(--warn)" }}>
              Gemini API キーが未設定です
            </div>
            <div style={{ fontSize: 12, color: "var(--text-secondary)", marginTop: 2 }}>
              Google AI Studio の API キーを設定すると音声入力が有効になります。
            </div>
          </div>
          <button className="btn btn-primary btn-sm" onClick={onNavigateSettings}>
            設定を開く
          </button>
        </div>
      )}

      {/* Hero Status Card */}
      <div className="card hero-card">
        <div className="hero-main">
          <div className="hero-icon">
            <WaveIcon size={24} />
          </div>
          <div>
            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
              <span style={{ fontSize: 16, fontWeight: 700 }}>
                {isRecording
                  ? "録音中…"
                  : isProcessing
                  ? "処理中…"
                  : hasApiKey
                  ? "待機中（グローバル起動 ON）"
                  : "セットアップが必要です"}
              </span>
              <span className={`badge ${settings.mode === "SMART" ? "aqua" : ""}`}>
                {settings.mode}
              </span>
              {settings.realtimeMode && <span className="badge aqua">LIVE</span>}
              {settings.editModeEnabled && <span className="badge edit">EDIT</span>}
            </div>
            <div style={{ fontSize: 12.5, color: "var(--text-secondary)", marginTop: 5 }}>
              現在のホットキー: <span className="kbd">{settings.hotkey}</span>
              <span style={{ marginLeft: 10 }}>
                辞書: {settings.customVocabulary.length} 語 · 置換: {settings.replacements.length} 件
              </span>
            </div>
          </div>
        </div>
        <button
          className={`btn ${isRecording ? "btn-danger" : "btn-primary"}`}
          onClick={handleTestToggle}
          disabled={isProcessing}
        >
          {isRecording ? <StopIcon size={15} /> : <MicIcon size={15} />}
          {isRecording ? "停止して確定" : "テスト録音"}
        </button>
      </div>

      {/* Quick Controls */}
      <div className="grid-2">
        <div className="card" style={{ marginBottom: 14 }}>
          <div className="card-title-row">
            <span className="card-title">文字起こしモード</span>
          </div>
          <div className="segmented" style={{ marginBottom: 10 }}>
            <button
              className={`seg-btn ${settings.mode === "SMART" ? "active" : ""}`}
              onClick={() => onUpdateSettings({ mode: "SMART" })}
            >
              SMART（推奨）
            </button>
            <button
              className={`seg-btn ${settings.mode === "VERBATIM" ? "active" : ""}`}
              onClick={() => onUpdateSettings({ mode: "VERBATIM" })}
            >
              VERBATIM（逐語）
            </button>
          </div>
          <p className="hint">
            {settings.mode === "SMART"
              ? "フィラー除去・自然な句読点・言い直し補正・Edit Mode に対応します。"
              : "話した言葉をそのまま正確に文字起こしします。"}
          </p>
        </div>

        <div className="card" style={{ marginBottom: 14 }}>
          <div className="card-title-row">
            <span className="card-title">入力方式</span>
          </div>
          <div className="segmented" style={{ marginBottom: 10 }}>
            <button
              className={`seg-btn ${!settings.realtimeMode ? "active" : ""}`}
              onClick={() => onUpdateSettings({ realtimeMode: false })}
            >
              標準（一括）
            </button>
            <button
              className={`seg-btn ${settings.realtimeMode ? "active" : ""}`}
              onClick={() => onUpdateSettings({ realtimeMode: true })}
            >
              リアルタイム（LIVE）
            </button>
          </div>
          <p className="hint">
            {settings.realtimeMode
              ? "gemini-transcribe-live-1 で話しながら字幕を表示します。"
              : "gemini-transcribe-1 で話し終わりに一括整形して入力します。"}
          </p>
        </div>
      </div>

      {/* Hotkey Guide */}
      <div className="card">
        <div className="card-title-row">
          <span className="card-title">基本操作（設定と連動）</span>
          <span className="badge">
            {settings.pushToTalkEnabled ? "Push-to-Talk ON" : "トグルモード"}
          </span>
        </div>
        <div className="grid-3">
          <div style={{ background: "var(--bg-elevated)", padding: "11px 13px", borderRadius: 10, minWidth: 0 }}>
            <div style={{ marginBottom: 6 }}>
              <span className="kbd">{settings.hotkey}</span>{" "}
              <span style={{ fontSize: 11.5, color: "var(--text-muted)" }}>
                {settings.pushToTalkEnabled ? "長押し" : "1回押し"}
              </span>
            </div>
            <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
              {settings.pushToTalkEnabled
                ? "押している間だけ録音し、離すとカーソル位置へ自動入力"
                : "1回押すと録音開始、もう一度押すと確定・自動入力"}
            </div>
          </div>
          <div style={{ background: "var(--bg-elevated)", padding: "11px 13px", borderRadius: 10, minWidth: 0 }}>
            <div style={{ marginBottom: 6 }}>
              {settings.pushToTalkEnabled && settings.doubleTapHandsfree ? (
                <>
                  <span className="kbd">{settings.hotkey}</span>{" "}
                  <span style={{ fontSize: 11.5, color: "var(--text-muted)" }}>×2回</span>
                </>
              ) : (
                <span className="kbd">Esc</span>
              )}
            </div>
            <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
              {settings.pushToTalkEnabled && settings.doubleTapHandsfree
                ? "ハンズフリー開始。もう一度押すと終了（Esc で中止）"
                : "録音中に押すと、文字起こしをキャンセルします"}
            </div>
          </div>
          <div style={{ background: "var(--bg-elevated)", padding: "11px 13px", borderRadius: 10, minWidth: 0 }}>
            <div style={{ marginBottom: 6 }}>
              <span className={`badge ${settings.editModeEnabled ? "edit" : ""}`}>
                {settings.editModeEnabled ? "EDIT MODE ON" : "EDIT MODE OFF"}
              </span>
            </div>
            <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
              {settings.editModeEnabled
                ? "テキストを選択したまま話すと、音声指示でその場を書き換え"
                : "設定画面で Edit Mode をオンにすると選択編集が使えます"}
            </div>
          </div>
        </div>
      </div>

      {/* Test Input Pad */}
      <div className="card">
        <div className="card-title-row" style={{ marginBottom: padOpen ? 10 : 0 }}>
          <span className="card-title">テスト入力パッド</span>
          <button className="btn btn-sm" onClick={() => setPadOpen((v) => !v)}>
            {padOpen ? "折りたたむ" : "開く"}
          </button>
        </div>
        {padOpen && (
          <>
            <textarea
              className="textarea"
              placeholder="ここに文字を入力してから「テスト録音」を押すと、SMART モードの音声編集（Edit Mode）も試せます。"
              value={padText}
              onChange={(e) => onPadTextChange(e.target.value)}
            />
            <div style={{ display: "flex", justifyContent: "space-between", marginTop: 8, alignItems: "center" }}>
              <span className="hint" style={{ marginTop: 0 }}>
                ※ テキストが入っている場合は Edit Mode、空の場合は新規文字起こしとしてテストします。
              </span>
              <div style={{ display: "flex", gap: 6 }}>
                <button
                  className="btn btn-sm"
                  onClick={() => {
                    api.copyText(padText);
                    onNotify("コピーしました");
                  }}
                  disabled={!padText}
                >
                  コピー
                </button>
                <button
                  className="btn btn-sm"
                  onClick={() => onPadTextChange("")}
                  disabled={!padText}
                >
                  クリア
                </button>
              </div>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
