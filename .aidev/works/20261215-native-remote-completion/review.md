# 独立最終レビュー: 遠隔機器の完了を見返す（T8.17.remote-completion）

## R1（fresh Independent Final Reviewer `6b69cf43-3e81-480f-8529-3f5b3c275bf9`）
- **AC1**:
  - サーバー側 `crates/server/src/runtime/panes/{hub.rs,notifications.rs}` および `crates/server/src/runtime/ws/notifications.rs` で waiting-only 射影（`observe_waiting_projection` / `remote_empty` / `Screen::project`）が撤去され、`Kind::Completed` が物理完了証明（`proof.publish` / `completion_image_status`）・`actor.current()` / `owns_terminal_session` / `connection.belongs_to` およびローカル専用 `notification_inbox_subscribe` 拒否（`"authentication_required"`）を維持したまま返却されることを確認。
  - 採用版 Vue（`native-main.ts`, `NotificationController.ts`）でリモート `onOpened(true)` のワークスペース単位 `notification_live_subscribe` 購読・`workspaceId` 追従・`openTarget` の `summaryConnection()`＋機器一致判定・リモート時の要約無効化・`resetForMachineSwitch()` によるキュー／履歴クリア、および Vitest（`native-notification-controller.test.ts`）と `web/dist/` 再ビルドを確認。
- **AC2**: `scripts/smoke_remote_completion.py` による実 OpenSSH A→B・未認証 401・`inbox` 拒否・`live`/`current`/`state`/`subscribe`/`changed` 完了通知・`confirm_open`/`deferred`/`resolved`＋旧 `notice_id`/別 `run_id` 拒否・実 Chromium 採用版 Vue のリモート完了トースト→「移動」→実 B PTY 入力→ライブ失効→B→ローカル隔離（`leakedToasts: 0`, `pageErrors: []`）・ブリッジ閉鎖後の旧チャネル拒否を確認。
- **AC3**: `docs/migration/progress.json` / `progress.md`（`62.52/67 = 93.3%`, `194/225`）および親 `tasks.md` の整合、旧互換コード非混入を確認。
- **NIT（2件、差し戻し不要）**: `scripts/smoke_remote_completion.py` の未使用ローカル変数、`tasks.md` 末尾の旧履歴記述の残存（先頭の受入追記で最新状態を明示済み）。
- **判定**: `FINDINGS: 0`（PASS）
