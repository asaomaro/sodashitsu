# 調査 · Vueの連携グラフの線を編集する

## A1 · 固定TypeScriptの入力と競合

固定 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/web/src/components/graph/LinkPanel.vue` はフォームの数値範囲、保存前の初期値、変更破棄、競合と入力欄への復帰を持つ。 `linkText.ts::{fieldValues,linkEditOp,linkFieldText}` は項目が元・最新と同じなら送らず、異なる最新値と自分の変更が重なるとその項目を表示する。 `GraphCanvas.vue::onPanelSave` は最新の線に差分を合わせ、線が消えたりパネルの世代が変わったときに同じ扱いをする。 `packages/client-core/src/graph/defaults.ts` のトリガは完了・80行・待機、承認代理は通知・40行、回数上限は10が初期値。日本語の初期文面を含めて採用できる。

## A2 · 現行のVueとRust

`web/src/components/LocalGraph.vue` はモーダルの表示、既存の更新と閉鎖、所属と短縮UUIDを含むペインとフォーカスを持つ。`WorkspaceSession.vue::{graphScope,graphCurrent,refreshGraph,closeGraph,selectGraphPane}` がローカル接続・世代・通常選択を管理する。`web/src/client.ts::{control,graphLocal,request}` が管理要求と物理接続、通常端末への送信とは別に遅い管理応答を扱う。既存の `web/tests/graph-local.spec.ts` は初期の更新・閉じる・最初のペインのTab順、古いグラフ表示、入力先を観測している。

先行の `20261123-native-agent-graph-local-links` の確定実装と `docs/server-runtime.md` は、引数なしの `graph_links_get`、改訂付きの `graph_links_update` と各種類を定義する。許可された通常ローカル物理WSの1本につき一つの線設定を保留し、並行設定要求はcapacity。更新を受理したあとの結果は、物理切断後も確定し得る。現在の線を再取得できる。

## A3 · 実描画と試験

`web/tests/graph-local.spec.ts` と `web/tests/harness.ts` が配布用VueとRust、実Chromiumのログイン・同じ名前のペイン、ポート・通常PTYを作る。 `.aidev/conventions/e2e-observe-browser.md` と `regression-negative-control.md` がDOM・実フレーム、保留と先行の失敗を観測する条件を定める。グラフ専用の実WSの差し替えは既存の `page.routeWebSocket` ケースを使える。
