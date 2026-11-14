# 作業分解: 拡張の起動準備

## 方針・順序 / split判定
環境builder→Node探索とadapter→実process検証の順に直列実装する。小規模な単一変更なのでsubtask化しない。環境と実行先選択は安全境界のため独立taskcheck、fixture/docs追加はcrossと最終reviewへまとめる（AGENTS規則）。

- [x] T1: 環境builderと旧実装oracle比較、raw OS環境のテスト
      対象: 新規src/launch.rs、tests/launch_environment.rs（crate extension-host）、fixtures/extensions/launch-environment.json、scripts/generate-launch-oracle.mjs。research A1,A2,F5。
      依存: なし
      AC: AC1, AC2
      点検: delegated taskcheck（認証/PATH境界）
- [x] T2: filesystem Node探索、native/JS/legacy LaunchSpec adapterと異常系テスト
      対象: crates/extension-host/src/launch.rs、tests/launch_node.rs。research A3,A4。
      依存: T1
      AC: AC3, AC4
      点検: delegated taskcheck（起動先選択）
- [x] T3: 実native/Node/legacy env・argv・通信確認、smokeと文書
      対象: crates/extension-host/src/bin/fixture.rs、examples/launch_smoke.rs、Cargo.toml、fixtures/process/environment.mjs、scripts/smoke、scripts/smoke_launch.py、scripts/check_launch_override.py、.aidev/config.yml、README.md、AGENTS.md。
      依存: T2
      AC: AC4, AC5
      点検: cross + final reviewへ統合
- [x] T4: 全チェックと外部worktree smoke、独立reviewの記録（test/review工程で消化）
      対象: 現work test-result.md、review.mdと既存全体テスト。
      依存: T3
      AC: AC5
      点検: 検証のみ、自前の製品差分なし
