# 調査 · 届いた連携結果をグラフに反映する

## A1 固定版とRustの通常管理接続

固定 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/web/src/store/graph.ts::applyFired` は、結果が来るたびに履歴表示と該当線の強調を更新する。線のタイマーを更新し、`GRAPH_FIRE_GLOW_MS` の1500ms後に消す。同じ固定版の `packages/web/src/components/graph/GraphEdge.vue` は線と終端へ結果を反映し、動きを減らす設定では静的な太さと色で示す。固定版の履歴再取得は切断中の結果を回収する。

Rustの[連携結果の既存契約](../20261123-native-local-graph-run-events/design.md)は、`crates/server/src/runtime/ws/graph/runs.rs` の登録・解除・結果と欠落。登録応答より先に結果は届かない。欠落の後はサーバーで既に購読が終了している。イベントの10進文字列の順序は同じ接続の識別に使う。削除した線の保留済みイベントは飛ぶことがある。正当な番号の不連続を欠落とは判定しない。

## A2 現在のVueと所有

- `web/src/client.ts::open/receive/control/clear`。接続世代付きメッセージを順に読む。既存の `request.apply` が成功応答を受信した場で動き、登録IDを後続イベントより前に確定できる。Promiseの終了だけでIDを登録すると、イベントとの順が読みにくくなる。 `graphLinkSettings` と `graphLinkHistory` は同じ接続とローカルの現在性を先に照合する。
- `web/src/graph-history.ts::graphHistory` は履歴メッセージの形、行の型、本文の上限と項目、線ID、時刻降順を厳密に検証する。行の検査をイベントで共有できる。
- `web/src/components/WorkspaceSession.vue::graphScope/graphLinkConnection` が開いているローカルグラフと管理接続の世代を結ぶ。`LocalGraph.vue` が管理ダイアログ、現在の線の設定と既存のフォーカス動作を所有し、`GraphEdges.vue` が実矩形に沿う線と読み上げ用説明を描く。
- `GraphLinksPanel.vue` と `GraphLinkHistory.vue` が選択した線の履歴と手動更新を所有する。解除後に旧応答を表示しない現在性は既存。現在の履歴を結果ごとに取り直し、その山をまとめれば履歴行に新しいIDを追加せず、同じ結果を足し重ねない。

## A3 実機検証と配布

`web/tests/graph-links.spec.ts` の実Chromiumと現行の動的テストルーターを使う。`web/tests/harness.ts` が固定Rustバイナリを隔離状態で起動し、配布のアセットを検査し、通常ログインと端末を開く。実PTYで隔離Codexの画面・受信データを使う。遅延・旧更新・欠落の試験はテスト側の接続制御も使用し、その後の現在の画面とフォーカスを観測する。配布アセットは `pnpm --dir web build` で作る。
