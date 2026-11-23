# 調査 · Webの連携グラフのローカルノード

## A1 · 固定TypeScriptの入場とノード選択

固定 `176b20258b2082fa92b70abebc07e08e3023caef` の `docs/agent-graph.md`「開く・閉じる」「ノード」はグラフ画面を独立して開き、ノードがペインを表す。ノードと画面上の担当表示を区別し、選んだペインに移動する。 `packages/web/src/screens/GraphScreen.vue`、`store/graphRouting.ts` と `packages/client-core/src/graph/nodeKey.ts` の表示名に依存しない機器・ペイン識別を現行の完全UUIDに適用する。

## A2 · 現行の取得と移動

[ローカル読取り](../20261123-native-agent-graph-local-projection/design.md) の一回の `graph_read` が現行の所属・run・報告済みの件数を返す。 `web/src/client.ts` は接続世代と直前の状態を見て管理WSの結果を使う。 `web/src/components/WorkspaceSession.vue::selectWorkspace` は完全なペインIDと所属を照合し、既存の `choose` と描画・フォーカスを使って指定のペインへ移る。開いているローカルダイアログは `localDialogOpen` で入力の許可に関わる。

## A3 · 実ブラウザー

`web/tests/harness.ts` の配布サーバー、ログイン、実PTYの作成・入力・描画を使う。機器選択は既存の `machine-workspace.spec.ts` と同じ管理画面の入口を使用し、古い観測はクライアント試験で保持・切断を再現できる。
