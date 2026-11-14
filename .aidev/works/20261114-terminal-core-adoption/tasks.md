# タスク: Rust端末状態コアの段階採用

## 実装方針 / 分割判定
固定fixture→所有kernel→有限Session→観測/checkpoint→比較とrelease smoke→全体検証を直列に進める。vendor23Rustfileは1つの固定import/差分監査単位であり、独自ロジックは数fileの小さいfacade。共同検証する不可分な小〜中規模workとしてsubtaskに分割しない。親migrationから既に端末adoptionだけを分離済みで、PTY/サーバ/GUIを足さない。vendorを除く新規製品fileを数十に膨らませない。

## 作業順序と依存関係
下の依存に従う。rootのみ外部/原典照合を行う。taskごとlocal commit、最終pushは全体完了後。全て終わっても親残タスクへ続行。

## テスト方針 / リスク
- 47case/34path/width2profileは固定HEAD原典から採取済み。projectionの既知9case残差を隠さずexact setで検査。full serializer/metadata/images/live等は後続台帳へ。
- kernel hook、Session予算/Poisoned、checkpoint不変性/復元には独立taskcheck。文書/fixture/test追加のみはcross/finalへ集約。
- 異常系/分割制御列/Unicode/通常代替/resize/history/replay、各種limit拒否時の無変更、response overflow/resetを実行。修正はfixだけ戻す負対照/厳密復旧。
- fmt/clippy全features全targets、workspace tests/default/release、別worktree既存12+terminal release smoke。Windows/macOS実機未検証を記録。仮想capacity/sizeofをRSS削減としない。

## タスク
- [x] T1: 固定oracle/width table/比較provenanceの配置
      対象: tools/compat/terminal/{oracle,widths,sources}.jsonと採取script、現work研究probe/証跡。research A1–A5、architecture fixture。
      依存: なし
      AC: AC1, AC3, AC4
      点検: fixture/docsとしてcross/final、全byte再生成確認後local commit
- [ ] T2: 固定alacritty kernelの所有importと3opt-in hook
      対象: third_party/alacritty_terminal/src/term/mod.rs、同crate元source/license/manifest、差分/provenance。research F12/F13/F15/F20・kernel-probe.patch、architecture vendor。
      依存: T1
      AC: AC2, AC3, AC4
      点検: taskcheck（width/inactive readonly/resize defaultとopt-in）、local commit
- [ ] T3: Config/limits/予算/処理とnative responseの有限Session
      対象: crates/terminal/Cargo.toml/src/{lib,widths}.rs、Cargo.toml/lock、crates/terminal/tests/session.rs（新規）。design API/異常系、architecture Session/EventSink。
      依存: T2
      AC: AC2, AC3, AC4, AC5
      点検: taskcheck（admission無変更/正規化/Poisoned/予算）、local commit
- [ ] T4: 借用state観測と不変checkpoint/restore/reset
      対象: crates/terminal/src/lib.rs（必要ならview.rsへ分割）、tests/session.rs。design view/checkpoint、architecture View/CellRef/restore。
      依存: T3
      AC: AC2, AC3, AC5
      点検: taskcheck（両grid/履歴/不変性/restore応答/分割input）、local commit
- [ ] T5: 原典比較matrix/既知差、release smoke、利用制約と親台帳
      対象: crates/terminal/tests/compat.rs/examples/terminal_smoke.rs、tools/compat/terminal/known-differences.json、scripts/smoke、.aidev/config.yml、docs/terminal-core.md/docs/migration/progress.md/README.md/AGENTS.md、親tasks.md。research最終evidenceとdesign比較。
      依存: T4
      AC: AC1, AC2, AC3, AC4, AC5, AC6
      点検: fixture/docs/test追加はcross/final、targeted release smoke後local commit
- [ ] T6: 全体検証/独立最終review/修正再review/local着地（test/review工程）
      対象: 現work test-result/review/evidence、全workspace checks、外worktree全13smoke、source/provenance再確認。
      依存: T5
      AC: AC1, AC2, AC3, AC4, AC5, AC6
      点検: 自前製品差分なし、cross後test/reviewを消化。親T3未完了、次のterminal compatibility workへ継続
