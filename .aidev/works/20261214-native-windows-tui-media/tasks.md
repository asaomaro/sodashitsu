# タスク計画: Windowsの端末版でメディア・質問・通知を使う（T9.03.windows）

## タスク
- [x] T1: `crates/tui` クロスプラットフォーム化・`soda-tui.exe` メディア／クリップボード／ファイル／質問／通知実装と Linux・Windows MSVC 単体テスト・ビルド
      AC: AC1
      対象: `crates/tui/Cargo.toml`, `crates/tui/src/connection.rs`, `crates/tui/src/connection/clipboard.rs`, `crates/tui/src/bin/soda_tui.rs`
      検証: `rustfmt --edition 2024 --check`、Linux `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-tui --lib clipboard` および `--bin soda-tui`、Windows MSVC `cargo.exe test --release --locked -p sodashitsu-tui`（`--lib`＋`--bin soda-tui` 双方）および Windows MSVC リリースビルド（`soda-tui.exe`）を通す。
- [ ] T2: Windows 11 実機 TUI メディア・クリップボード・ファイル・質問・通知スモークの実装と実行
      AC: AC1, AC2
      対象: `scripts/smoke_windows_tui_media.py`
      検証: `python3 -m py_compile scripts/smoke_windows_tui_media.py && python3 scripts/smoke_windows_tui_media.py` を実行し、未認証 exit 3、`--inline-images` アタッチ／離脱、`upload-image`、`upload-file`、実 Win32 クリップボードからの日本語 `clipboard-paste`、`questions`/`answer`（実 `sodactl ask` 完了）、`notices`、および PTY 継続を確認する。
- [ ] T3: ドキュメント更新・進捗台帳同期・標準スモーク・独立最終レビュー・マージ
      AC: AC3
      対象: `docs/windows-release.md`, `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261214-native-windows-tui-media/{decisions,test-result,review}.md`
      検証: `docs/windows-release.md` 追記、`T9.03.windows` のみ `accepted` 同期、`python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）、独立最終レビュー（`FINDINGS: 0`）、`./scripts/aidev verify --strict` を通して `main` へマージ・push する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/tui/{Cargo.toml,src/connection.rs,src/connection/clipboard.rs,src/bin/soda_tui.rs}` | Linux/Windows TUI ビルド・POSIX パス検証・画像/ファイルアップロード・Win32 クリップボード・質問/通知サブコマンド | `cargo test --release --locked -p sodashitsu-tui`（Linux & Windows MSVC）、Windows MSVC リリースビルド |
| `scripts/smoke_windows_tui_media.py` | Windows 11 実機での画像・クリップボード・ファイル・質問・通知・認証境界・PTY 継続 | `python3 scripts/smoke_windows_tui_media.py` |
| `docs/windows-release.md`・`docs/migration/progress.{json,md}`・親台帳 | Windows TUI 仕様・進捗集計・標準スモーク整合 | `python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`、`./scripts/aidev verify --strict` |
