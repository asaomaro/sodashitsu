# 調査 · 線から現行の観測所有者へ

## A1 · 固定元の購読と発火準備

固定参照 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/graph/GraphEngine.ts`・`LocalAgentPort.ts` を確認。前者は線の追加・削除と設定変更で状態の対象を変え、同じ線が残る場合の状態を保持する。後者はサーバー内の実端末の情報と状態変化を購読し、端末の観測・入力は既存の経路を使う。

## A2 · 現行Rustの確定点

`crates/server/src/runtime/panes/hub.rs` の `State::local_graph_links` が通常接続を照合し、現在の端末一覧に対するpatchを直列に適用する。 `graph_io` は保存中に既存端末トラフィックを処理する。`storage.rs` の `load_graph_links` と `save_graph_links` は既存のIOプール上で状態ディレクトリを読む。保存結果の不明では現在のキャッシュを無効にする。保存済み端末は `State::new` のSlot群に入り、`start_terminal` が新runのHandleを登録する。静的な削除では同じ `edit_workspace` が成功した構成を公開してSlotを取り除く。他のタスク起動は新規正規のUUIDを割り当て、保存済みの線に未登録の端末を起動する。

## A3 · 現行の観測所有者

`crates/server/src/runtime/panes/owner.rs` のHandle・OwnerControls派生は、実PTYごとに活動・終了の状態を所有する。`owner/observation.rs` のbegin・finishが採取前後の画面改訂、前面、停止、callerを検証する。`crates/agent-observation/src/tracker.rs` は明示した場合だけ連携用の履歴を記録し、指定前に採取した結果は採用しない。通常の公開Replyや入力像の期限は別のまま。試験には既存の `crates/server/src/runtime/agents/tests/owner_tests.rs` の独立した実PTYと採用前の保留、`runtime/bridge/service_tests/graph_links.rs` の確定前後の失敗の試験を参照できる。
