# 設計・受入判断メモ: ほかの入口からの親子関係作成・確認の正式受入（T8.18.other-lineage）

## D1: 製品コード無変更・パイプ入力契約・ブラウザー側観測
- 採用済み Vue グラフ画面・`soda`・`sodactl` の自動親子線（`from = child`, `to = parent`、監督＋承認の 2 本）とリロード保持がすべて動作したため製品コードは変更しなかった。
- `sodactl agent report-hook` の `nonblocking_pipe` は stdin が FIFO パイプであることを検査するため、`scripts/smoke_graph_other_lineage.mjs` は既存の `scripts/smoke_graph_lineage.py` と同様に子ペインの実 PTY シェル上から `/bin/cat <payload> | sodactl agent report-hook --engine claude` 形式で `SessionStart` を送信した（自動親子線発火は `SessionStart` 報告で成立するため ELF コピー前景ラッパーは不要）。
- グラフ描画検証では UI アイコン SVG による偽陽性を防ぐため、`svg path[d]` のような広域セレクタを避け、`.graph-node[data-node-key]`（親・子双方の `pane_id` 一致）と `.graph-edges .graph-edge[data-link-id]`（`>= lineageLinks.length`）を厳密検査した。
- リロード後に基本画面へ戻った際の親ペイン実 PTY 入力は、post-reload の `pane_snapshot`/`pane_output` フレーム受信を条件待機したうえで、ブラウザー受信 WebSocket フレーム（`framereceived`、xterm canvas 描画のため `e2e-observe-browser.md` に基づき採用）と実行証拠ファイルの両方で確認した。
