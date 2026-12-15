# タスク計画: 既定の共有デーモン構成でCodexの完了を受け取る（T8.17.default-codex）

## タスク
- [x] T1: `crates/pty` と `crates/server` の既定 Codex 完了報告元証明の実装・単体試験・`soda` ビルド
      AC: AC1
      対象: `crates/pty/src/linux/observation.rs`, `crates/server/src/runtime/pane_invocation.rs`, `crates/server/src/runtime/panes/{mod.rs,hub.rs}`
      検証: `rustfmt --edition 2024 --check <変更 .rs>`, `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-pty --lib completion`, `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-server --lib notification`, `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-server --bin soda`
- [x] T2: 実 `codex`（既定起動・`--no-daemon` なし）E2E スモークの実装と実行
      AC: AC1, AC2
      対象: `scripts/smoke_default_codex_completion.py`
      検証: `python3 -m py_compile scripts/smoke_default_codex_completion.py && timeout -k 5 180 /usr/bin/python3 scripts/smoke_default_codex_completion.py`
- [x] T3: 進捗台帳同期（`T8.17.default-codex` 受入）・標準スモーク・独立最終レビュー・マージ
      AC: AC3
      対象: `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261215-native-default-codex-completion/{decisions.md,test-result.md,review.md}`
      検証: `migration-progress.py --check --previous`, `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）, 独立最終レビュー（`FINDINGS: 0`）, `./scripts/aidev verify --strict`

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/pty/src/linux/observation.rs` | 既定／`--no-daemon`／共有デーモン Codex 完了報告元の検証となりすまし拒否 | `cargo test --release --locked -p sodashitsu-pty --lib completion`, `scripts/smoke_default_codex_completion.py` |
| `crates/server/src/runtime/{pane_invocation.rs,panes/{mod.rs,hub.rs}}` | `pane.sock` 経由の Codex 完了証明取得・前景一致・`run1`/`run2` 隔離 | `cargo test --release --locked -p sodashitsu-server --lib notification`, `scripts/smoke_default_codex_completion.py`, `scripts/smoke_claude_completion.py` |
