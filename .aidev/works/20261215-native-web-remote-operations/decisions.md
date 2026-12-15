# 判断記録: 別機器の残るワークスペース・グラフ・予約・リモートデスクトップ導線（20261215-native-web-remote-operations）

## D1: ブリッジ経由 `POST /api/v1/terminal-launch` の一貫開放
- **判断**: `bridge/dispatch.rs::path_allowed` に `POST /api/v1/terminal-launch` を許可し、`http/terminal_launch.rs` の `shared.actor.is_some()` 一律 401 拒否を撤去、さらにクライアント側 `web/src/machine-scope.ts::workspaceWrites` と `web/src/client.ts::{observeArrangementPaneStatus, launch}` をスコープ付き機器接続へ整合させた。
- **理由**: 採用済み Vue の `workspace.create` / `tab.create` / `pane.split` はすべて `POST /api/v1/terminal-launch` を経由するため、4 層が揃って初めて別機器でのワークスペース・タブ・分割ペイン作成が実動作する。既存の認可境界（`Role::TerminalClient`、`actor.current()`、`soda-connection-id` 束縛、ローカル直接 HTTP の Bearer のみ 401）は完全に維持される。

## D2: 予約画面のローカル専用境界表示
- **判断**: 予約管理は操作元ローカル機器専用の設計に従い、`ScheduleView.vue` で `machines.selectedId !== LOCAL_MACHINE_ID` の間は `data-schedule-local-only` 案内を表示して登録・更新ボタンを無効化し、空一覧や実行履歴の誤表示を隠す。
- **理由**: 非ローカル機器で無反応なボタンや「予約はありません。」を表示する UX 欠陥を解消し、ローカル復帰時に通常画面へ戻る境界を明確にする。
