# 事前調査 · ローカルグラフの分岐注記

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/agent/AgentForkRunner.ts:294` は起動後に注記し、失敗しても起動結果を保持する。`packages/server/src/composeServer.ts:508` はノードを揃えてから `GraphStore.setForkedFrom` を呼ぶ。`packages/server/src/persist/GraphStore.ts:256` は両ノードがあるときだけ子の `forkedFrom` を保存し、改訂を進める。既に同じ場合は何もしない。`packages/web/src/components/graph/GraphForkLayer.vue` は閲覧用の線を描く。
- Rustの `crates/server/src/runtime/ws/agent_fork.rs::launch_child` は同じ場所とworktreeが共用する。`InputWrite::Written` の長さが起動入力の全量に一致した時点で、準備監視を登録して `Launch::Launched` を返す。部分、不明、取消を分ける。ここを記録の入口にする。
- `crates/domain/src/graph_links.rs::Document` がローカルグラフの改訂と保存を所有し、`BoundedWriter` で確定文書のサイズを制限する。`Document::apply_lineage` は別機能の監督・承認通知を作るので、分岐の閲覧用注記の入力と処理を分ける。
- `crates/server/src/runtime/panes/graph_lineage.rs` は既存の現在runのゲートをUUID順に取り、`hub.rs::persist_graph_settings` を経て `storage.rs::replace_lineage` が実置換の区間でも両runを確認する。保存を待つときに `graph_io` が通常入力を処理する。確定した改訂を `graph_settings_watch` が公開する。
- `crates/server/src/runtime/ws/graph.rs::start` と `panes/hub.rs::local_graph_settings` が通常の管理接続から確定グラフを読む入口。既存の操作と分岐注記の読み取りを区別して追加できる。
- `crates/server/src/runtime/ws/graph/tests/lineage_tests.rs` に両実行の確定前交代と保存を一時保留する仕組みがある。`scripts/smoke_agent_fork.py` は実Git・実PTYの同じ場所およびworktreeへの開始を観測する。
