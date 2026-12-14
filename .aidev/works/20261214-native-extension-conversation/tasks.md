# タスク計画: 会話から拡張専用の操作をする（T7.14.conversation）

## タスク
- [x] T1: ループバック HTTP 補助・`extension_actions` モジュール・会話窓 UI 実装と単体テスト・リリースビルド
      AC: AC1, AC2
      対象: `crates/management-client/src/loopback.rs`, `crates/desktop-assistant/src/extension_actions.rs`, `crates/desktop-assistant/src/lib.rs`, `crates/desktop-assistant/src/linux/conversation_window.rs`
      検証: `rustfmt --edition 2024 --check`、Linux `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-management-client loopback`、`CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --lib extension_actions`、および `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant` を通す。
- [x] T2: Linux X11 + GTK/AT-SPI + 専用 WebView 実機スモーク実装と実行
      AC: AC2, AC3
      対象: `scripts/smoke_desktop_extension_conversation.py`
      検証: `DISPLAY=:98 dbus-run-session -- /usr/bin/python3 scripts/smoke_desktop_extension_conversation.py` を実行し、Rust 拡張・Node.js JS 拡張の会話窓からの操作・結果表示・専用窓確認・旧 `run_id` 対象不一致拒否・ウィンドウ終了後の PTY 継続を確認する。
- [x] T3: ドキュメント更新・進捗台帳同期・標準スモーク・独立最終レビュー・マージ
      AC: AC4
      対象: `docs/desktop-assistant.md`, `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261214-native-extension-conversation/{decisions,test-result,review}.md`
      検証: `docs/desktop-assistant.md` 追記、`T7.14.conversation` のみ `accepted` 同期、`python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）、独立最終レビュー（`FINDINGS: 0`）、`./scripts/aidev verify --strict` を通して `main` へマージ・push する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/management-client/src/loopback.rs`・`crates/desktop-assistant/src/{extension_actions.rs,lib.rs,linux/conversation_window.rs}` | ループバック API 補助・会話対象の一致検証・拡張操作一覧/実行・会話窓 GTK UI・専用窓起動と子回収 | `cargo test --release --locked -p sodashitsu-management-client loopback`、`cargo test --release --locked -p sodashitsu-desktop-assistant --lib extension_actions`、`cargo build --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant` |
| `scripts/smoke_desktop_extension_conversation.py` | 実機 X11 会話窓からの Rust/Node.js 拡張操作・結果確認・対象不一致拒否・専用窓連携 | `DISPLAY=:98 dbus-run-session -- /usr/bin/python3 scripts/smoke_desktop_extension_conversation.py` |
| `docs/desktop-assistant.md`・`docs/migration/progress.{json,md}`・親台帳 | 仕様文書・進捗集計・標準スモーク整合 | `python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`、`./scripts/aidev verify --strict` |
