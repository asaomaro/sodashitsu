# 判断記録: 遠隔機器の完了を見返す（T8.17.remote-completion）

## D1. サーバー SSH ブリッジ経路での `Completed` 通知公開とローカル専用境界の分離
- **決定**: `hub.rs`（`notification_lookup`, `live_notice_lookup`）および `ws/notifications.rs`（`notification_state`, `notification_subscribe`, `notification_changed`）から waiting-only 射影（`observe_waiting_projection`, `remote_empty`, `Screen::project`）を撤去し、SSH ブリッジ経由でも `Kind::Completed` を返却する。一方、`notification_inbox_subscribe` / `notification_summary` / `notification_reply` のローカル専用拒否（`"authentication_required"`）と物理完了証明（`proof.publish`, `completion_image_status`）および `actor.current()` / `owns_terminal_session` / `(workspace_id, pane_id, run_id, notice_id)` 検証は維持する。
- **理由**: 遠隔機器の完了確認・先送り／対応済み・対象ペイン移動を安全に実現しつつ、T9.04.remote で確定したローカル専用境界を崩さないため。旧 waiting-only 射影時代の専用スクリプト `scripts/smoke_ssh_notification_projection.py` は標準 `aidev smoke`（17本）には含まれておらず、本 work で新規の `scripts/smoke_remote_completion.py` を正式 E2E として追加した。

## D2. 採用版 Vue のリモート通知購読と機器切替隔離
- **決定**: `NotificationController.onOpened(remote)` を導入し、ローカル時は従来通り `selectInbox`（`notification_inbox_subscribe`）、リモート時は現在選択中 `workspaceId` に対する `select(workspaceId, epoch, true)`（`notification_live_subscribe`）および `workspaceId` 変化時の再購読を行う。`openTarget` はリモート時に `summaryConnection()` を用いて同一機器・同一接続であることを検証し、`resetForMachineSwitch()` でキュー・履歴を完全クリアして機器間の通知混在を防ぐ。
