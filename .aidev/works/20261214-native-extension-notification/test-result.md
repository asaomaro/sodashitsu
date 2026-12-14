# 検証結果: 通知から拡張へ進む（T7.14.notification）

## 対象
- ベースコミット: `4e0ab0eb`
- T1 コミット: `fe69bd0e`（`crates/server/src/runtime/{extensions.rs,extensions/notices.rs,extensions/control.rs,http.rs}`, `crates/management-client/src/loopback.rs`, `crates/desktop-assistant/src/{extension_notices.rs,lib.rs,main.rs}`, `crates/extension-sdk/examples/app.rs`, `packages/extension-sdk/examples/app.mjs`）
- T2 コミット: `985bb809`（`scripts/smoke_desktop_extension_notification.py`）

## 実行コマンドと結果

| 検証項目 | コマンド | 終了コード | 結果 |
| --- | --- | --- | --- |
| フォーマット検査 | `rustfmt --edition 2024 --check ...`（変更 9 `.rs` ファイル） | 0 | PASS |
| ループバック単体テスト | `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-management-client loopback` | 0 | PASS（8 passed, 0 failed） |
| デスクトップ拡張通知単体テスト | `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --lib extension_notices` | 0 | PASS（1 passed, 0 failed） |
| サーバー拡張通知単体テスト | `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-server --lib notices::tests` | 0 | PASS（1 passed, 0 failed） |
| リリースビルド | `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-server --bin soda -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant -p sodashitsu-extension-sdk --example app` | 0 | PASS |
| 実機 X11 + GTK/AT-SPI + 専用 WebView スモーク | `DISPLAY=:98 dbus-run-session -- /usr/bin/python3 scripts/smoke_desktop_extension_notification.py` | 0 | PASS（Rust・Node.js JS 拡張双方で未認証 401、`拡張通知: 1 件取得` → `拡張専用窓を開きました`、明示失効後の `この拡張通知は失効しました`、無効化自動失効、PTY 継続を確認） |
| 進捗台帳整合チェック | `python3 scripts/migration-progress.py --check --previous <prev_from_4e0ab0eb>` | 0 | PASS（`T7.14.notification` のみ増分、受入重み `60.52/67 = 90.3%`・`180/225`） |
| 標準結合スモーク | `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke` | 0 | PASS（17/17） |

## 進捗台帳への影響
- `T7.14.notification`（重み `1/6`）のみ `remaining` → `accepted`。
- `T7.14.macos` は `remaining` を維持。
