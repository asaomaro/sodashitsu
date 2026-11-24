# 調査 · 配置応答と外側の囲い

## 調べた点

- サーバーの構成と既存のVueの自由配置データを照合した。固定TypeScriptの描画順、外枠の識別、現在ペインの選択を確認した。
- 現在の配置が表示、仮移動、パンとズーム、一覧と選択をどう支えるかを調べた。

## 判明した事実

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `workspaceGrouping.ts` は、同じリポジトリーのworktreeをまとめ、各worktreeの代表を一つ選ぶ。 `GraphFrameLayer.vue` は外側のworktree枠、その内側のworkspace枠、カードの順に描き、外枠に所属の数を出す。 `GraphCanvas.vue` は囲いとカードの仮移動、親の見出しの移動を分ける。外側の囲いの表示と一括移動は独立して検証できる。
- Rustの `crates/domain/src/graph_layout.rs` の `frames` は、確定座標から既に内側のworkspaceを包む外枠を計算する。 `crates/domain/src/graph_layout/arrangement.rs` も自動配置で入れ子を使う。 `crates/domain/src/graph_links/arrangement.rs` の `Document::arrangement` は `FrameId::Workspace` だけを応答に残し、外枠の境界を取り除く。
- Rustの `runtime/panes/graph_worktrees.rs` は、通常の構成・配置から共有するGitの現行の本体、linked worktree、代表を算出する。このキーは内部の同一性を算出した値が用意されている。外枠描画のためにもう一度gitを実行する依存は無い。
- Vueの `web/src/agent-graph.ts` の `graphArrangement` は、現在workspaceに対する座標の一意性・境界・予算・内枠の有無を検証してから表示へ渡す。 `GraphPlacementCanvas.vue` は `workspaceFrame` で仮位置の囲いを描き、 `fit` は囲いの範囲を収める。 `graph-viewport.ts` の `frameRectOf` は内枠の当たり判定をNodeではなく座標から作る。
- 既存の `LocalGraph.vue` は狭い画面と未配置を選べる一覧に分け、既存の `WorkspaceSession.vue` は購読、移動、下書き中の保留とフォーカス復帰をまとめる。外枠は既存のフォーカス対象にしなくても表示できる。

## 設計に引き継ぐ点

- 入れ子の中で一部のworkspaceのみ位置を確定できる時点がある。グループの全所属と実際の子の境界を混同せず、少なくとも一つの内枠が描ける場合だけ有効な外枠を返す。
- 現行の所属、唯一の外枠、合法な事実上の座標と表示予算をRustとVueで見比べる。固定TypeScriptの外枠の外観・順序を参照し、既存のVueの非操作の囲い、ショートカット、フォーカスの導線を継続する。
- 実Gitを用い、本体と二つのlinked worktree、別名と普通のworkspaceを実サーバーへ作る。既存の配布Vueの実Chromium試験で、子を囲う外枠と代表の交代、通常PTYを確認する。
