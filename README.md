# AquaGemini for Windows

**AquaGemini for Windows** は、Google の音声文字起こし専用モデル **Gemini Transcribe 1**（`gemini-transcribe-1` / `gemini-transcribe-live-1`）を活用した、**AquaVoice 風の Windows デスクトップ音声入力＆音声編集アプリ**です（Tauri v2: Rust + React/TypeScript）。

Android 版 [AquaGemini](https://github.com/japanesepianoman/aquagemini) の API 設計・ダークテーマ・機能構成をベースに、Windows のどのアプリでもグローバルホットキーから即座に使えるように設計しています。

---

## 主な機能

- **グローバルホットキー（Windows 低レベルキーボードフック）**
  - **Push-to-Talk（長押し）**: `右 Alt`（既定）などを押している間だけ録音 → 離すとカーソル位置へ自動入力
  - **ハンズフリー**: ホットキーを **2 回タップ**で開始 → もう一度押して終了（`Esc` でキャンセル）
  - プリセット: `右 Alt` / `右 Ctrl` / `Ctrl + Space` / `Alt + Space` / `F13`〜`F15` / `F24`
- **AquaVoice 風フローティングオーバーレイ**
  - 録音・処理中のみ画面下部中央（変更可）にコンパクトなダークピルを表示（フォーカスを奪いません）
  - マイク音量に応じた波形アニメーション、LIVE モード時のリアルタイム字幕プレビュー、Edit Mode の **EDIT** バッジ表示
- **2 つの文字起こし方式 & 2 つのモード**
  - **標準モード（一括 / `gemini-transcribe-1`）** / **リアルタイムモード（LIVE / `gemini-transcribe-live-1`）**
  - **SMART（推奨）**: フィラー除去、自然な句読点、言い直し補正、Edit Mode 対応
  - **VERBATIM（逐語）**: 話した言葉をそのまま正確に文字起こし
- **Edit Mode（選択テキストの音声編集）**
  - 他のアプリでテキストを選択したままホットキーを押すと自動で EDIT モードになり、「もっと丁寧にして」「箇条書きにして」などの音声指示でその場を書き換えます。
  - 元のクリップボード内容を退避し、貼り付け完了後に自動復元します。
- **カスタム辞書・置換ルール・履歴・テスト入力パッド**
  - カスタム辞書（最大 1,000 語）、置換ルール（誤変換補正・定型文展開）
  - 履歴（最新 100 件・検索・ワンタップコピー・削除・編集前テキスト保持）
  - システムトレイ常駐（ウィンドウを閉じてもホットキー待機を継続）

---

## インストール（GitHub Releases）

`main` ブランチへプッシュすると、GitHub Actions（`.github/workflows/windows-build.yml`）が自動でテスト・Windows 向けインストーラー（`.exe` / `.msi`）のビルド・GitHub Releases 公開を行います。

1. [Releases](https://github.com/japanesepianoman/aquagemini-windows/releases) から `AquaGemini_*_x64-setup.exe` をダウンロードしてインストール
2. アプリを開き、「設定」タブから [Google AI Studio](https://aistudio.google.com/apikey) の Gemini API キーを保存
3. 任意のテキスト欄にカーソルを置き、`右 Alt` を長押しして話して離すだけ！

---

## ローカル開発（Windows）

```bash
npm install
npm run tauri dev
```

単体テスト・リリースビルド:

```bash
npm run build
cd src-tauri && cargo test --lib
npm run tauri build
```
