import { useState } from "react";
import { CloseIcon, TrashIcon } from "../components/Icons";
import type { AppSettings, ReplacementRule } from "../types";

interface DictionaryScreenProps {
  settings: AppSettings;
  onAddTerm: (term: string) => Promise<void>;
  onRemoveTerm: (term: string) => Promise<void>;
  onAddRule: (from: string, to: string) => Promise<void>;
  onRemoveRule: (id: string) => Promise<void>;
}

export function DictionaryScreen({
  settings,
  onAddTerm,
  onRemoveTerm,
  onAddRule,
  onRemoveRule,
}: DictionaryScreenProps) {
  const [termInput, setTermInput] = useState("");
  const [ruleFrom, setRuleFrom] = useState("");
  const [ruleTo, setRuleTo] = useState("");

  const handleAddTerm = async (e: React.FormEvent) => {
    e.preventDefault();
    const cleaned = termInput.trim();
    if (!cleaned) return;
    await onAddTerm(cleaned);
    setTermInput("");
  };

  const handleAddRule = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!ruleFrom.trim()) return;
    await onAddRule(ruleFrom.trim(), ruleTo);
    setRuleFrom("");
    setRuleTo("");
  };

  return (
    <div>
      <div className="page-header">
        <div>
          <h1 className="page-title">辞書・置換ルール</h1>
          <p className="page-desc">
            固有名詞や専門用語を登録すると認識精度が大幅に向上します（最大 1,000 語）。
          </p>
        </div>
      </div>

      {/* Custom Vocabulary */}
      <div className="card">
        <div className="card-title-row">
          <span className="card-title">カスタム辞書</span>
          <span className="badge aqua">
            {settings.customVocabulary.length} / 1,000
          </span>
        </div>

        <form onSubmit={handleAddTerm} style={{ display: "flex", gap: 8 }}>
          <input
            className="input"
            placeholder="例: AquaGemini, Supabase, 山田太郎"
            value={termInput}
            onChange={(e) => setTermInput(e.target.value)}
          />
          <button type="submit" className="btn btn-primary" style={{ whiteSpace: "nowrap" }}>
            追加
          </button>
        </form>

        {settings.customVocabulary.length === 0 ? (
          <p className="hint" style={{ marginTop: 12 }}>
            まだ単語が登録されていません。よく使う人名・製品名・社内用語を追加してください。
          </p>
        ) : (
          <div className="chip-list">
            {settings.customVocabulary.map((term) => (
              <span key={term} className="vocab-chip">
                <span>{term}</span>
                <button
                  className="chip-remove"
                  onClick={() => onRemoveTerm(term)}
                  title={`${term} を削除`}
                >
                  <CloseIcon size={12} />
                </button>
              </span>
            ))}
          </div>
        )}
      </div>

      {/* Replacement Rules */}
      <div className="card">
        <div className="card-title-row">
          <span className="card-title">置換ルール（Replacements）</span>
          <span className="badge">{settings.replacements.length} 件</span>
        </div>

        <form onSubmit={handleAddRule} style={{ display: "flex", gap: 8, marginBottom: 14 }}>
          <input
            className="input"
            placeholder="置換前（例: あくあじぇみに）"
            value={ruleFrom}
            onChange={(e) => setRuleFrom(e.target.value)}
          />
          <span style={{ display: "flex", alignItems: "center", color: "var(--text-muted)" }}>
            →
          </span>
          <input
            className="input"
            placeholder="置換後（例: AquaGemini）"
            value={ruleTo}
            onChange={(e) => setRuleTo(e.target.value)}
          />
          <button type="submit" className="btn btn-primary" style={{ whiteSpace: "nowrap" }}>
            登録
          </button>
        </form>

        {settings.replacements.length === 0 ? (
          <p className="hint">
            文字起こし完了後に自動で文字列を置換します。誤変換の補正や定型文展開に便利です。
          </p>
        ) : (
          <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            {settings.replacements.map((rule: ReplacementRule) => (
              <div
                key={rule.id}
                style={{
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                  padding: "9px 12px",
                  background: "var(--bg-elevated)",
                  border: "1px solid var(--border)",
                  borderRadius: 10,
                  gap: 10,
                }}
              >
                <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 13 }}>
                  <span style={{ color: "var(--text-secondary)" }}>{rule.from}</span>
                  <span style={{ color: "var(--text-muted)" }}>→</span>
                  <span style={{ color: "var(--aqua)", fontWeight: 600 }}>{rule.to || "（削除）"}</span>
                </div>
                <button
                  className="btn btn-sm btn-danger"
                  onClick={() => onRemoveRule(rule.id)}
                  title="削除"
                >
                  <TrashIcon size={13} />
                </button>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
