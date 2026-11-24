# 調査 · Vueの連携グラフに会話の分岐元を表示する

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/web/src/components/graph/GraphForkLayer.vue` は `forkedFrom` から元→子の破線と札を描く。元が非表示のときは子の側に表示し、ノードの操作や動かす操作を通す。保存、配送の上限とクリック操作を持たない。
- `packages/web/src/components/graph/GraphCanvas.vue` はノードと囲いの背面でこの表示を使う。現在のRustサーバーは削除済みペインを照会結果から除外する。Vueで表示範囲外の印を出すときも、現在のペインの情報を使う。
- Rust版 `web/src/components/GraphEdges.vue` は自由配置と一覧の実ノード矩形を一つの `ResizeObserver` とフレーム内で測り、既存の座標補正を使う。`LocalGraph.vue` が描画対象を渡す。現在のグラフを変更する別の処理を増やす必要はない。
- `WorkspaceSession.vue` が通常管理のみで `graph_settings_watch` を登録し、認可と開閉の世代を管理している。`client.ts` の `graphRequest` が通常管理のグラフ照会を直列化し、リクエスト前後で接続を照合する。サーバーの `crates/server/src/runtime/ws.rs` は注記・配置・線・履歴の照会に同じ接続別の返信枠を使う。
- `graph_fork_origins_get` の結果に共有 `revision` と `source_pane_id`、`child_pane_id` の配列がある。元と子のUUID、子の一意性、公開上限512件がサーバーの境界。既存の `graph_links_get`、配送履歴と異なる表示用の読み取りである。
