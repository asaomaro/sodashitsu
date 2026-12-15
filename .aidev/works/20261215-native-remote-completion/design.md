# 仕様設計: 遠隔機器の完了を見返す（T8.17.remote-completion）

## 1. サーバー側の変更点
1. `crates/server/src/runtime/panes/hub.rs`:
   - `notification_lookup` (L4952-4963): `job.actor.is_some()` のとき `observe_waiting_projection()` で `Completed` を隠していた分岐を外し、ローカルと同様に `slot.notices.observe()` と `owner = notice.is_some().then(|| slot.notices.waiting().filter(|o| o.current() == notice)).flatten()` を取得する。これにより、後段の `proof.publish(|| ())` および `notifications.rs::notification()` の `completion_image_status(image, deadline)` による物理完了証明が SSH ブリッジ経路でも同様に適用される。
   - `live_notice_lookup` (L5049-5063): `if let Some(proof) = waiting.proof()` 内の `if !job.connection.is_normal_for(&self.clients) { continue; }` を削除する。`job.connection.check()` および `proof.publish(|| ())` による整合・失効処理は維持する。
   - 単体試験: `actor.is_some()` のブリッジ接続から `notification_lookup` / `live_notice_lookup` が `Kind::Completed` を返し、かつ `proof.publish` の失効判定が機能することを検証する。
2. `crates/server/src/runtime/panes/notifications.rs`:
   - 呼び出し元が消える `observe_waiting_projection()` およびそれ専用の `NoticeState::remote_empty` フィールド／更新処理を削除し、dead_code を残さない。
3. `crates/server/src/runtime/ws/notifications.rs`:
   - `handle` (L224-228) および `deliver` (L298-306): `shared.actor.is_some()` のときに `snapshot.waiting_view(now)` へ射影していた分岐を削除し、ローカルと同様に `snapshot.state(now)` / `snapshot.event(now)` を返す。不要になる `Screen.projection` と `Screen::project` を整理する。
   - 単体試験: `projection_tests` を更新し、`Completed` を含む `Snapshot` の `state(now)` / `event(now)` が `Kind::Completed` と `occurred_at` を保持することを検証する。
4. セキュリティ・境界の不変条件:
   - `notifications.rs::notification()` の `qualified` 判定（`actor.is_some()` 時は `connection.belongs_to(&self.clients) && actor.owns_terminal_session(&session) && actor.current()`）は変更しない。
   - `inbox_notices()` / `ws/notifications/inbox.rs` のローカル専用拒否（`Failure::Target(agents::Failure::Unauthorized)` → wire error `"authentication_required"`）は変更しない。
   - `scripts/smoke_ssh_notification_projection.py` は従来の waiting-only 射影時代の専用スクリプトであり、標準 `aidev smoke`（17本）には含まれていない（本 work では新規の `scripts/smoke_remote_completion.py` で遠隔完了の正式 E2E を検証する）。

## 2. 採用版 Vue（Web）の変更点
1. `web/adopted/packages/web/src/notify/NotificationController.ts`:
   - `onOpened(remote = false)` を追加し、`remote === false`（ローカル）は従来通り `this.#screen.selectInbox(++this.#epoch, true)` を呼ぶ。
   - `remote === true`（リモート SSH 先）は `notification_inbox_subscribe` を呼ばず、現在選択中の `this.#view.workspaceId` に対してワークスペース単位の `this.#screen.select(this.#view.workspaceId, ++this.#epoch, true)`（`notification_live_subscribe`）で購読する。また `this.#view.workspaceId` の変化を `watch` し、リモート接続中にワークスペースを切り替えたら新しい `workspaceId` へ再購読する。
   - `resetForMachineSwitch()` でライブキュー・トースト・保留タイマー・履歴をリセットし、機器切替（B → ローカル A、A → B）で別機器の通知や履歴が混在しないようにする。
   - リモート接続中は `summaryEnabled` を無効（ローカル専用 `notification_summary` を呼ばない）として維持する。
2. `web/adopted/packages/web/src/native-main.ts`:
   - L886: `connection.onOpened(() => { notifications.onOpened(machines.selectedId !== LOCAL_MACHINE_ID); });` としてリモート機器接続時にも `NotificationController` を開始する。
   - L812, 824, 829 (`openTarget`): `connCurrent` はローカル時 `connection.client.localManagementConnection()`、リモート時 `connection.client.summaryConnection()`（現在のアクティブ管理接続の生存確認）を使用し、`machine !== LOCAL_MACHINE_ID` による一律拒否を外す（`machines.selectedId === machine` による機器交代検知は維持する）。
3. ビルドと試験:
   - `npm --prefix web run build` で埋め込み `web/dist/` を再生成し、`npm --prefix web test`（既存＋リモート通知コントローラー単体試験）を通す。

## 3. E2E 検証設計（`scripts/smoke_remote_completion.py`）
- `scripts/smoke_machine_ssh.py` と同じ実 OpenSSH サーバー A → `/usr/bin/ssh` → `soda bridge` → 実 `soda serve` B 構成を構築する。
- B 上で実行中の Claude Code ペインへ、正規のフック環境（`pane.sock` 経由の `Stop` 報告）から `Completed` 通知を発生させる。
- A 側の SSH ブリッジ WS（`/api/v1/machine-channels/<scope>/ws/<connection>`）および実 Chromium 採用版 Vue から以下を検証する:
  1. 未認証 WS（401）と `notification_inbox_subscribe` のブリッジ拒否（wire error `"authentication_required"`）
  2. `notification_live_subscribe` / `notification_current` / `notification_state` / `notification_subscribe` で `kind == "completed"` と `occurred_at` が一致すること
  3. `notification_confirm_open` と `notification_update(status="deferred")` が成功して別ブリッジ WS に `notification_changed` が配信されること。続けて `notification_update(status="resolved")` が成功し、`resolved` 後の `notification_confirm_open` が拒否（`notification_changed` / `notification_not_found`）されること
  4. 新しい完了通知に対して、実 Chromium 採用版 Vue でリモート B を選択したときに完了通知が表示・履歴反映され、通知の移動操作で対象リモートペインへ移動して実 PTY 入力できること（入力で `notification_live_changed` が空になり失効する）。さらに B → ローカル A へ切り替えた際にリモート通知・履歴が隔離され `pageErrors == 0` であること
  5. 旧 `notice_id`・ペイン再起動後の旧 `run_id` への `confirm_open` / `update` 拒否、および SSH 接続を切断・再確立した後の旧ブリッジ接続チャネル拒否を確認すること
