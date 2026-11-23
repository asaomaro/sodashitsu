# 構造 · Webで扱うファイルと接続の境界

`TerminalPane` がイベント中にファイルを取り出し、その時点のrunとコンポーネントの状態を受け渡す。WorkspaceSessionとAgentTerminalWindowは、選択とローカル面・固定画面の寿命を確認する。アプリ全体の捕捉は `main.ts` に置き、端末が処理したdropを上書きしない。

`web/src/dropped-file.ts` にWeb契約、ファイル選別とパスの入力表現を置く。Clientの既存の入力列にジョブを追加し、Network層と送信順・物理接続IDにそのまま結線する。1件の所有情報は捕捉時のrun・開始時刻・画面スコープを持ち、保留中は選択の完了を待つ。Clientがその所有情報を物理世代と結び、画面の終了・入力先変更をHTTPのabortに伝える。古い応答を読み終えてもClientの最終スコープ検証が破棄する。成功パスの書込みは既存の `pane_input` を一度用いる。
