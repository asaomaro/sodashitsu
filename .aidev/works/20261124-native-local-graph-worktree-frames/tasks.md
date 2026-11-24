# タスク · worktree の外枠

- [x] T1。Rustの通常配置取得と移動応答に純粋関数の外枠と現行のメンバー順を含め、Vueの配置の型と検証で受け取る。座標、一意性、境界、一部未配置、現在の所属を試験する。独立点検対象。
      AC: AC1, AC2, AC4
      対象: crates/domain、crates/server/src/runtime/ws/graph、web/src/agent-graph.ts
- [x] T2。配布Vueで外枠を既存のworkspace枠の背後へ描く。表示範囲、仮の内枠、取消、受動更新、狭い画面、通常の端末選択とフォーカスへ結線する。独立点検対象。
      AC: AC2, AC3, AC4
      依存: T1
      対象: web/src/components/GraphPlacementCanvas.vue、web/src/graph-viewport.ts、web/tests
- [x] T3。固定候補で実Gitと配布サーバー、実Chromium、通常PTYを使って本体とlinked、代表交代、外枠、既存の操作を確認する。旧版の負の対照、aidev smoke、独立した全体の最終レビューを記録する。
      AC: AC1, AC2, AC3, AC4
      依存: T1, T2
      対象: web/tests、scripts、docs
