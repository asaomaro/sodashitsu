# タスク計画: Windowsの端末で通常操作と再接続を行う（T9.02.windows）

## タスク
- [x] T1: `soda-tui.exe` 実装と Windows MSVC / Linux 単体テスト・ビルド
      AC: AC1
      対象: `crates/tui/Cargo.toml`, `crates/tui/src/screen.rs`, `crates/tui/src/connection.rs`, `crates/tui/src/bin/soda_tui.rs`
      検証: `cargo fmt -p sodashitsu-tui -- --check`、Linux `cargo test --release --locked -p sodashitsu-tui --bin soda-tui`、Windows MSVC `cargo test --release --locked -p sodashitsu-tui --bin soda-tui` および Windows MSVC リリースビルド（`soda-tui.exe`）を通す。
- [x] T2: Windows 11 実機 TUI 通常操作・日本語入力・強制切断再接続・離脱スモーク
      AC: AC1, AC2, AC3
      対象: `scripts/smoke_windows_tui.py`
      検証: Windows 11 実機で `python3 scripts/smoke_windows_tui.py` を実行し、CLI/認証境界（0/2/3）、端末描画、通常キー・日本語 UTF-8 入力、強制 TCP 切断からの同一 `run_id` 自動再接続と環境変数継続、および `Ctrl+B q` 離脱（exit 0・PTY 継続）を確認する。
- [ ] T3: ドキュメント更新・標準スモーク・台帳同期・独立最終レビュー・マージ
      AC: AC4
      対象: `docs/windows-release.md`, `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261214-native-windows-tui/{decisions,test-result,review}.md`
      検証: `docs/windows-release.md` 追記、`T9.02.windows` のみ `accepted` 同期、`python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）、独立最終レビュー（`FINDINGS: 0`）、`./scripts/aidev verify --strict` を通して `main` へマージ・push する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/tui/Cargo.toml`・`src/screen.rs`・`src/connection.rs`・`src/bin/soda_tui.rs` | Linux/Windows TUI ビルド・CLI 解析・`Ctrl+B q` 離脱・Win32 コンソール復元・再接続 | `cargo fmt -p sodashitsu-tui -- --check`、Linux/Windows `cargo test --release --locked -p sodashitsu-tui --bin soda-tui`、Windows MSVC リリースビルド |
| `scripts/smoke_windows_tui.py` | Windows 11 実機 TUI の認証・描画・日本語入力・同一 `run_id` 再接続・離脱 | `python3 scripts/smoke_windows_tui.py` |
| `docs/windows-release.md`・`docs/migration/progress.{json,md}`・親台帳 | Windows TUI 仕様・進捗集計・標準スモーク整合 | `python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`、`./scripts/aidev verify --strict` |
