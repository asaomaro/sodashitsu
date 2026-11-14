# タスク: process transport

## 実装方針

共通API/有界I/O→Linux supervisor→実process検証→smoke/docs。1つの独立library機能として単一workで実装する。
controller/全体serverには範囲を広げず、Windows/macOS backendは後続へ残す。

## 作業順序と依存関係

下の依存に従う。spawn前後の所有権とcleanup順序を先に確認する。

## リスク / 留意点

PID再利用、group合図後のreap、Drop/runtime終了、queue満杯とキャンセル、stderr混入が要点。
原典/外部APIは主担当が直接照合。別contextは内部整合/正確性/規約を点検する。

## テスト方針

実Node/native child、SIGTERM無視/子孫/自然exit/drop/未消費出力、512行/8MiB、UTF8/EOF/pipe失敗を検証。
writer stall/期限helperはpaused clock、通常stopは実時間で確認。
fmt、clippy/tests --workspace --all-features、release/default codec buildとprocess/test-support build、外部worktree smoke。
T1/T2は状態/資源/公開APIとしてtaskcheck。T3/T4のテスト/文書だけの差分はcross/最終reviewにまとめる。
修正には差分再review。testによる不具合修正があればnegative control規約を適用する。

## タスク

- [x] T1: optional feature、共通API/Completion/budgets、cancel可能なstdio taskを作る。
      対象: `crates/extension-host/Cargo.toml`, `src/process/mod.rs`, `src/process/io.rs`, `src/lib.rs`（新規/更新） / research A2/A3/A4
      依存: なし
      AC: AC2, AC4, AC6
      点検: 独立taskcheck。
- [x] T2: Linux spawn/setsid/WNOWAIT/group guard/終了期限を実装する。
      対象: `crates/extension-host/src/process/linux.rs`（新規）、process/mod.rs / research A1/A4、architecture「Drop / 異常」
      依存: T1
      AC: AC1, AC3, AC4
      点検: 独立taskcheck。
- [x] T3: test-support native/Node fixtureと実process integration testを追加する。
      対象: `crates/extension-host/src/bin/fixture.rs`, `tests/process.rs`, `fixtures/process/echo.mjs`（新規）、Cargo test-support設定 / design「テスト / smoke」
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4, AC6
      点検: テストだけの差分はcross/最終review。実装修正が出たら対象差分を再点検。
- [x] T4: release process smokeとOS/未実装境界の文書を追加し全検証を行う。
      対象: `crates/extension-host/examples/process_smoke.rs`, `scripts/smoke_process.py`（新規）、scripts/smoke、.aidev/config.yml、README.md、AGENTS.md、docs/compat.md
      依存: T3
      AC: AC5, AC6
      点検: cross/最終review。全チェック/smokeの実行はtest工程で消化。
