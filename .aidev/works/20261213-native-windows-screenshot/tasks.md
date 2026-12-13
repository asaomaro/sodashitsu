# タスク計画: Windowsで画面取得する（T10.03.windows-capture）

## タスク
- [x] T1: 共有画面取得コア拡張と Windows ネイティブ `soda-desktop-screenshot.exe` 実装・単体テスト
      AC: AC1, AC2
      対象: `crates/desktop-assistant/Cargo.toml`, `crates/desktop-assistant/src/lib.rs`, `crates/desktop-assistant/src/screenshot.rs`, `crates/desktop-assistant/src/screenshot_main.rs`
      検証: `VirtualRect` / `VirtualChoice` / `bgra_to_rgba` / `write_png_new` および Windows Win32 画面取得ウィンドウ（`EnumDisplayMonitors`・`SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`＋失敗時非表示フォールバック・`BitBlt`+`GetDIBits`・プレビュー描画・`GetSaveFileNameW`/`--save-path`・`WM_CLOSE`）を実装し、Linux 単体テスト（`--lib screenshot`）・Windows MSVC 単体テスト（`--lib screenshot` および `--bin soda-desktop-screenshot`）・Windows MSVC リリースビルド・`cargo fmt -p sodashitsu-desktop-assistant -- --check` を通す。
- [x] T2: Windows 11 実機 GUI スモーク検証
      AC: AC1, AC3
      対象: `scripts/smoke_windows_screenshot.py`
      検証: Windows 11 実機上で `soda-desktop-screenshot.exe` を起動し、CLI 境界（`--help`=0, 不正引数=2）、モニター一覧表示・更新・未取得閉鎖（ファイル未作成・exit 0）、`GetWindowDisplayAffinity == WDA_EXCLUDEFROMCAPTURE`（自窓非混入）、明示 `"取得"`→プレビュー→`"PNGを保存…"`（有効 PNG・実モニター寸法一致）、および既存ファイル保護（バイト列不変・exit 0）を確認する。
- [x] T3: ドキュメント更新・標準スモーク・台帳同期・独立最終レビュー・マージ
      AC: AC4
      対象: `docs/desktop-assistant.md`, `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261213-native-windows-screenshot/{decisions,test-result,review}.md`
      検証: `docs/desktop-assistant.md` 追記、`T10.03.windows-capture` のみ `accepted` 同期、`python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）、独立最終レビュー（`FINDINGS: 0`）、`./scripts/aidev verify --strict` を通して `main` へマージ・push する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/desktop-assistant/Cargo.toml`・`src/lib.rs`・`src/screenshot.rs`・`src/screenshot_main.rs` | Linux/Windows 画面取得の境界・30 秒期限・1 回限定・PNG 上限・既存ファイル保護・ビルド | Linux `cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --lib screenshot`、Windows MSVC `cargo test --release --locked -p sodashitsu-desktop-assistant --features native-windows-capture --lib screenshot`・`--bin soda-desktop-screenshot`、Windows MSVC リリースビルド、`cargo fmt -p sodashitsu-desktop-assistant -- --check` |
| `scripts/smoke_windows_screenshot.py` | Windows 11 実機でのモニター選択・取得・保存・既存保護・終了 | `python3 scripts/smoke_windows_screenshot.py` |
| `docs/desktop-assistant.md`・`docs/migration/progress.{json,md}`・親台帳 | Windows 画面取得仕様・進捗集計・標準スモーク整合 | `python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`、`./scripts/aidev verify --strict` |
