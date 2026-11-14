# タスク: 端末応答所有役割

## 実装方針
既存library内部の役割と全応答入口を共同で変更し基本回帰を付ける。次に元133caseのrole比較とrelease smokeへ結線し文書/親台帳を同期する。小規模の不可分library変更なのでsubtask層は使わず通常task単位local commit。root直列、一次照合root、点検のみ委譲。

## 作業順序と依存関係
下の依存に従う。核の役割と復元を先に点検し、全corpusを後から通す。

## リスク / 留意点
OSC metadataまで抑止/notifyやnative入口の漏れ/reset restoreのOwner化/文字幅との混同。既存Configは変えず新constructorだけ追加。有限budget/live禁止維持、途中push無し。

## テスト方針
元133×2/47/92/50path bytes不変、両role/両width/state/metadata比較、count/byte超query列/native PtyWrite、checkpoint/context/通知/reset/finite budgets。抑止やrole引継ぎのfix-only負対照をruntime失敗/再build/exact復旧で確認。T1は状態/応答のためtaskcheck、T2テスト/smokeのみとT3文書はcrossへ。最後fresh独立reviewと必要修正の再review。全体fmt/clippy/test/default/releaseは関連製品差分後に1回、committed外部13smokeを実行する。

## タスク
- [x] T1: immutable roleと応答入口・復元を結線する
      対象: crates/terminal/src/lib.rs ResponseRole/EventSink/Session/Checkpoint、src/query.rs State::new/event/osc/dcs/would_notify/notify、tests/response_role.rs（新、基本role/抑止/復元/予算）、research A1–A3
      依存: なし
      AC: AC1, AC2, AC3, AC4
      点検: taskcheck（role/native/compat/metadata/復元/既定互換）、基本tests/負対照、local commit
- [ ] T2: 元corpusのrole横断比較とrelease起動経路
      対象: crates/terminal/tests/response_role.rsの133case op/state比較、lib.rs native入口testの補完、examples/terminal_smoke.rs、research A3/A4
      依存: T1
      AC: AC1, AC2, AC3, AC4
      点検: test/smoke差分のみcross/final、元fixture bytes不変照合root、local commit
- [ ] T3: 役割の説明と段階受入台帳
      対象: docs/terminal-core.md、docs/migration/progress.md、.aidev/works/20261114-rust-migration/tasks.md、現work evidence、research A4
      依存: T2
      AC: AC1, AC2, AC3, AC4
      点検: 文書のみcross/final、全体検証の結果を記録、親T3/live未完了を維持、local commit
- [ ] T4: 外部smoke/最終review/local着地（test/review工程で消化）
      対象: 現work test-result/review/metrics/state、外部committed detached worktree
      依存: T3
      AC: AC1, AC2, AC3, AC4
      点検: 自前製品差分無し、fresh最終review/修正再review、local着地後次workへ継続
