# 判断記録: 別機器のグラフを確認・操作する（T8.18.graph-remote）

## D1. A 所有クロス機器グラフと CLI / TUI デコーダ整合
- **決定**: サーバー側で既実装の A 所有 SSH クロス機器グラフ（`Role::GraphAgent`・`graph_remote_catalog_get`・`graph_links_update` の `remote_nodes` / `Endpoint::Remote`）の設計および B 側ブリッジチャネルでの `graph_*` 拒否（`"authentication_required"`）を維持し、リモートノード・リモートリンクが存在すると JSON デコードで失敗していた `sodactl`（`crates/sodactl/src/graph_reads.rs`, `wire.rs`）および TUI（`crates/tui/src/view/tab/graph/forms.rs`）を `Endpoint::Remote` + `remote_nodes` 対応（`deny_unknown_fields`・正規 UUID・有限座標・上限 64・重複排除）へ修正した。
- **理由**: クロス機器グラフ利用中に既存の CLI（`sodactl graph show`）やローカル TUI グラフ画面が破綻する実バグを解消し、Web・CLI・TUI 間で単一の A 所有グラフ契約を矛盾なく保つため。
