# 調査 · 上限到達時に同じ改訂の設定を取り直す

## 調査の問い

固定版のグラフ設定はどのように同じ改訂の上限変化を扱うか。現行Vueの線描画・管理欄・保存の状態の所有と、読取り中に別操作が進んだ場合の確かめ方を調べた。

## A1 固定TypeScriptと現行Rustの改訂

固定 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/persist/GraphStore.ts::recordRun` は配送の回数を保存しても改訂を進めない。 `packages/web/src/store/graph.ts::applyGraph` は同じ改訂の `graph.changed` も当て、下がった改訂は通常のイベントから当てない。現行Rustの `crates/domain/src/graph_links.rs::Document::reserve_delivery` も配送回数の保存で設定改訂を進めない。 `Document::view` は利用回数を上限と照合し、確定した線の公開 `paused` に反映する。

現行Rustの [自動上限の管理配信](../20261123-native-local-graph-limit-events/design.md) は配送の決着と現在の使用枠の照合後に線UUIDと上限を通知する。通知は設定全文を持たず、画面の状態は現在の `graph_links_get` で確認できる。 [配布Vueの通知](../20261123-native-web-graph-limit-notices/design.md) は現在の通常登録を照合し、Appが採用の一意な行番号と寿命を持つ。LocalGraphは現在の行を `limitNotices` として受け取る。

## A2 現行Vueの表示と設定の所有

- `web/src/components/LocalGraph.vue::fetchSettings` は通常の初回と手動更新に設定を一度読み、 `settingsGeneration` で遅れた応答を排除する。 `adoptSettings` は同じ改訂を採用し、より古い改訂は採用しない。 `GraphEdges.vue` は公開の `paused` を線と全体から判定し、図形に `data-graph-paused` と停止の文言を持つ。
- `web/src/components/GraphLinksPanel.vue` は現在の設定と端末候補、読み取れる状態、編集の初期値と未保存値、フォーカスを別に保持する。 `reload` は設定と端末候補を読み、通常の操作の前後で `busy` と `readable` を使う。 `update` は最新設定の確定後に保存し、改訂の競合・応答が不明になる場合を扱う。編集中の上限・規則は `draft` にあり、表示行での現在停止と再開ボタンは `snapshot` による。親は保存と読取りで確認した設定を `settings` イベントで採用する。
- `web/src/client.ts::graphLinkSettings` は同じ現在の通常接続、画面の有効期間、32件の枠を照合し、通常の設定要求を `graphLinkRequests` で一件ずつ通す。複数の設定書込みを自動で並行化する入口はない。 `WorkspaceSession.vue::graphLinkConnection` が現在の画面・接続の世代でこれを包む。

## A3 確認する画面と操作

現行の確立した操作とキーボードを引き継ぐ。既存の線の更新ボタンは設定の読取りを操作の入口にし、変更の確定と取消は管理欄の明示操作に残す。通常の設定行と上限通知を混ぜず、同じ表示行で既にある停止状態と再開の操作を変える。フォーカスを取るのは利用者の開閉操作のみで、短時間の上限通知はフォーカスを動かさない。[既存のVue通知](../20261123-native-web-graph-limit-notices/design.md)

- `web/tests/graph-links.spec.ts` の `codexGraphTerminals` と上限通知ケースが、配布Vue、実PTY、本文とEnterを観測する。 `data-graph-paused` は実描画の停止、 `data-graph-link` と再開ボタンは管理欄の観測に使える。
- 同じファイルの管理WSを保留するfixtureが、固定応答、複数の通知、描画や管理の所有の引継ぎ、古い応答を現在の画面で試せる。 `web/tests/harness.ts::frames` は現在の物理Socketの `graph_links_get/update` を数えられる。

## 設計への申し送り

上限イベントの見せ方だけで停止状態を作ると、現在の設定と食い違い得るので、確認済みの設定だけを使う。一時的な失敗と、利用者が確定させる保存の結果不明は既存の区別を保つ。自動の状態更新のために設定を変更したり、閉じている画面で読む必要はない。
