# 設計・受入判断メモ: 残る会話・エージェント画面操作の正式受入（T13.03.conversation-actions）

## D1: 製品コード無変更・エージェント名契約・デスクトップ利用状況ポップオーバー入口
- 採用済み Vue・`soda`・`sodactl` で全検証が通過したため製品コードは変更しなかった。
- `sodactl agent rename` の `AgentName` 規約（小文字・ハイフン等）に従い、`smoke-agent` を使用した。
- デスクトップ画面のペイン利用状況表示は `PaneInfoPopover.vue`（非モーダル `[data-pane-info-window]`）であり、ペインヘッダーの `[data-pane-action="info"]` ボタンから開閉と `Escape` 自動フォーカス復帰を検証した。
- ブラウザー観測 PTY エコーは xterm canvas 描画の直接読取り不能のため、`.aidev/conventions/e2e-observe-browser.md` に従いブラウザー受信 WebSocket フレーム（`framereceived`）＋同一ペイン `/bin/bash` の実行証拠ファイルで条件待機した。
