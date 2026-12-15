# 要件定義: 遠隔機器の完了を見返す（T8.17.remote-completion）

## 目的
`T8.17`（会話の要約セッションと通知配信）の残りマイルストーン `T8.17.remote-completion`（「遠隔機器の完了を見返す」）について、登録 SSH 接続先（アタッチ／ブリッジ経路）での `Completed` 通知の表示・履歴・対象 run 確認・判断同期（先送り／対応済み）・ライブ入力による失効・機器／接続／run 交代時の境界を実装し、実 OpenSSH サーバー A → B＋実ブラウザー（採用版 Vue）で E2E 検証して受入する。

## 対象範囲
- マイルストーン: `T8.17.remote-completion`（`docs/migration/progress.json`、重み `1/9`）
- 対象経路:
  - サーバー: `crates/server/src/runtime/panes/hub.rs`（`notification_lookup`, `live_notice_lookup`）、`crates/server/src/runtime/panes/notifications.rs`（旧 waiting-only 射影の撤去）、`crates/server/src/runtime/ws/notifications.rs`（`notification_state`, `notification_subscribe`, `notification_changed`）
  - 採用版 Vue（Web）: `web/adopted/packages/web/src/native-main.ts`、`web/adopted/packages/web/src/notify/NotificationController.ts`（およびビルド済み `web/dist/`）
  - 検証: 実 `soda serve` A → system OpenSSH（`/usr/bin/ssh`）→ `soda bridge` → 実 `soda serve` B、ブリッジ WS チャネルおよび実 Chromium 採用版 Vue
- 非対象:
  - ローカル専用 TUI 通知一覧（`notification_inbox_subscribe` / `Ctrl+B Shift+O`）およびローカル専用要約・返信（`notification_summary` / `notification_reply`）の遠隔開放（ローカル専用境界を維持）
  - 既定の共有デーモン構成での Codex 完了（`T8.17.default-codex`）および追加の通知配信（`T8.17.additional-delivery`）は別 work

## 受入基準
- [ ] AC1: サーバー SSH ブリッジ経路と採用版 Vue での `Completed` 通知公開・物理証明・境界維持 —
  1. `crates/server/src/runtime/panes/hub.rs` の `notification_lookup` / `live_notice_lookup` および `crates/server/src/runtime/ws/notifications.rs` の `notification_state` / `notification_subscribe` / `notification_changed` が、アタッチ／SSH ブリッジ接続（`actor.is_some()`）でも `kind: "completed"` をフィルタせず返却し、旧 waiting-only 射影（`observe_waiting_projection` / `remote_empty` / `Screen::project`）を整理すること。既存の物理完了証明（`proof.publish`・`completion_image_status`）・`actor.current()`・`connection.belongs_to`・`actor.owns_terminal_session`・`(workspace_id, pane_id, run_id, notice_id)` 一致検証およびローカル専用 `notification_inbox_subscribe` 拒否（`"authentication_required"`）は維持すること。
  2. 採用版 Vue（`native-main.ts` / `NotificationController.ts`）がリモート機器選択時にワークスペース単位の `notification_live_subscribe`（`select(workspaceId, epoch, true)`）で購読し、リモート通知の対象ペイン移動（`openTarget`）・履歴表示・機器切替時のリセットと隔離を行うこと（ローカル専用 `notification_inbox_subscribe` / `notification_summary` はリモートから呼ばないこと）。
- [ ] AC2: 実 OpenSSH A→B＋実 Chromium 採用版 Vue での遠隔完了 E2E 検証 — `scripts/smoke_remote_completion.py` により、① B 上の正規完了通知（`Stop` フック）が A の SSH ブリッジ経由で `notification_live_subscribe` / `notification_current` / `notification_state` / `notification_subscribe` / `notification_changed` に `kind: "completed"` として届くこと、② ブリッジ経由の `notification_confirm_open` と `notification_update`（`deferred` および `resolved`）が対象 `(workspace_id, pane_id, run_id, notice_id)` で成功し、別接続へ `notification_changed` が配信され、`resolved` 後の `confirm_open` が拒否されること、③ B の対象ペインへ実 PTY 入力すると完了通知が失効して `notification_live_changed` で消去されること、④ 境界試験として未認証 401、`notification_inbox_subscribe` の `"authentication_required"` 拒否、旧 `notice_id` / 別 `run_id`（ペイン再起動後 `run2`）への `confirm_open` / `update` 拒否、SSH 接続交代後の旧チャネル拒否を確認すること、⑤ 実 Chromium 採用版 Vue でリモート B へ切り替えた際に完了通知が表示・履歴反映され、通知から対象リモートペインへ移動して実 PTY 入力でき、B → ローカル A へ切り替えるとリモート通知・履歴が隔離され `pageErrors == 0` であること。
- [ ] AC3: 台帳・回帰・独立レビュー — `T8.17.remote-completion` を `accepted` に同期し（`T8.17.default-codex` / `T8.17.additional-delivery` が残るため `T8.17` の `legacyStatus` は `部分受入` を維持）、`migration-progress.py --check --previous`、`aidev smoke`（17/17）、独立最終レビュー（`FINDINGS: 0`）、`aidev verify --strict` を通す。
