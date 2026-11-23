# 調査 · Linux端末の打鍵から表示までを比較する

- A1。固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/tui/src/bench/latency.ts::typingSamples` は、選択中の実行に入力した文字が外側のセルへ描画される時点を測り、同じ文字が見えることを検査する。`stats` は nearest-rank を使う。
- A2。Rustの `crates/tui/src/view/tab.rs::send_input` は外側端末のキーを現在のrunに送る。`present` は確定した投影を外側の実端末に描いてからACKする。
- A3。両版を同じ実PTYの前提で開く部品は `tools/perf/linux_tab_idle.py::observed_tab` と `tools/perf/linux_node_idle.py::observed_node_tab`。共通の合成ペインは `scripts/smoke_terminal_tab.py::INNER`。
- A4。既存の `tools/perf/pty_load.py::watch_output` は、字間にカーソル移動を含む実TTYの出力を時刻付きで受け取り、同期描画が完了した時点の生データを採る。 `web/scripts/observe-tui.mjs` は同じデータを端末セルとして解釈する。
- A5。`tools/perf/protocol.py::validate` は操作別、30回と全失敗の保持、p95を検査する。`tools/perf/linux_paired_idle.py` は固定成果物、隔離、入力条件、試行と環境の記録を実装している。
