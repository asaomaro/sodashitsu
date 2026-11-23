# 調査 · 自動配送の回数と管理接続

## 調査の問い

Q1は固定TypeScriptで到達が成立する時期と、画面に届く経路。Q2は現在のRustで実PTYの結果と保存枠をどこで同時に扱えるか。Q3は既存の通常管理接続の別購読を作るための境界と検証入口。

## A1 固定TypeScriptの上限通知

固定 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/graph/GraphEngine.ts::send` は配送後に `GraphStore.recordRun` を呼ぶ。後者は `packages/server/src/persist/GraphStore.ts:284` で回数を増やし、上限に達すると止める。 `packages/server/src/composeServer.ts:648` が保存の変更を通常の `graph.changed` に配信する。 `packages/web/src/store/graph.ts::notifyLimited` は前の線に比べて初めて上限で停止した線で通知する。固定版の `docs/agent-graph.md:346` にグラフが閉じていても出ること、線を再開すると回数が戻ることがある。

## A2 現行Rustの実端末と回数枠

- `crates/domain/src/graph_links.rs::Document::reserve_delivery` は現在の線・配送種別・両端を照合し、使用数と一意の予約IDを永続化する候補を作る。 `release_unwritten` は同じ線の最後の予約IDを条件に返金する。 `PauseLink` で個別再開すると使用数と予約IDをリセットし、枠の世代を進める。
- `crates/server/src/runtime/panes/graph_jobs.rs::State::admit_graph_delivery` が保存の確定後に端末へ送る。 `finish_or_refund` は0バイト、完全、部分、不明を区別し、0バイトの場合に返金を依頼する。 `settle_graph_flight` は一つの配送を消費し、履歴を一度だけ記録する。サーバー再起動と設定読込みはこの処理を呼ばない。
- `crates/server/src/runtime/panes/graph_delivery.rs::GraphDelivery::reconcile` は設定の同一性を `crates/domain/src/graph_links/trigger.rs::TriggerLink::same_configuration` で判定する。本文と規則、端点、個別・全体停止、上限、使用枠の世代を比較する。回数の保存だけでは同じ配信用gateを維持し、設定変更や両端が現在の端末の集合から外れた線はgateを閉じる。Hub内の通常端末停止と構造からの削除は別操作。

## A3 現行の管理購読と実機試験

- `crates/server/src/runtime/ws/graph/runs.rs::Screen` が管理接続ごとに `graph_history_watch/unwatch` を所有し、バインド後に登録応答を先に送り、有界のbroadcastで履歴の通知を受ける。受信枠の欠落を登録ID付きで送り、登録を終える。 `panes::Service::subscribe_graph_results` は通常管理の `ConnectionGrant` を要求する。
- `crates/server/src/runtime/ws/publication.rs::queue_graph_result` は通常接続だけを許可し、接続の許可と線のgateを同期の `start_send` まで保持する。 `wait_writer` と `Queued::flush` が有限時間を持つ。WebSocketの主ループ `crates/server/src/runtime/ws.rs` 内で受信・登録・送信を所有し、ここに同じ所有の読み取り専用イベントを追加できる。
- 実PTYの完了・承認待ちは `crates/server/src/runtime/ws/graph/tests.rs::graph_web_endpoints`、`graph_web_completion`、`assert_graph_web_approval` を利用できる。既存fixtureは通常管理cookie、二つのLinux PTY、作業中と待機の画面、本文とEnterの受信を観測する。 `crates/server/src/runtime/agents/tests/owner_tests.rs` に配送本文前のゲート、途中で不成立になった後の返金、部分書込み、受領確認を失う試験がある。
- 上限の通知を過負荷にする試験では `ws_output_test.pause_for` と既存の履歴受信試験の構成を使える。 `GraphHistory` は保持のある読取り、上限到達はライブ通知であり、欠落しても履歴として再送される経路は現状にない。別機器端末でローカルグラフを拒む既存の試験入口は `crates/server/src/runtime/bridge/service_tests/graph_links.rs`。

## 設計への申し送り

既存の回数保存だけを見ると、実端末に0バイトでその後返金する配送を到達と誤認できる。書込み結果の決着で現在の保存枠と設定のgateを照合する。枠の再利用と初回起動は分けて検証する。配送結果の購読を持つ接続と持たない接続に同じ到達を届け、登録の過負荷が配送履歴の購読に波及しないことも確認する。
