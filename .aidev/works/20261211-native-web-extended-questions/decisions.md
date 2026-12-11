# 設計・受入判断メモ: 残る追加形式・画面間の質問操作の正式受入（T13.02.extended-questions）

## D1: 製品コード無変更・2 画面実ブラウザー観測の設計
- 採用済み Vue（`AskDialog.vue` + Shadow DOM `<ask-form>`）と `sodashitsu-server` の複数画面配信・回答／取消同期は既に完全動作しており、2 つの実 Chromium コンテキストで欠損は検出されなかったため製品コードの変更は行わなかった。
- `<ask-form>` の TOC 見出し `<span class="t">` は非表示になり得るため、`scripts/smoke_web_extended_questions.mjs` は `getByRole('textbox', { name: '条件メモ' })`・`getByRole('textbox', { name: '編集案' })` で実際の可視入力欄（および `edit` 初期値 `初期ドラフト` の反映）を直接検証した。
- `.aidev/conventions/e2e-observe-browser.md` に従い、両画面でのダイアログ出現／閉鎖、`document.activeElement` の `.xterm` 復帰、およびブラウザー受信 WS フレーム（`framereceived`）＋実行証拠ファイルによる条件待機のみを使用した。
