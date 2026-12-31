import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppSettings,
  OverlaySnapshot,
  ReplacementRule,
  TranscriptEventPayload,
  TranscriptionHistoryItem,
  UpdateCheckResult,
  UpdateProgressPayload,
} from "./types";

export const api = {
  getSettings: () => invoke<AppSettings>("get_settings"),
  saveSettings: (settings: AppSettings) =>
    invoke<AppSettings>("save_settings", { settings }),
  addVocabularyTerm: (term: string) =>
    invoke<string[]>("add_vocabulary_term", { term }),
  removeVocabularyTerm: (term: string) =>
    invoke<string[]>("remove_vocabulary_term", { term }),
  addReplacementRule: (from: string, to: string) =>
    invoke<ReplacementRule[]>("add_replacement_rule", { from, to }),
  removeReplacementRule: (id: string) =>
    invoke<ReplacementRule[]>("remove_replacement_rule", { id }),
  getHistory: () => invoke<TranscriptionHistoryItem[]>("get_history"),
  deleteHistoryItem: (id: string) =>
    invoke<TranscriptionHistoryItem[]>("delete_history_item", { id }),
  clearHistory: () => invoke<void>("clear_history"),
  listMicrophones: () => invoke<string[]>("list_microphones"),
  getOverlaySnapshot: () => invoke<OverlaySnapshot>("get_overlay_snapshot"),
  startRecording: (
    handsFree: boolean,
    pasteOnFinish: boolean,
    sourceText?: string | null
  ) =>
    invoke<void>("start_recording", {
      handsFree,
      pasteOnFinish,
      sourceText: sourceText ?? null,
    }),
  stopRecording: () => invoke<void>("stop_recording"),
  cancelRecording: () => invoke<void>("cancel_recording"),
  copyText: (text: string) => invoke<void>("copy_text", { text }),
  previewOverlay: () => invoke<void>("preview_overlay"),
  checkForUpdates: () => invoke<UpdateCheckResult>("check_for_updates"),
  downloadAndInstallUpdate: (url: string, fileName: string) =>
    invoke<void>("download_and_install_update", { url, fileName }),
  playSoundCue: (cue: "start" | "stop" | "cancel") =>
    invoke<void>("play_sound_cue", { cue }),

  onState: (cb: (snapshot: OverlaySnapshot) => void): Promise<UnlistenFn> =>
    listen<OverlaySnapshot>("aquagemini://state", (e) => cb(e.payload)),
  onLevel: (cb: (level: number) => void): Promise<UnlistenFn> =>
    listen<number>("aquagemini://level", (e) => cb(e.payload)),
  onTranscript: (
    cb: (payload: TranscriptEventPayload) => void
  ): Promise<UnlistenFn> =>
    listen<TranscriptEventPayload>("aquagemini://transcript", (e) =>
      cb(e.payload)
    ),
  onUpdateProgress: (
    cb: (payload: UpdateProgressPayload) => void
  ): Promise<UnlistenFn> =>
    listen<UpdateProgressPayload>("aquagemini://update-progress", (e) =>
      cb(e.payload)
    ),
};
