# タスク計画: 通知から拡張へ進む（T7.14.notification）

## タスク
- [x] T1: サーバー拡張通知ストア・RPC・HTTP API・サンプル拡張・デスクトップ通知窓 UI 実装と単体テスト・ビルド
      AC: AC1, AC2
      対象: `crates/server/src/runtime/extensions.rs`, `crates/server/src/runtime/extensions/notices.rs`, `crates/server/src/runtime/extensions/control.rs`, `crates/server/src/runtime/http.rs`, `crates/server/src/runtime/mod.rs`, `crates/management-client/src/loopback.rs`, `crates/desktop-assistant/src/extension_notices.rs`, `crates/desktop-assistant/src/lib.rs`, `crates/desktop-assistant/src/main.rs`, `crates/extension-sdk/examples/app.rs`, `packages/extension-sdk/examples/app.mjs`
      検証: `rustfmt --edition 2024 --check`、単体テスト（`sodashitsu-server` 拡張通知、`sodashitsu-management-client loopback`、`sodashitsu-desktop-assistant --lib extension_notices`）、およびリリースビルド（`soda`, `soda-desktop-assistant`, `examples/app`）を通す。
- [ ] T2: Linux X11 + GTK/AT-SPI + 専用 WebView 実機スモーク実装と実行
      AC: AC2, AC3
      対象: `scripts/smoke_desktop_extension_notification.py`
      検証: `DISPLAY=:98 dbus-run-session -- /usr/bin/python3 scripts/smoke_desktop_extension_notification.py` を実行し、未認証 401、Rust 拡張・Node.js JS 拡張の通知発行・通知窓からの専用窓起動・明示失効後の `stale` 拒否・拡張無効化による自動失効・PTY 継続を確認する。
- [ ] T3: ドキュメント更新・進捗台帳同期・標準スモーク・独立最終レビュー・マージ
      AC: AC4
      対象: `docs/desktop-assistant.md`, `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261214-native-extension-notification/{decisions,test-result,review}.md`
      検証: `docs/desktop-assistant.md` 追記、`T7.14.notification` のみ `accepted` 同期、`python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`（17/17）、独立最終レビュー（`FINDINGS: 0`）、`./scripts/aidev verify --strict` を通して `main` へマージ・push する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/server/src/runtime/{extensions.rs,extensions/notices.rs,extensions/control.rs,http.rs,mod.rs}` | 拡張通知の発行・失効・停止時自動失効・HTTP 401/current/stale | `cargo test --release --locked -p sodashitsu-server extension_notices`、`cargo build --release --locked -p sodashitsu-server --bin soda` |
| `crates/management-client/src/loopback.rs`・`crates/desktop-assistant/src/{extension_notices.rs,lib.rs,main.rs}` | ループバック許可・通知窓 UI・`confirm-open` 確認・子回収 | `cargo test --release --locked -p sodashitsu-management-client loopback`、`cargo test --release --locked -p sodashitsu-desktop-assistant --lib extension_notices`、`cargo build --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant` |
| `crates/extension-sdk/examples/app.rs`・`packages/extension-sdk/examples/app.mjs`・`scripts/smoke_desktop_extension_notification.py` | 実機 X11 通知窓からの Rust/Node.js 拡張通知・失効・専用窓遷移 | `cargo build --release --locked -p sodashitsu-extension-sdk --example app`、`DISPLAY=:98 dbus-run-session -- /usr/bin/python3 scripts/smoke_desktop_extension_notification.py` |
| `docs/desktop-assistant.md`・`docs/migration/progress.{json,md}`・親台帳 | 仕様文書・進捗集計・標準スモーク整合 | `python3 scripts/migration-progress.py --check --previous <prev>`、`env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`、`./scripts/aidev verify --strict` |
