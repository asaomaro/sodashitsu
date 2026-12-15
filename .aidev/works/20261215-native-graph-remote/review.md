# レビュー記録: 別機器のグラフを確認・操作する（T8.18.graph-remote）

## 独立最終レビュー R1
- 担当: 独立 `research` サブエージェント（`cd4d5eae-69c3-488f-b1c1-fa611079c968`）
- 対象: `git diff 2555862a`（`crates/sodactl/src/graph_reads*`, `crates/tui/src/view/tab/graph/forms.rs`, `scripts/smoke_graph_remote.py`, `docs/migration/progress.*`, `.aidev/works/20261215-native-graph-remote/*`, 親 `tasks.md`）
- 結果: `FINDINGS: 1`（MUST 1, SHOULD 0, NIT 2）
  - **MUST-1**: `scripts/smoke_graph_remote.py::run_browser_graph_check` が `body.innerText()` / `svg path, svg line, [data-edge-id]` / `[data-graph-node], .graph-node, [data-pane-id]` の緩いセレクタを使っており、`[data-graph-view]` 内のローカルノード・リモート B ノード・A→B エッジ描画を厳密に検証できていなかった。
  - **NIT-1**: `move_remote_node` 後の座標（`x == 420.0`, `y == 180.0`）をアサートしていなかった。
  - **NIT-2**: SSH トランスポート切断後の `all(...)` が `b_machine_id` 不在時に空振り通過し得た。
  - Rust の wire/schema 厳密性、TUI ローカル専用編集ガード、`sodactl` 出力、OpenSSH 非ブラウザ手順、進捗台帳整合はすべて Verified OK。
- 対応: `scripts/smoke_graph_remote.py` で MUST-1（`[data-graph-view]` 内の `.graph-node[data-node-key="local:${aPane}"]`・`.graph-node[data-node-key="${bMachineId}:${bPane}"]`（`remoteLabel` 含有）・`.graph-edge[data-link-id="${linkId}"]` 1 件・`pageErrors.length === 0`）、NIT-1、NIT-2 を修正し、再実行して全通過（`{"ok": true, ..., "vue_remote_graph": {"localNodeVisible": true, "remoteNodeVisible": true, "hasRemoteLabel": true, "crossEdgeCount": 1, "nodeCount": 2, "pageErrors": []}}`）を確認、`test-result.md` を更新。

## 独立最終再レビュー R2
- 担当: 独立 `research` サブエージェント（`b433b516-d339-4253-8189-44e057b0c68f`）
- 対象: R1 修正差分（`git diff 908d1118 -- scripts/smoke_graph_remote.py` および `test-result.md`）
- 結果: `FINDINGS: 0`（MUST-1 / NIT-1 / NIT-2 すべて解消確認、退行なし）
