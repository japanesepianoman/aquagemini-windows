import { useEffect, useRef, useState } from "react";
import { api } from "./api";
import {
  BookIcon,
  HistoryIcon,
  HomeIcon,
  SettingsIcon,
  WaveIcon,
} from "./components/Icons";
import { DictionaryScreen } from "./screens/DictionaryScreen";
import { HistoryScreen } from "./screens/HistoryScreen";
import { HomeScreen } from "./screens/HomeScreen";
import { SettingsScreen } from "./screens/SettingsScreen";
import type {
  AppSettings,
  OverlaySnapshot,
  TranscriptionHistoryItem,
  UpdateCheckResult,
} from "./types";

type Tab = "home" | "dictionary" | "history" | "settings";

const DEFAULT_SETTINGS: AppSettings = {
  apiKey: "",
  mode: "SMART",
  languageCode: "ja-JP",
  customVocabulary: [],
  replacements: [],
  realtimeMode: false,
  pushToTalkEnabled: true,
  doubleTapHandsfree: false,
  editModeEnabled: true,
  hotkey: "RightAlt",
  microphoneName: null,
  overlayPosition: "BOTTOM_CENTER",
  showIdleIndicator: false,
  autoPaste: true,
  restoreClipboard: true,
  soundFeedback: true,
  muteAudioWhileRecording: true,
  liveFontSize: 15,
  liveBoxWidth: 640,
  liveBoxHeight: 156,
  silenceThreshold: 0.014,
  launchAtStartup: false,
  privacyMode: false,
  voiceSendEnabled: true,
  sendEnterKeyword: "送信して",
  sendCtrlEnterKeyword: "コントロール送信",
};

const DEFAULT_SNAPSHOT: OverlaySnapshot = {
  phase: "IDLE",
  isEditMode: false,
  selectedChars: 0,
  isLive: false,
  handsFree: false,
  level: 0,
  previewFinal: "",
  previewInterim: "",
  statusMessage: "",
  targetApp: null,
  liveFontSize: 15,
  liveBoxWidth: 640,
  liveBoxHeight: 156,
  maxOverlayWidth: 920,
};

export function App() {
  const [tab, setTab] = useState<Tab>("home");
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [history, setHistory] = useState<TranscriptionHistoryItem[]>([]);
  const [snapshot, setSnapshot] = useState<OverlaySnapshot>(DEFAULT_SNAPSHOT);
  const [padText, setPadText] = useState("");
  const [toast, setToast] = useState<string | null>(null);
  const [updateInfo, setUpdateInfo] = useState<UpdateCheckResult | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);

  const settingsRef = useRef<AppSettings>(DEFAULT_SETTINGS);
  const saveSeqRef = useRef(0);

  const applySettings = (next: AppSettings) => {
    const merged: AppSettings = { ...DEFAULT_SETTINGS, ...next };
    settingsRef.current = merged;
    setSettings(merged);
  };

  const notify = (msg: string) => {
    setToast(msg);
    window.setTimeout(() => {
      setToast((prev) => (prev === msg ? null : prev));
    }, 2600);
  };

  const runUpdateCheck = async (silent: boolean) => {
    setCheckingUpdate(true);
    try {
      const res = await api.checkForUpdates();
      setUpdateInfo(res);
      if (!silent) {
        notify(
          res.hasUpdate && res.latestVersion
            ? `新しいバージョン v${res.latestVersion} が見つかりました`
            : "最新バージョンを利用中です"
        );
      }
    } catch (e) {
      if (!silent) {
        notify(`更新確認に失敗しました: ${String(e)}`);
      }
    } finally {
      setCheckingUpdate(false);
    }
  };

  useEffect(() => {
    api
      .getSettings()
      .then((s) => applySettings(s))
      .catch(() => {});
    api.getHistory().then(setHistory).catch(() => {});
    api
      .getOverlaySnapshot()
      .then((s) => setSnapshot({ ...DEFAULT_SNAPSHOT, ...s }))
      .catch(() => {});
    // Background update check on startup
    runUpdateCheck(true);

    let unState: (() => void) | undefined;
    let unTranscript: (() => void) | undefined;

    api
      .onState((snap) => setSnapshot({ ...DEFAULT_SNAPSHOT, ...snap }))
      .then((fn) => (unState = fn));
    api
      .onTranscript((payload) => {
        api.getHistory().then(setHistory).catch(() => {});
        if (!payload.pasteOnFinish) {
          setPadText(payload.text);
          notify(payload.isEditMode ? "編集結果を反映しました" : "文字起こし完了");
        }
      })
      .then((fn) => (unTranscript = fn));

    return () => {
      unState?.();
      unTranscript?.();
    };
  }, []);

  const updateSettings = async (patch: Partial<AppSettings>) => {
    const next: AppSettings = { ...settingsRef.current, ...patch };
    settingsRef.current = next;
    setSettings(next);
    const seq = ++saveSeqRef.current;
    try {
      const saved = await api.saveSettings(next);
      if (seq === saveSeqRef.current) {
        applySettings(saved);
      }
    } catch (e) {
      notify(`設定の保存に失敗しました: ${String(e)}`);
    }
  };

  const handleAddTerm = async (term: string) => {
    const list = await api.addVocabularyTerm(term);
    setSettings((prev) => {
      const next = { ...prev, customVocabulary: list };
      settingsRef.current = next;
      return next;
    });
  };

  const handleRemoveTerm = async (term: string) => {
    const list = await api.removeVocabularyTerm(term);
    setSettings((prev) => {
      const next = { ...prev, customVocabulary: list };
      settingsRef.current = next;
      return next;
    });
  };

  const handleAddRule = async (from: string, to: string) => {
    const rules = await api.addReplacementRule(from, to);
    setSettings((prev) => {
      const next = { ...prev, replacements: rules };
      settingsRef.current = next;
      return next;
    });
  };

  const handleRemoveRule = async (id: string) => {
    const rules = await api.removeReplacementRule(id);
    setSettings((prev) => {
      const next = { ...prev, replacements: rules };
      settingsRef.current = next;
      return next;
    });
  };

  const handleDeleteHistory = async (id: string) => {
    const items = await api.deleteHistoryItem(id);
    setHistory(items);
  };

  const handleClearHistory = async () => {
    await api.clearHistory();
    setHistory([]);
    notify("履歴を削除しました");
  };

  const hasApiKey = settings.apiKey.trim().length > 0;
  const hasUpdate = updateInfo?.hasUpdate ?? false;

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand">
          <div className="brand-mark">
            <WaveIcon size={18} />
          </div>
          <div className="brand-text">
            <span className="brand-name">AquaGemini</span>
            <span className="brand-sub">Windows · Gemini</span>
          </div>
        </div>

        <nav className="nav-list">
          <button
            className={`nav-item ${tab === "home" ? "active" : ""}`}
            onClick={() => setTab("home")}
          >
            <HomeIcon />
            ホーム
          </button>
          <button
            className={`nav-item ${tab === "dictionary" ? "active" : ""}`}
            onClick={() => setTab("dictionary")}
          >
            <BookIcon />
            辞書・置換
          </button>
          <button
            className={`nav-item ${tab === "history" ? "active" : ""}`}
            onClick={() => setTab("history")}
          >
            <HistoryIcon />
            履歴
          </button>
          <button
            className={`nav-item ${tab === "settings" ? "active" : ""}`}
            onClick={() => setTab("settings")}
          >
            <SettingsIcon />
            <span style={{ flex: 1 }}>設定</span>
            {hasUpdate && (
              <span
                className="badge aqua"
                style={{ padding: "1px 6px", fontSize: 10 }}
              >
                更新
              </span>
            )}
          </button>
        </nav>

        {settings.privacyMode && (
          <div
            className="sidebar-privacy-row"
            title="プライバシーモード有効（履歴を保存しません）"
          >
            <span
              className="badge edit"
              style={{ width: "100%", justifyContent: "center", fontSize: 10.5 }}
            >
              PRIVACY · 履歴非保存
            </span>
          </div>
        )}

        <div className="sidebar-footer">
          <span>
            <span className={`status-dot ${hasApiKey ? "" : "warn"}`} />
            {hasApiKey ? "準備完了" : "APIキー未設定"}
          </span>
          <button
            onClick={() => setTab("settings")}
            style={{
              background: "none",
              border: "none",
              color: hasUpdate ? "var(--aqua)" : "var(--text-muted)",
              fontSize: 11,
              fontWeight: hasUpdate ? 700 : 400,
              cursor: "pointer",
            }}
            title="アップデートと更新履歴を確認"
          >
            v{updateInfo?.currentVersion ?? "0.1.12"}
          </button>
        </div>
      </aside>

      <main className="main-content">
        {tab === "home" && (
          <HomeScreen
            settings={settings}
            snapshot={snapshot}
            history={history}
            padText={padText}
            onPadTextChange={setPadText}
            onUpdateSettings={updateSettings}
            onNavigateSettings={() => setTab("settings")}
            onNotify={notify}
          />
        )}
        {tab === "dictionary" && (
          <DictionaryScreen
            settings={settings}
            onAddTerm={handleAddTerm}
            onRemoveTerm={handleRemoveTerm}
            onAddRule={handleAddRule}
            onRemoveRule={handleRemoveRule}
          />
        )}
        {tab === "history" && (
          <HistoryScreen
            history={history}
            privacyMode={settings.privacyMode}
            onDeleteItem={handleDeleteHistory}
            onClearAll={handleClearHistory}
            onNotify={notify}
          />
        )}
        {tab === "settings" && (
          <SettingsScreen
            settings={settings}
            updateInfo={updateInfo}
            checkingUpdate={checkingUpdate}
            onCheckUpdates={() => runUpdateCheck(false)}
            onUpdateSettings={updateSettings}
            onNotify={notify}
          />
        )}
      </main>

      {toast && <div className="toast">{toast}</div>}
    </div>
  );
}
