# 調査 · Git worktree 外枠の一括移動

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/web/src/components/graph/GraphCanvas.vue` の `onFrameHeadingPointerdown` は、確定構成から所属ノードの座標を集め、4 pxの閾値、ズームを補正した共通移動量、Altで整数化、通常時のグリッド、取消を適用する。`usePointerDrag` と単一の `graph.moveNodes` を使い、ドロップ後の位置補正も共通にする。手動グループへの所属移動が別に分岐する。
- `web/src/components/GraphPlacementCanvas.vue` は既にカード・ワークスペース枠に同じポインター閾値と仮位置を持ち、子の仮座標から外枠も描き直す。`graph-placement.ts` の `captureMovement` と `sameMovementOrigin` は起点を捕捉し、`WorkspaceSession.vue` の `moveGraph` が既存の確定購読と競合の読戻しを使う。
- `crates/domain/src/graph_layout/drop.rs` の `resolve_drop` は複数のノードに同じ補正を適用し、現在の外側・内側の重なりを増やさない。`graph_links::Document::apply_moves` が改訂と最大64件を確認し一つの保存を作る。`crates/server/src/runtime/panes/hub.rs` は配置候補を作るときに今のトポロジーを取り、保存時点でもトポロジーの証明を確かめる。
- Git側の所属や代表が変わっただけで座標に差分が生じない場合、新しい構成を読んでも配置の改訂が同じことがある。外枠の一括移動では改訂に加えて、同じ時点の現在のworktreeキーと全ペインの集合をサーバーで照合することで、古いグループで送った操作を拒否できる。
- 直前の `graph-worktree-frames.spec.ts` 用の実Gitの本体・linked worktree・重複workspace・通常workspaceと二画面の作り方を使う。外側の枠がある直前の実配布版を比較すると、操作に結線したことを同じブラウザー試験で観測できる。
