import { useMemo, useState } from "react";
import { api } from "../api";
import { CopyIcon, TrashIcon } from "../components/Icons";
import type { TranscriptionHistoryItem } from "../types";

interface HistoryScreenProps {
  history: TranscriptionHistoryItem[];
  privacyMode: boolean;
  onDeleteItem: (id: string) => Promise<void>;
  onClearAll: () => Promise<void>;
  onNotify: (msg: string) => void;
}

function formatTime(ts: number): string {
  const d = new Date(ts);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}/${pad(d.getMonth() + 1)}/${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

export function HistoryScreen({
  history,
  privacyMode,
  onDeleteItem,
  onClearAll,
  onNotify,
}: HistoryScreenProps) {
  const [query, setQuery] = useState("");

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return history;
    return history.filter(
      (item) =>
        item.text.toLowerCase().includes(q) ||
        (item.sourceText?.toLowerCase().includes(q) ?? false) ||
        (item.targetApp?.toLowerCase().includes(q) ?? false)
    );
  }, [history, query]);

  return (
    <div>
      <div className="page-header">
        <div>
          <h1 className="page-title">履歴</h1>
          <p className="page-desc">最新 100 件の文字起こし・音声編集結果を自動保存します。</p>
        </div>
        {history.length > 0 && (
          <button
            className="btn btn-sm btn-danger"
            onClick={() => {
              if (confirm("履歴をすべて削除しますか？")) {
                onClearAll();
              }
            }}
          >
            <TrashIcon size={13} />
            全削除
          </button>
        )}
      </div>

      {privacyMode && (
        <div className="card privacy-banner">
          <div>
            <div style={{ fontSize: 13, fontWeight: 600, color: "var(--edit)" }}>
              プライバシーモードがオンになっています
            </div>
            <div style={{ fontSize: 12, color: "var(--text-secondary)", marginTop: 2 }}>
              新しい文字起こし・音声編集結果は履歴に保存されません（既存の履歴は引き続き閲覧できます）。
            </div>
          </div>
          <span className="badge edit">PRIVACY ON</span>
        </div>
      )}

      <div className="card" style={{ padding: "12px 14px" }}>
        <input
          className="input"
          placeholder="テキストや入力先アプリ名で検索…"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      </div>

      {filtered.length === 0 ? (
        <div className="card" style={{ textAlign: "center", padding: "36px 20px", color: "var(--text-muted)" }}>
          {history.length === 0
            ? "まだ文字起こし履歴はありません。"
            : "条件に一致する履歴が見つかりませんでした。"}
        </div>
      ) : (
        filtered.map((item) => (
          <div key={item.id} className="history-item">
            <div className="history-meta">
              <div style={{ display: "flex", alignItems: "center", gap: 7, flexWrap: "wrap" }}>
                <span>{formatTime(item.timestampMillis)}</span>
                <span>· {(item.durationMs / 1000).toFixed(1)} 秒</span>
                <span className={`badge ${item.mode === "SMART" ? "aqua" : ""}`}>
                  {item.mode}
                </span>
                {item.isLive && <span className="badge aqua">LIVE</span>}
                {item.sourceText && <span className="badge edit">EDIT</span>}
                {item.targetApp && (
                  <span style={{ color: "var(--text-secondary)" }}>
                    {item.targetApp}
                  </span>
                )}
              </div>
              <div style={{ display: "flex", gap: 6 }}>
                <button
                  className="btn btn-sm"
                  onClick={() => {
                    api.copyText(item.text);
                    onNotify("コピーしました");
                  }}
                >
                  <CopyIcon size={12} />
                  コピー
                </button>
                <button
                  className="btn btn-sm"
                  onClick={() => onDeleteItem(item.id)}
                  title="削除"
                >
                  <TrashIcon size={12} />
                </button>
              </div>
            </div>

            <div className="history-text">{item.text || "（空の結果）"}</div>
            {item.sourceText && (
              <div className="history-source">
                <div style={{ fontSize: 10.5, fontWeight: 700, color: "var(--edit)", marginBottom: 2 }}>
                  編集前
                </div>
                {item.sourceText}
              </div>
            )}
          </div>
        ))
      )}
    </div>
  );
}
