# タスク: 拡張入力runtime

## 方針 / 順序 / 検証
ログ→rate/pacer/IO結線→実Node/native smoke/docsの直列。小規模で既存IO所有内の結線なのでsubtask化しない。T1/T2は壊れやすいため独立taskcheck後local commit。T3はfixture/docs中心でcross/finalへ集約。T4はtest/review工程で実行する自前製品差分なしのタスク。全体の完成へ読み替えず、task別local commit、途中pushなし、deliver後も継続。

- [x] T1: 有界UTF8/UTF16 stderrログと旧oracle照合
      対象: crates/extension-host/src/{lib,logs}.rs、tests/logs.rs、fixtures/extensions/stderr.json、現work capture-logs.mjs。research A3/A4。
      依存: なし
      AC: AC3
      点検: 独立taskcheck（Unicode/上限/診断情報）、local commit
- [x] T2: 共有時計/rate pacerと実stdout/stderr read/行emitへの結線
      対象: crates/extension-host/src/process/{mod,linux,io,limits}.rs、既存process testsへの引数調整、新規private IO paused tests。research A1/A2。
      依存: T1
      AC: AC1, AC2
      点検: 独立taskcheck（非同期/取消/流量/所有）、local commit
- [x] T3: 実processでrate/ログ/停止検証、smoke/config/docs更新
      対象: crates/extension-host/src/bin/fixture.rs、examples/input_smoke.rs、Cargo.toml、fixtures/process/input.mjs、scripts/smoke、.aidev/config.yml、AGENTS.md、README.md、docs/compat.md、docs/migration/progress.md。research A4/A5。
      依存: T2
      AC: AC1, AC2, AC3, AC4
      点検: cross/finalへ集約、targeted smoke後local commit
- [ ] T4: 全体検証と独立最終review/着地（test/review工程で消化）
      対象: 現work test-result/review/evidence、fmt/clippy/tests/release、既定依存tree、外部worktree8smoke、原本hash/HEADcleanとoracle再採取。
      依存: T3
      AC: AC4
      点検: crossと最終独立review。製品差分なし、記録commit後次workへ
