# 調査 · 端末の待機一覧と既存の通知判断

## A1 · 固定TypeScriptと現行Vue

固定Node `176b2025` の `packages/tui/src/notify/NotificationController.ts::onSharedNotification` は古い判断を退け、先送りを別扱いして対応済みを保留一覧から外す。Rust用Vueの `web/src/notifications.ts` は現在の実行情報に加え `notice_id` が一致する判断だけを採り、要求と確定結果を照合する。Webからの判断は `web/src/client.ts::notification_update` に相当する通常WSを使っている。

## A2 · 現行Rust

`crates/protocol/src/notifications.rs` の `Snapshot::{read_state,read_event,decision_for}` は有界な共有判断と完全な対象の照合を提供する。 `crates/server/src/runtime/ws/notifications.rs::Screen` は通常管理WSで共有購読と更新を処理する。Linuxの端末版のUnix接続も `crates/server/src/runtime/http.rs::local_terminal_router` の共通WSルーターを使う。新しい管理パスや別接続は不要。永続化の成功後に変更配信とreceiptを返し、送信側の切断・停止は判定で結果未確認になり得る。古い記録の対象は別runや別待機IDに適用されない。

## A3 · 現在の端末一覧

`crates/tui/src/view/tab.rs::show_waiting` は同じWSの投影を一時停止し、描画時の入力を無効にする。 `crates/tui/src/connection/tab/waiting.rs` は現在のワークスペースだけを選び、別の購読IDと古いrevisionを退ける。 `WaitingView` は行の完全なキーを持つ。固定タブへの接続と通常のローカル起動は `TabConnection::observes_waiting` と設定箇所で区別される。元の待機一覧の固定実試験 `scripts/smoke_terminal_waiting_list.py` で、描画中キー・貼り付け、再購読、run、切断を確認している。
