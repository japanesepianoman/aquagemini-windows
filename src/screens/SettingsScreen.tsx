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

export function SettingsScreen({
  settings,
  updateInfo,
  checkingUpdate,
  onCheckUpdates,
  onUpdateSettings,
  onNotify,
}: SettingsScreenProps) {
  const [apiKeyDraft, setApiKeyDraft] = useState(settings.apiKey);
  const [showKey, setShowKey] = useState(false);
  const [mics, setMics] = useState<string[]>([]);
  const [installing, setInstalling] = useState(false);
  const [progress, setProgress] = useState<UpdateProgressPayload | null>(null);
  const [expandedTag, setExpandedTag] = useState<string | null>(null);

  useEffect(() => {
    setApiKeyDraft(settings.apiKey);
  }, [settings.apiKey]);

  useEffect(() => {
    api.listMicrophones().then(setMics).catch(() => {});
  }, []);

  useEffect(() => {
    let un: (() => void) | undefined;
    api.onUpdateProgress((p) => setProgress(p)).then((fn) => (un = fn));
    return () => un?.();
  }, []);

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
              現在 v{updateInfo?.currentVersion ?? "0.1.2"}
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
            <select
              className="select"
              value={settings.hotkey}
              onChange={(e) => onUpdateSettings({ hotkey: e.target.value })}
            >
              {HOTKEY_PRESETS.map((p) => (
                <option key={p.value} value={p.value}>
                  {p.label}
                </option>
              ))}
            </select>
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
            <div className="toggle-sub">キーを押している間だけ録音し、離すと自動入力します。</div>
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
            <div className="toggle-sub">ホットキーを 2 回押すと手を離して録音でき、もう一度押すと終了します。</div>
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
            <div className="toggle-title">Edit Mode（選択テキストの音声編集）</div>
            <div className="toggle-sub">他アプリで文字を選択したまま録音すると、音声指示でその場を書き換えます。</div>
          </div>
          <button
            className={`switch ${settings.editModeEnabled ? "on" : ""}`}
            onClick={() =>
              onUpdateSettings({ editModeEnabled: !settings.editModeEnabled })
            }
            aria-label="Edit Mode 切替"
          />
        </div>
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
