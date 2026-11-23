# 事前調査 · 保存と未決の配送を分ける

固定TypeScriptは `176b20258b2082fa92b70abebc07e08e3023caef`。Rustの着手点は `5540dd38`。いずれもローカルの実ソースを確認した。

## A1 保存による停止と通知の元

固定版の `packages/client-core/src/graph/ops.ts:130` は確定した操作列をまとめて評価する。上限を既存の使用回数以下に下げ、線単体が稼働状態なら上限停止になる。全体停止と個別停止は別の値を持つ。 `packages/web/src/store/graph.ts:145–169` は停止へ移った現在の線に通知する。 `store/graph.ts:222–259` は下げた保存を実行した画面だけで通知を抑える。固定版の `store/graph.test.ts:366–432` は、上限の増加や不変の保存の応答を待つ間にも自動の到達が届くことを確認する。 `docs/agent-graph.md:346–353` が利用者向けの説明を持つ。

## A2 Rustの確定した使用回数と未決の使用枠

`crates/domain/src/graph_links.rs` の `Document::apply` は改訂と操作を照合し、同じ分岐で利用者停止・線の上限・回数リセットを反映する。状態の保存前後を比較すれば、同じ操作列中の途中状態を配信せずに済む。 `reserve_delivery` は実PTYへの書込み前にFIFO先頭の一枠を保存し、 `release_unwritten` は同じUUIDの枠だけを返金する。 `Usage.last_slot` は確定した枠でも残る。保留している `graph_flight` の予約と線のUUID・枠のUUIDが同じ場合だけ、現在の確定使用数から未決一枠を除ける。再起動を超えた結果不明の保存枠は既存の安全上の使用数に入る。

`crates/server/src/runtime/panes/hub.rs::local_graph_links` は確定済み文書の参照から改訂付き候補を作り、送出元の通常接続を検査して永続化する。 `graph_io` は通常端末操作を組み込むが、別のグラフ変更や進行中の配送の確定を同時に採用しない。Hubの `run` はグラフの保存と `graph_jobs::completed` を同じ所有者で処理する。 `graph_jobs::finish_or_refund` と `settle_graph_flight` で、実PTYが未書込みか、可能な書込みが成立したかを最終確定する。失敗による返金の間も進行中の予約がある。既存の自動通知は `limit_for_reservation` と配送開始時の規則のゲートを使い、設定変更後の旧通知を止める。最後に確定した引下げが未決の枠の到達を変えた場合は、更新後の設定を参照する判断が必要。

## A3 物理接続と配信後の画面

`crates/server/src/runtime/lifecycle.rs::ConnectionGrant::id` は物理接続固有のUUID。ひとつの認証で複数タブが接続しても接続ごとに異なる。 `runtime/ws/graph/runs.rs` は通知と履歴を別の有界購読にし、認証、物理接続、保存した購読IDと配信時のゲートを照合する。 `LimitEvent` の現在の公開部分は線のUUIDと上限だけ。保存の出所は内部に置いて通常接続の選別に使える。既存のVueは受信した上限通知を最大3件4秒の表示にし、開いているローカルグラフだけが既存設定を一回取り直す。保存した画面は既存応答で確定状態を表示する。

`crates/server/src/runtime/ws/graph/tests.rs` に実PTYのトリガ・通知と、保存・受信前ゲート・入力を保留する試験部品がある。 `web/tests/graph-links.spec.ts` は物理WebSocketフレームと隔離PTYを観測し、配布JSを実行バイナリから照合する。既存のLinux実機用の経路と開閉時のVue表示を再利用する。
