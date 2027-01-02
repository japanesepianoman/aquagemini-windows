export type TranscriptionMode = "SMART" | "VERBATIM";

export type OverlayPosition = "BOTTOM_CENTER" | "TOP_CENTER" | "BOTTOM_RIGHT";

export type DictationPhase = "IDLE" | "RECORDING" | "PROCESSING" | "DONE" | "ERROR";

export interface ReplacementRule {
  id: string;
  from: string;
  to: string;
}

export interface TranscriptionHistoryItem {
  id: string;
  timestampMillis: number;
  text: string;
  sourceText: string | null;
  targetApp: string | null;
  durationMs: number;
  mode: TranscriptionMode;
  isLive: boolean;
}

export interface AppSettings {
  apiKey: string;
  mode: TranscriptionMode;
  languageCode: string;
  customVocabulary: string[];
  replacements: ReplacementRule[];
  realtimeMode: boolean;
  pushToTalkEnabled: boolean;
  doubleTapHandsfree: boolean;
  editModeEnabled: boolean;
  hotkey: string;
  microphoneName: string | null;
  overlayPosition: OverlayPosition;
  showIdleIndicator: boolean;
  autoPaste: boolean;
  restoreClipboard: boolean;
  soundFeedback: boolean;
  muteAudioWhileRecording: boolean;
  liveFontSize: number;
  liveBoxWidth: number;
  liveBoxHeight: number;
  silenceThreshold: number;
  launchAtStartup: boolean;
  privacyMode: boolean;
  voiceSendEnabled: boolean;
  sendEnterKeyword: string;
  sendCtrlEnterKeyword: string;
}

export interface OverlaySnapshot {
  phase: DictationPhase;
  isEditMode: boolean;
  selectedChars: number;
  isLive: boolean;
  handsFree: boolean;
  level: number;
  previewFinal: string;
  previewInterim: string;
  statusMessage: string;
  targetApp: string | null;
  liveFontSize: number;
  liveBoxWidth: number;
  liveBoxHeight: number;
  maxOverlayWidth: number;
}

export interface TranscriptEventPayload {
  text: string;
  isEditMode: boolean;
  pasteOnFinish: boolean;
}

export interface ReleaseInfo {
  tagName: string;
  version: string;
  name: string;
  body: string;
  publishedAt: string;
  htmlUrl: string;
  installerUrl: string | null;
  installerName: string | null;
  installerSize: number | null;
  isNewer: boolean;
}

export interface UpdateCheckResult {
  currentVersion: string;
  latestVersion: string | null;
  hasUpdate: boolean;
  latest: ReleaseInfo | null;
  releases: ReleaseInfo[];
}

export interface UpdateProgressPayload {
  downloaded: number;
  total: number | null;
  percent: number | null;
  status: string;
}

export const HOTKEY_PRESETS = [
  { value: "RightAlt", label: "右 Alt（AquaVoice 標準）" },
  { value: "RightCtrl", label: "右 Ctrl" },
  { value: "Ctrl+Space", label: "Ctrl + Space" },
  { value: "Alt+Space", label: "Alt + Space" },
  { value: "F13", label: "F13" },
  { value: "F14", label: "F14" },
  { value: "F15", label: "F15" },
  { value: "F24", label: "F24" },
] as const;

export const LANGUAGE_PRESETS = [
  { value: "ja-JP", label: "日本語 (ja-JP)" },
  { value: "en-US", label: "English (en-US)" },
  { value: "en-GB", label: "English UK (en-GB)" },
  { value: "zh-CN", label: "中文 (zh-CN)" },
  { value: "ko-KR", label: "한국어 (ko-KR)" },
  { value: "", label: "自動検出" },
] as const;
