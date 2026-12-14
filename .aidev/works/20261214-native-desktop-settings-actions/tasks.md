# タスク計画: 音声・外見などのネイティブ設定を使う（T10.01.settings-actions）

## タスク
- [x] T1: `AppearancePreferences` 永続化・設定窓 UI・立ち絵窓反映の実装と単体テスト・ビルド
      AC: AC1, AC2
      対象: `crates/desktop-assistant/src/preferences.rs`, `crates/desktop-assistant/src/linux/settings_window.rs`, `crates/desktop-assistant/src/linux/settings_window/draft.rs`, `crates/desktop-assistant/src/linux/portrait_window.rs`, `crates/desktop-assistant/src/linux/live_portrait_window.rs`
      検証: `rustfmt --edition 2024 --check`、`CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --lib preferences`、`CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant`、`CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant` を通す。
- [ ] T2: Linux X11 + GTK/AT-SPI 実機設定・反映・負対照スモークの実装と実行
      AC: AC2, AC3
      対象: `scripts/smoke_desktop_settings_actions.py`
      検証: `DISPLAY=:98 dbus-run-session -- /usr/bin/python3 scripts/smoke_desktop_settings_actions.py` を実行し、テーマ・窓レイヤー・トレイ常駐の保存／再起動復元／立ち絵窓反映／不正値 fail-closed を確認する。
- [ ] T3: ドキュメント更新・進捗台帳同期・標準スモーク・独立最終レビュー・マージ
      AC: AC4
      対象: `docs/desktop-assistant.md`, `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261214-native-desktop-settings-actions/{decisions,test-result,review}.md`
      検証: `docs/desktop-assistant.md` 追記、`T10.01.settings-actions` のみ `accepted` 同期、`python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）、独立最終レビュー（`FINDINGS: 0`）、`./scripts/aidev verify --strict` を通して `main` へマージ・push する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/desktop-assistant/src/{preferences.rs,linux/settings_window.rs,linux/settings_window/draft.rs,linux/portrait_window.rs,linux/live_portrait_window.rs}` | `desktop.json` 読み書き・設定窓編集／保存／競合検出・静的／連動立ち絵窓の外見反映 | `cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --lib preferences`、`--bin soda-desktop-assistant`、`cargo build --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant` |
| `scripts/smoke_desktop_settings_actions.py` | 実機 GTK 設定保存・再起動復元・立ち絵適用・不正値 fail-closed | `DISPLAY=:98 dbus-run-session -- /usr/bin/python3 scripts/smoke_desktop_settings_actions.py` |
| `docs/desktop-assistant.md`・`docs/migration/progress.{json,md}`・親台帳 | 仕様文書・進捗集計・標準スモーク整合 | `python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`、`./scripts/aidev verify --strict` |
