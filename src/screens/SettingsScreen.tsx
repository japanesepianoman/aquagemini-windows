import { useEffect, useState } from "react";
import { api } from "../api";
import {
  HOTKEY_PRESETS,
  LANGUAGE_PRESETS,
  type AppSettings,
  type OverlayPosition,
  type UpdateCheckResult,
  type UpdateProgressPayload,
} from "../types";

interface SettingsScreenProps {
  settings: AppSettings;
  updateInfo: UpdateCheckResult | null;
  checkingUpdate: boolean;
  onCheckUpdates: () => Promise<void>;
  onUpdateSettings: (patch: Partial<AppSettings>) => Promise<void>;
  onNotify: (msg: string) => void;
}

function formatDate(iso: string): string {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}/${pad(d.getMonth() + 1)}/${pad(d.getDate())}`;
}

function formatBytes(bytes: number | null): string {
  if (!bytes || bytes <= 0) return "";
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function formatCapturedHotkey(e: KeyboardEvent): string | null {
  if (e.code === "Escape") return null;

  // Map standalone modifier keys by physical side (`code`).
  const standaloneModMap: Record<string, string> = {
    AltRight: "RightAlt",
    AltLeft: "LeftAlt",
    ControlRight: "RightCtrl",
    ControlLeft: "LeftCtrl",
    ShiftRight: "RightShift",
    ShiftLeft: "LeftShift",
    MetaRight: "RightWin",
    MetaLeft: "LeftWin",
  };
  if (e.code in standaloneModMap) {
    // Only return immediately for standalone modifiers when no other modifier is held.
    const otherMod =
      ((e.ctrlKey && !e.code.startsWith("Control")) ||
        (e.altKey && !e.code.startsWith("Alt")) ||
        (e.shiftKey && !e.code.startsWith("Shift")) ||
        (e.metaKey && !e.code.startsWith("Meta")));
    if (!otherMod) return standaloneModMap[e.code];
    return "__MOD_PENDING__";
  }

  let mainKey: string | null = null;
  if (e.code.startsWith("Key") && e.code.length === 4) {
    mainKey = e.code.slice(3).toUpperCase();
  } else if (e.code.startsWith("Digit") && e.code.length === 6) {
    mainKey = e.code.slice(5);
  } else if (/^F([1-9]|1[0-9]|2[0-4])$/.test(e.code)) {
    mainKey = e.code;
  } else {
    const specialMap: Record<string, string> = {
      Space: "Space",
      Tab: "Tab",
      CapsLock: "CapsLock",
      Insert: "Insert",
      Delete: "Delete",
      Home: "Home",
      End: "End",
      PageUp: "PageUp",
      PageDown: "PageDown",
      Pause: "Pause",
      ScrollLock: "ScrollLock",
      PrintScreen: "PrintScreen",
      Backquote: "Backquote",
      Semicolon: "Semicolon",
      Slash: "Slash",
      BracketLeft: "BracketLeft",
      Backslash: "Backslash",
      BracketRight: "BracketRight",
      Quote: "Quote",
      Comma: "Comma",
      Minus: "Minus",
      Period: "Period",
      Equal: "Equal",
    };
    mainKey = specialMap[e.code] ?? null;
  }

  if (!mainKey) return "__MOD_PENDING__";

  const parts: string[] = [];
  if (e.ctrlKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  if (e.metaKey) parts.push("Win");
  parts.push(mainKey);
  return parts.join("+");
}

export function SettingsScreen({
  settings,
  updateInfo,
  checkingUpdate,
  onCheckUpdates,
  onUpdateSettings,
  onNotify,
}: SettingsScreenProps) {
  const [apiKeyDraft, setApiKeyDraft] = useState(settings.apiKey);
  const [enterKeywordDraft, setEnterKeywordDraft] = useState(
    settings.sendEnterKeyword ?? "送信して"
  );
  const [ctrlEnterKeywordDraft, setCtrlEnterKeywordDraft] = useState(
    settings.sendCtrlEnterKeyword ?? "コントロール送信"
  );
  const [showKey, setShowKey] = useState(false);
  const [mics, setMics] = useState<string[]>([]);
  const [installing, setInstalling] = useState(false);
  const [progress, setProgress] = useState<UpdateProgressPayload | null>(null);
  const [expandedTag, setExpandedTag] = useState<string | null>(null);
  const [recordingHotkey, setRecordingHotkey] = useState(false);

  useEffect(() => {
    setApiKeyDraft(settings.apiKey);
  }, [settings.apiKey]);

  useEffect(() => {
    const next = settings.sendEnterKeyword ?? "送信して";
    setEnterKeywordDraft((prev) => (prev.trim() === next.trim() ? prev : next));
  }, [settings.sendEnterKeyword]);

  useEffect(() => {
    const next = settings.sendCtrlEnterKeyword ?? "コントロール送信";
    setCtrlEnterKeywordDraft((prev) =>
      prev.trim() === next.trim() ? prev : next
    );
  }, [settings.sendCtrlEnterKeyword]);

  useEffect(() => {
    api.listMicrophones().then(setMics).catch(() => {});
  }, []);

  useEffect(() => {
    let un: (() => void) | undefined;
    api.onUpdateProgress((p) => setProgress(p)).then((fn) => (un = fn));
    return () => un?.();
  }, []);

  useEffect(() => {
    if (!recordingHotkey) return;
    let pendingModifier: string | null = null;

    const onKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();

      if (e.code === "Escape") {
        setRecordingHotkey(false);
        return;
      }

      const result = formatCapturedHotkey(e);
      if (result === null) {
        setRecordingHotkey(false);
        return;
      }
      if (result === "__MOD_PENDING__") return;

      // For single modifier keys (e.g. RightAlt), wait for keyup so Ctrl+Space combos work cleanly.
      const isStandaloneMod = [
        "RightAlt",
        "LeftAlt",
        "RightCtrl",
        "LeftCtrl",
        "RightShift",
        "LeftShift",
        "RightWin",
        "LeftWin",
      ].includes(result);

      if (isStandaloneMod) {
        pendingModifier = result;
        return;
      }

      pendingModifier = null;
      setRecordingHotkey(false);
      onUpdateSettings({ hotkey: result });
      onNotify(`ホットキーを ${result} に変更しました`);
    };

    const onKeyUp = (e: KeyboardEvent) => {
      if (!pendingModifier) return;
      e.preventDefault();
      e.stopPropagation();
      const chosen = pendingModifier;
      pendingModifier = null;
      setRecordingHotkey(false);
      onUpdateSettings({ hotkey: chosen });
      onNotify(`ホットキーを ${chosen} に変更しました`);
    };

    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("keyup", onKeyUp, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("keyup", onKeyUp, true);
    };
  }, [recordingHotkey, onUpdateSettings, onNotify]);

  const handleSaveKey = async () => {
    await onUpdateSettings({ apiKey: apiKeyDraft.trim() });
    onNotify("API キーを保存しました");
  };

  const handleInstallUpdate = async () => {
    const latest = updateInfo?.latest;
    if (!latest?.installerUrl || !latest?.installerName) {
      onNotify("インストーラー URL が見つかりません");
      return;
    }
    setInstalling(true);
    setProgress({
      downloaded: 0,
      total: latest.installerSize,
      percent: 0,
      status: "ダウンロードを準備しています…",
    });
    try {
      await api.downloadAndInstallUpdate(
        latest.installerUrl,
        latest.installerName
      );
      onNotify("インストーラーを起動しています…");
    } catch (e) {
      onNotify(String(e));
      setInstalling(false);
      setProgress(null);
    }
  };

  return (
    <div>
      <div className="page-header">
        <div>
          <h1 className="page-title">設定</h1>
          <p className="page-desc">
            Gemini API キー、ホットキー、マイク、アップデートを管理します。
          </p>
        </div>
      </div>

      {/* Updates & Changelog */}
      <div
        className="card"
        style={
          updateInfo?.hasUpdate
            ? {
                borderColor: "var(--aqua-border)",
                background:
                  "linear-gradient(135deg, rgba(14, 34, 49, 0.92), var(--bg-surface))",
              }
            : undefined
        }
      >
        <div className="card-title-row">
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <span className="card-title">アップデート・更新履歴</span>
            <span className="badge">
              現在 v{updateInfo?.currentVersion ?? "0.1.12"}
            </span>
            {updateInfo?.hasUpdate && updateInfo.latestVersion && (
              <span className="badge aqua">
                新バージョン v{updateInfo.latestVersion}
              </span>
            )}
          </div>
          <button
            className="btn btn-sm"
            onClick={onCheckUpdates}
            disabled={checkingUpdate || installing}
          >
            {checkingUpdate ? "確認中…" : "アップデートを確認"}
          </button>
        </div>

        {updateInfo?.hasUpdate && updateInfo.latest && (
          <div
            style={{
              background: "var(--bg-deep)",
              border: "1px solid var(--aqua-border)",
              borderRadius: 12,
              padding: "13px 15px",
              marginBottom: 12,
            }}
          >
            <div
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                gap: 12,
                flexWrap: "wrap",
              }}
            >
              <div>
                <div style={{ fontSize: 13.5, fontWeight: 700, color: "var(--aqua)" }}>
                  {updateInfo.latest.name || `v${updateInfo.latest.version}`} が利用可能です
                </div>
                <div style={{ fontSize: 11.5, color: "var(--text-secondary)", marginTop: 2 }}>
                  公開日: {formatDate(updateInfo.latest.publishedAt)}
                  {updateInfo.latest.installerSize
                    ? ` · ${formatBytes(updateInfo.latest.installerSize)}`
                    : ""}
                </div>
              </div>
              <button
                className="btn btn-primary btn-sm"
                onClick={handleInstallUpdate}
                disabled={installing}
              >
                {installing ? "アップデート中…" : "今すぐアップデート"}
              </button>
            </div>

            {progress && (
              <div style={{ marginTop: 10 }}>
                <div
                  style={{
                    display: "flex",
                    justifyContent: "space-between",
                    fontSize: 11.5,
                    color: "var(--text-secondary)",
                    marginBottom: 5,
                  }}
                >
                  <span>{progress.status}</span>
                  <span>
                    {progress.percent !== null ? `${progress.percent}%` : ""}
                  </span>
                </div>
                <div
                  style={{
                    height: 6,
                    background: "var(--bg-elevated)",
                    borderRadius: 99,
                    overflow: "hidden",
                  }}
                >
                  <div
                    style={{
                      width: `${progress.percent ?? 30}%`,
                      height: "100%",
                      background: "linear-gradient(90deg, var(--aqua), var(--aqua-2))",
                      transition: "width 0.15s ease",
                    }}
                  />
                </div>
              </div>
            )}
          </div>
        )}

        {updateInfo && updateInfo.releases.length > 0 ? (
          <div
            style={{
              display: "flex",
              flexDirection: "column",
              gap: 8,
              maxHeight: 220,
              overflowY: "auto",
            }}
          >
            {updateInfo.releases.map((rel, idx) => {
              const isOpen =
                expandedTag === rel.tagName || (expandedTag === null && idx === 0);
              return (
                <div
                  key={rel.tagName}
                  style={{
                    background: "var(--bg-elevated)",
                    border: "1px solid var(--border)",
                    borderRadius: 10,
                    padding: "9px 12px",
                  }}
                >
                  <button
                    onClick={() =>
                      setExpandedTag(isOpen ? "__none__" : rel.tagName)
                    }
                    style={{
                      width: "100%",
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      background: "none",
                      border: "none",
                      color: "var(--text-primary)",
                      cursor: "pointer",
                      fontSize: 12.5,
                      fontWeight: 600,
                      textAlign: "left",
                    }}
                  >
                    <span style={{ display: "flex", alignItems: "center", gap: 8 }}>
                      <span>{rel.tagName}</span>
                      {rel.isNewer && <span className="badge aqua">NEW</span>}
                      {rel.version === updateInfo.currentVersion && (
                        <span className="badge success">現在</span>
                      )}
                    </span>
                    <span style={{ fontSize: 11.5, color: "var(--text-muted)", fontWeight: 400 }}>
                      {formatDate(rel.publishedAt)}
                    </span>
                  </button>
                  {isOpen && (
                    <div
                      style={{
                        marginTop: 8,
                        paddingTop: 8,
                        borderTop: "1px solid rgba(49, 58, 77, 0.5)",
                        fontSize: 12,
                        color: "var(--text-secondary)",
                        whiteSpace: "pre-wrap",
                        lineHeight: 1.55,
                      }}
                    >
                      {rel.body.trim() || "リリースノートはありません。"}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        ) : (
          <p className="hint" style={{ marginTop: 0 }}>
            「アップデートを確認」を押すと、GitHub Releases から最新バージョンと過去の更新履歴を取得します。
          </p>
        )}
      </div>

      {/* API Key */}
      <div className="card">
        <div className="card-title-row">
          <span className="card-title">Gemini API キー</span>
          <span className={`badge ${settings.apiKey ? "success" : "error"}`}>
            {settings.apiKey ? "設定済み" : "未設定"}
          </span>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <input
            className="input"
            type={showKey ? "text" : "password"}
            placeholder="AIza..."
            value={apiKeyDraft}
            onChange={(e) => setApiKeyDraft(e.target.value)}
          />
          <button className="btn" onClick={() => setShowKey((v) => !v)}>
            {showKey ? "隠す" : "表示"}
          </button>
          <button className="btn btn-primary" onClick={handleSaveKey}>
            保存
          </button>
        </div>
        <p className="hint">
          キーはこの PC のローカルデータ領域のみに保存されます。Google AI Studio で作成できます。
        </p>
      </div>

      {/* Hotkey & Input */}
      <div className="card">
        <div className="card-title-row">
          <span className="card-title">ホットキー・入力操作</span>
        </div>
        <div className="grid-2" style={{ marginBottom: 12 }}>
          <div>
            <label className="label">起動ホットキー</label>
            <div style={{ display: "flex", gap: 6 }}>
              <select
                className="select"
                value={settings.hotkey}
                onChange={(e) => onUpdateSettings({ hotkey: e.target.value })}
              >
                {!HOTKEY_PRESETS.some((p) => p.value === settings.hotkey) && (
                  <option value={settings.hotkey}>
                    カスタム: {settings.hotkey}
                  </option>
                )}
                {HOTKEY_PRESETS.map((p) => (
                  <option key={p.value} value={p.value}>
                    {p.label}
                  </option>
                ))}
              </select>
              <button
                className={`btn btn-sm ${recordingHotkey ? "btn-primary" : ""}`}
                style={{ whiteSpace: "nowrap", flexShrink: 0 }}
                onClick={() => setRecordingHotkey((v) => !v)}
              >
                {recordingHotkey ? "キー待ち…" : "キー入力で設定"}
              </button>
            </div>
            {recordingHotkey && (
              <p className="hint" style={{ color: "var(--aqua)" }}>
                設定したいキー（または Ctrl+Shift+Z 等）を押してください。Esc でキャンセルします。
              </p>
            )}
          </div>
          <div>
            <label className="label">認識言語</label>
            <select
              className="select"
              value={settings.languageCode}
              onChange={(e) => onUpdateSettings({ languageCode: e.target.value })}
            >
              {LANGUAGE_PRESETS.map((l) => (
                <option key={l.value || "auto"} value={l.value}>
                  {l.label}
                </option>
              ))}
            </select>
          </div>
        </div>

        <div className="toggle-row">
          <div>
            <div className="toggle-title">Push-to-Talk（長押し録音）</div>
            <div className="toggle-sub">
              {settings.pushToTalkEnabled
                ? `${settings.hotkey} を押している間だけ録音し、離すと自動入力します。`
                : `オフ時は ${settings.hotkey} を 1 回押して開始、もう一度押して終了（トグル）します。`}
            </div>
          </div>
          <button
            className={`switch ${settings.pushToTalkEnabled ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({ pushToTalkEnabled: !settings.pushToTalkEnabled })
            }
            aria-label="Push-to-Talk 切替"
          />
        </div>

        <div className="toggle-row">
          <div>
            <div className="toggle-title">ダブルタップでハンズフリー</div>
            <div className="toggle-sub">
              {settings.pushToTalkEnabled
                ? `${settings.hotkey} を 2 回押すと手を離して録音でき、もう一度押すと終了します。`
                : "Push-to-Talk がオフのため、現在は常に 1 回押しトグルで動作します。"}
            </div>
          </div>
          <button
            className={`switch ${settings.doubleTapHandsfree ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({ doubleTapHandsfree: !settings.doubleTapHandsfree })
            }
            aria-label="ハンズフリー切替"
          />
        </div>

        <div className="toggle-row">
          <div>
            <div className="toggle-title">音声フィードバック音（開始／停止チャイム）</div>
            <div className="toggle-sub">
              録音開始・停止・キャンセル時に控えめなチャイム音を鳴らします。
            </div>
            <div style={{ display: "flex", gap: 6, marginTop: 6 }}>
              <button
                className="btn btn-sm"
                onClick={() => api.playSoundCue("start")}
              >
                開始音を試聴
              </button>
              <button
                className="btn btn-sm"
                onClick={() => api.playSoundCue("stop")}
              >
                停止音を試聴
              </button>
            </div>
          </div>
          <button
            className={`switch ${settings.soundFeedback ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({ soundFeedback: !settings.soundFeedback })
            }
            aria-label="音声フィードバック音切替"
          />
        </div>

        <div className="toggle-row">
          <div>
            <div className="toggle-title">録音中はバックグラウンド音声をミュート</div>
            <div className="toggle-sub">
              開始チャイム再生後にスピーカー出力をミュートし、終了／キャンセル時に解除してから停止チャイムを鳴らします（元々ミュート時は維持）。
            </div>
          </div>
          <button
            className={`switch ${settings.muteAudioWhileRecording ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({
                muteAudioWhileRecording: !settings.muteAudioWhileRecording,
              })
            }
            aria-label="録音中ミュート切替"
          />
        </div>

        <div className="toggle-row">
          <div>
            <div className="toggle-title">Edit Mode（選択テキストの音声編集）</div>
            <div className="toggle-sub">
              他アプリで文字を選択したまま録音すると、音声指示でその場を書き換えます（Windows UI Automation で選択範囲のみを直接取得します）。
            </div>
          </div>
          <button
            className={`switch ${settings.editModeEnabled ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({ editModeEnabled: !settings.editModeEnabled })
            }
            aria-label="Edit Mode 切替"
          />
        </div>

        <div
          className="toggle-row"
          style={
            settings.voiceSendEnabled
              ? { borderBottom: "none", paddingBottom: 8 }
              : undefined
          }
        >
          <div>
            <div className="toggle-title">音声コマンド送信（自動 Enter / Ctrl+Enter）</div>
            <div className="toggle-sub">
              発話の末尾に指定キーワードを話すと、その語句を取り除いて Enter または Ctrl+Enter を自動送信します（Slack / Teams / ChatGPT / Claude Code 等に便利です）。
            </div>
          </div>
          <button
            className={`switch ${settings.voiceSendEnabled ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({ voiceSendEnabled: !settings.voiceSendEnabled })
            }
            aria-label="音声コマンド送信切替"
          />
        </div>

        {settings.voiceSendEnabled && (
          <div
            style={{
              marginTop: 4,
              padding: "11px 13px",
              background: "var(--bg-elevated)",
              borderRadius: 10,
              border: "1px solid var(--border)",
            }}
          >
            <div className="grid-2">
              <div>
                <label className="label">Enter 送信コマンド</label>
                <input
                  className="input"
                  type="text"
                  placeholder="送信して"
                  value={enterKeywordDraft}
                  onChange={(e) => {
                    const val = e.target.value;
                    setEnterKeywordDraft(val);
                    if (!(e.nativeEvent as InputEvent).isComposing) {
                      onUpdateSettings({ sendEnterKeyword: val });
                    }
                  }}
                  onCompositionEnd={(e) => {
                    const val = e.currentTarget.value;
                    setEnterKeywordDraft(val);
                    onUpdateSettings({ sendEnterKeyword: val });
                  }}
                  onBlur={() => {
                    const trimmed = enterKeywordDraft.trim();
                    setEnterKeywordDraft(trimmed);
                    if (trimmed !== settings.sendEnterKeyword) {
                      onUpdateSettings({ sendEnterKeyword: trimmed });
                    }
                  }}
                />
              </div>
              <div>
                <label className="label">Ctrl+Enter 送信コマンド</label>
                <input
                  className="input"
                  type="text"
                  placeholder="コントロール送信"
                  value={ctrlEnterKeywordDraft}
                  onChange={(e) => {
                    const val = e.target.value;
                    setCtrlEnterKeywordDraft(val);
                    if (!(e.nativeEvent as InputEvent).isComposing) {
                      onUpdateSettings({ sendCtrlEnterKeyword: val });
                    }
                  }}
                  onCompositionEnd={(e) => {
                    const val = e.currentTarget.value;
                    setCtrlEnterKeywordDraft(val);
                    onUpdateSettings({ sendCtrlEnterKeyword: val });
                  }}
                  onBlur={() => {
                    const trimmed = ctrlEnterKeywordDraft.trim();
                    setCtrlEnterKeywordDraft(trimmed);
                    if (trimmed !== settings.sendCtrlEnterKeyword) {
                      onUpdateSettings({ sendCtrlEnterKeyword: trimmed });
                    }
                  }}
                />
              </div>
            </div>
            <p className="hint" style={{ marginTop: 8 }}>
              例：文章の最後に「{enterKeywordDraft.trim() || "送信して"}」と話すとコマンド文字を除去して Enter、「{ctrlEnterKeywordDraft.trim() || "コントロール送信"}」と話すと Ctrl+Enter を送信します（空欄時は標準コマンド「送信して」「コントロール送信」等で動作します）。
            </p>
          </div>
        )}
      </div>

      {/* Microphone & Clipboard */}
      <div className="card">
        <div className="card-title-row">
          <span className="card-title">マイク・貼り付け・オーバーレイ</span>
        </div>
        <div className="grid-2" style={{ marginBottom: 12 }}>
          <div>
            <label className="label">使用マイク</label>
            <select
              className="select"
              value={settings.microphoneName ?? ""}
              onChange={(e) =>
                onUpdateSettings({
                  microphoneName: e.target.value ? e.target.value : null,
                })
              }
            >
              <option value="">Windows の既定のマイク</option>
              {mics.map((m) => (
                <option key={m} value={m}>
                  {m}
                </option>
              ))}
            </select>
          </div>
          <div>
            <label className="label">フローティングバー表示位置</label>
            <select
              className="select"
              value={settings.overlayPosition}
              onChange={(e) =>
                onUpdateSettings({
                  overlayPosition: e.target.value as OverlayPosition,
                })
              }
            >
              <option value="BOTTOM_CENTER">画面下部中央（おすすめ）</option>
              <option value="TOP_CENTER">画面上部中央</option>
              <option value="BOTTOM_RIGHT">画面右下</option>
            </select>
          </div>
        </div>

        <div style={{ marginBottom: 14, padding: "11px 13px", background: "var(--bg-elevated)", borderRadius: 10, border: "1px solid var(--border)" }}>
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", marginBottom: 8 }}>
            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
              <label className="label" style={{ marginBottom: 0 }}>ライブテキストの文字サイズ</label>
              <span className="badge aqua">{settings.liveFontSize ?? 15}px</span>
            </div>
            <button
              className="btn btn-sm"
              onClick={() => api.previewOverlay().catch((e) => onNotify(String(e)))}
            >
              オーバーレイで確認
            </button>
          </div>
          <input
            type="range"
            min={12}
            max={28}
            step={1}
            value={settings.liveFontSize ?? 15}
            onChange={(e) =>
              onUpdateSettings({ liveFontSize: Number(e.target.value) })
            }
            style={{ width: "100%", accentColor: "var(--aqua)", cursor: "pointer" }}
          />
          <div
            style={{
              marginTop: 8,
              padding: "6px 10px",
              borderRadius: 8,
              background: "var(--bg-deep)",
              fontSize: `${settings.liveFontSize ?? 15}px`,
              lineHeight: 1.45,
              color: "var(--text-primary)",
            }}
          >
            プレビュー：<span style={{ color: "var(--aqua)" }}>話した文字がこの大きさで表示されます</span>
          </div>

          <div style={{ marginTop: 12, paddingTop: 10, borderTop: "1px solid rgba(49, 58, 77, 0.5)" }}>
            <div style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 6 }}>
              <label className="label" style={{ marginBottom: 0 }}>テキストボックスの最大横幅</label>
              <span className="badge aqua">{settings.liveBoxWidth ?? 640}px</span>
            </div>
            <input
              type="range"
              min={360}
              max={920}
              step={20}
              value={settings.liveBoxWidth ?? 640}
              onChange={(e) =>
                onUpdateSettings({ liveBoxWidth: Number(e.target.value) })
              }
              style={{ width: "100%", accentColor: "var(--aqua)", cursor: "pointer" }}
            />
          </div>

          <div style={{ marginTop: 12, paddingTop: 10, borderTop: "1px solid rgba(49, 58, 77, 0.5)" }}>
            <div style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 6 }}>
              <label className="label" style={{ marginBottom: 0 }}>テキストボックスの最大高さ</label>
              <span className="badge aqua">{settings.liveBoxHeight ?? 156}px</span>
            </div>
            <input
              type="range"
              min={96}
              max={280}
              step={12}
              value={settings.liveBoxHeight ?? 156}
              onChange={(e) =>
                onUpdateSettings({ liveBoxHeight: Number(e.target.value) })
              }
              style={{ width: "100%", accentColor: "var(--aqua)", cursor: "pointer" }}
            />
            <p className="hint" style={{ marginTop: 4 }}>
              文字が増えると最大横幅・高さまで自動で広がり、上限に達すると文字サイズを縮小します。さらに長くなった場合は冒頭をフェードアウトして常に最終行を表示します（プレビュー表示中にスライダーを動かすと即座に反映されます）。
            </p>
          </div>
        </div>

        <div className="toggle-row">
          <div>
            <div className="toggle-title">カーソル位置へ自動貼り付け</div>
            <div className="toggle-sub">変換後にアクティブなアプリへ Ctrl+V で自動入力します。</div>
          </div>
          <button
            className={`switch ${settings.autoPaste ? "on" : ""}`}
            onClick={() => onUpdateSettings({ autoPaste: !settings.autoPaste })}
            aria-label="自動貼り付け切替"
          />
        </div>

        <div className="toggle-row">
          <div>
            <div className="toggle-title">元のクリップボード内容を復元</div>
            <div className="toggle-sub">貼り付け完了後に、以前コピーしていた内容を自動で戻します。</div>
          </div>
          <button
            className={`switch ${settings.restoreClipboard ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({ restoreClipboard: !settings.restoreClipboard })
            }
            aria-label="クリップボード復元切替"
          />
        </div>

        <div className="toggle-row">
          <div>
            <div className="toggle-title">待機中もフローティングバーを表示</div>
            <div className="toggle-sub">オフの場合、録音・処理中のみコンパクトなピルを表示します。</div>
          </div>
          <button
            className={`switch ${settings.showIdleIndicator ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({ showIdleIndicator: !settings.showIdleIndicator })
            }
            aria-label="待機表示切替"
          />
        </div>
      </div>

      {/* General & Privacy */}
      <div className="card">
        <div className="card-title-row">
          <span className="card-title">一般・プライバシー</span>
        </div>

        <div className="toggle-row">
          <div>
            <div className="toggle-title">Windows 起動時に自動起動</div>
            <div className="toggle-sub">
              Windows にサインインした際、AquaGemini を自動で起動して待機状態にします。
            </div>
          </div>
          <button
            className={`switch ${settings.launchAtStartup ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({ launchAtStartup: !settings.launchAtStartup })
            }
            aria-label="Windows 起動時に自動起動切替"
          />
        </div>

        <div className="toggle-row">
          <div>
            <div className="toggle-title">プライバシーモード（履歴に保存しない）</div>
            <div className="toggle-sub">
              オンの間は新しい文字起こし・編集結果をローカル履歴に保存しません。既存の履歴は削除されません。
            </div>
          </div>
          <button
            className={`switch ${settings.privacyMode ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({ privacyMode: !settings.privacyMode })
            }
            aria-label="プライバシーモード切替"
          />
        </div>
      </div>

      {/* Cost & Spec */}
      <div className="card">
        <div className="card-title-row">
          <span className="card-title">モデル・コスト目安（BYOK）</span>
        </div>
        <div style={{ fontSize: 12.5, color: "var(--text-secondary)", lineHeight: 1.7 }}>
          <div>・標準モード（一括）: <code>gemini-transcribe-1</code>（約 $0.0032 / 分）</div>
          <div>・リアルタイム（LIVE）: <code>gemini-transcribe-live-1</code>（約 $0.0064 / 分）</div>
          <div>・待機中や無音キャンセル時は API を消費しません。</div>
        </div>
      </div>
    </div>
  );
}
