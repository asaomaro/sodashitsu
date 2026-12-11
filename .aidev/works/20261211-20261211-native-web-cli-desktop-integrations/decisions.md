# 設計・受入判断メモ: 残る CLI・デスクトップとの画面連携の正式受入（T13.04.cli-desktop-integrations）

## D1: 製品コード無変更・実ブラウザー観測の設計
- 採用済み Vue（`AskDialog.vue` + Shadow DOM `<ask-form>`、`DisplaySurface.vue` / `DisplayPanelHead.vue` / `DisplayFrame.vue`、`SettingsDialog.vue` / `ExtensionSettings.vue`）および `sodactl ask` / `sodactl display` は現行 Rust サーバーと既に結線済みであり、実 Chromium E2E で欠損は検出されなかったため製品コードの変更は行わなかった。
- `.aidev/conventions/e2e-observe-browser.md` に従い、端末入力の検証はブラウザーが受信した WebSocket フレーム（`framereceived` のデコード結果）と実 PTY 実行証拠の両方で条件待機し、`waitForTimeout` のみに依存しない構成とした。
- `DisplayPanelHead.vue` は既定で `settings.viewTitleVisible == false` のため、`[data-display-grip][aria-label*="Smoke Panel"]` の可視性と `iframe` 内の描画本文（`CLI Display Body`）の両方を直接検証した。
