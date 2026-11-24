# タスク · 端末版のworktree分岐

- [ ] T1。共有クライアントの省略候補、端末版の通常管理開始、専用workspace内の正確な子のtabとrunを確認する取得経路を加える。独立点検対象。
      AC: AC1, AC2, AC3
      対象: crates/management-client/src/agent_fork/worktree.rs、crates/tui/src/connection/{fork,tab}.rs
- [ ] T2。編集と貼付を分岐画面だけに渡し、変更時の確認の失効、候補と明示確認の入力境界を実装する。独立点検対象。
      AC: AC1, AC3
      依存: T1
      対象: crates/tui/src/input.rs、crates/tui/src/interactive.rs、crates/tui/src/view/tab.rsと分岐画面
- [ ] T3。候補と開始、作成先の表示、旧runを除いた専用workspaceへの移動、子の準備と結果を結ぶ。独立点検対象。
      AC: AC1, AC2, AC3
      依存: T2
      対象: crates/tui/src/view/tab/agent_fork.rsと関連表示・結果の経路
- [ ] T4。固定配布と実Git・実内外TTYで通常、編集と失効、切断とGit途中効果、同じ場所への分岐を観測する。旧候補と利用手順、独立レビューを記録する。
      AC: AC1, AC2, AC3, AC4
      依存: T3
      対象: scripts、docs/tui.md
