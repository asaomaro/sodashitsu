# 調査 · ローカルの連携結果

## 固定TypeScript

`176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/graph/GraphEngine.ts::record` は、受理した結果を時刻と採用順で保存してから `graph.fired` を通常の管理イベントとして発行する。線の履歴はメモリ内で有限。`packages/web/src/store/graph.ts::applyFired` は今の接続で読んだ履歴を更新し、線を一時的に強調する。再接続で履歴を読み直す。本作業は配信までを扱う。

## Rustの現在の保存と配信先

`crates/server/src/runtime/panes/graph_history.rs::History` は現在の線ごとに50結果を保管する。Hubの単一状態から結果が入る。採用時刻の同値と時計の巻戻りを区別する内部採用順があり、既存の履歴応答は時刻降順、同時刻は採用順降順。`runtime/panes/hub.rs::publish_graph_links` が確定した現在の線・状態不明・削除を受け、`graph_delivery.rs::reconcile` に伝える。履歴の現在性をこの経路で変更できる。

`runtime/ws/graph.rs::start/deliver` は、通常の管理接続のgrant、Linux、ローカルHub、結果の最終送信を既に扱う。`runtime/ws.rs` の管理ループには自発イベントを待つ枝があり、`ws/notifications.rs` は購読ごとに解放する実例を持つ。`ws/publication.rs::queue_connection` は認証を現在のものと確認した同期 `start_send` と、同じ資格でのflushを切り分けている。`TestOutput::pause_for` が書込み前のテスト用保留を提供する。

## 実装と検証の入口

- 保存と差分配信は `panes/graph_history.rs`。`panes/graph_delivery.rs` と `panes/{mod,hub}.rs` にある現在の構成と同じHubの送信元を使う。
- 要求受理、購読識別と破棄、書込み前の再確認は `ws/graph.rs` と `ws.rs`。既存の `ws/publication.rs` で認証と線を順序づける。
- `ws/graph/tests.rs` は現在の通常管理接続、隔離した前面、管理WSで線を確定した完了と承認待ちを持つ。既存の `test_graph_pty.rs` が実際に受信した本文とEnterを記録する。リングの溢れと時計・採用順は履歴の部品でも確認できる。
