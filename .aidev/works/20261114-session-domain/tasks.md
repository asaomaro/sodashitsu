# タスク: session domain

## 実装方針
root直列でcorpus→pure schema→release/docsの順。一次照合はroot、独立点検だけ委譲、各task local commit。

## 作業順序と依存関係
T1→T2→T3→T4。実state/serverは触らず純粋境界のみ。schema型/入力予算/正規化の3つを同じtaskで点検する。

## リスク / 留意点
旧IDの過剰拒否、optional null/default混同、unknown strict/strip、救済fieldの全体失敗化、Unicode codepoint/regex/UUID/数値差、viewが無い時とある時のrefineの違い。fixtureと実装の同じ誤りを防ぐためfrozen ASTから正解を採取する。

## テスト方針
324case以上のprimary corpus（成功値比較も）、各budget/JSON/丸め/秘密非漏洩、default/full/clippy/releaseと外部committed15smoke。新機能の比較corpusなのでfix-only負対照の対象ではない。回帰不具合を修正する場合は条項に従い追加する。T2重要taskcheck、T1/T3はcross、fresh final必須。

## タスク
- [x] T1: root原典corpusとsource監査を確定する
      対象: tools/compat/session/capture.mjs、oracle.json、現work research/source evidence
      依存: なし
      AC: AC1, AC3
      点検: fixtureのみcross/finalへ、root frozen HEAD/clean/hash/AST出所を照合、local commit
- [x] T2: pure domain schemaと有界公開API/比較testを実装する
      対象: Cargo.toml/Cargo.lock、crates/domain/Cargo.toml、src/lib.rs/schema.rs/scalars.rs、tests/session.rs
      依存: T1
      AC: AC1, AC2, AC3
      点検: taskcheck（全schema分岐/予算/正規化/参照/秘密）、scoped tests/clippy、local commit
- [x] T3: release smokeと文書/親台帳・全体検証を同期する
      対象: crates/domain/examples/session_smoke.rs、scripts/smoke、.aidev/config.yml、docs/session-domain.md、AGENTS.md、docs/migration/progress.md、親tasks T6、現work evidence
      依存: T2
      AC: AC1, AC2, AC3
      点検: test/doc導線のみcross/finalへ、workspace checks1回、local commit。製品schema修正ならT2点検へ戻す
- [ ] T4: 外部15smoke・fresh最終review・local着地（test/review工程）
      対象: 現work test-result/review/metrics/state、committed外部worktree
      依存: T3
      AC: AC1, AC2, AC3
      点検: cross/外部smoke/fresh finalと修正再review、task local履歴を保ち次未完了へ継続、途中push無し
