# タスク計画: Windows でネイティブ表示と関連操作を使う（T10.01.windows）

## タスク
- [x] T1: `windows_assistant` コアおよび `soda-desktop-assistant-win` バイナリーの実装と Linux・Windows MSVC 単体テスト・ビルド
      AC: AC1
      対象: `crates/desktop-assistant/Cargo.toml`, `crates/desktop-assistant/src/lib.rs`, `crates/desktop-assistant/src/windows_assistant.rs`, `crates/desktop-assistant/src/windows_assistant_main.rs`
      検証: `rustfmt --edition 2024 --check`、Linux `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --lib windows_assistant`・`--bin soda-desktop-assistant-win` および Linux リリースビルド、Windows MSVC `cargo.exe test --release --locked -p sodashitsu-desktop-assistant --lib windows_assistant`・`--bin soda-desktop-assistant-win` およびリリースビルド（`soda-desktop-assistant-win.exe`）を通す。
- [ ] T2: Windows 11 実機 4 種 Win32 窓＋設定 fail-closed＋認証境界スモークの実装と実行
      AC: AC1, AC2
      対象: `scripts/smoke_windows_desktop_assistant.py`
      検証: `python3 -m py_compile scripts/smoke_windows_desktop_assistant.py && timeout -k 5 120 python3 scripts/smoke_windows_desktop_assistant.py` を実行し、Windows 11 実機 `soda-desktop-assistant-win.exe`（PE `MZ`・SHA-256）での境界 exit 0/1/2/3、設定 schema 1 永続化＆schema 2 fail-closed、4 種実 Win32 窓の可視観測・`WM_CLOSE` exit 0、およびサーバー PTY 継続を確認する。
- [ ] T3: ドキュメント更新・進捗台帳同期・標準スモーク・独立最終レビュー・マージ
      AC: AC3
      対象: `docs/desktop-assistant.md`, `docs/windows-release.md`, `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261214-native-windows-desktop-assistant/{decisions,test-result,review}.md`
      検証: `docs/desktop-assistant.md`・`docs/windows-release.md` 追記、`T10.01.windows` のみ `accepted` 同期、`python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）、独立最終レビュー（`FINDINGS: 0`）、`./scripts/aidev verify --strict` を通して `main` へマージ・push する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/desktop-assistant/{Cargo.toml,src/{lib,windows_assistant,windows_assistant_main}.rs}` | 4 サブコマンド引数検証・schema 1 設定保存/読込・認証境界・Win32 窓表示/終了 | Linux/Windows MSVC `cargo test --release --locked -p sodashitsu-desktop-assistant`・両 OS ビルド |
| `scripts/smoke_windows_desktop_assistant.py` | Windows 11 実機 4 種 Win32 窓表示・`WM_CLOSE`・設定 fail-closed・認証境界・PTY 継続 | `python3 scripts/smoke_windows_desktop_assistant.py` |
| `docs/{desktop-assistant,windows-release}.md`・`docs/migration/progress.{json,md}`・親台帳 | Windows ネイティブ表示仕様・進捗台帳整合・標準スモーク | `migration-progress.py --check --previous`、`aidev smoke`、`aidev verify --strict` |
