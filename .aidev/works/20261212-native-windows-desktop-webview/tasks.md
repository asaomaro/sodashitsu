# タスク計画: Windowsの通常・専用WebView（T10.02.windows）

## タスク
- [x] T1: Windows WebView2 実装と `Cargo.toml`/`Cargo.lock` 更新
      AC: AC1, AC2, AC3, AC4, AC5
      対象: `crates/desktop-assistant/Cargo.toml`, `Cargo.lock`, `crates/desktop-assistant/src/webview_main.rs`
      検証: `common` モジュール抽出（CLI/URL/ナビゲーション境界の共用）と `#[cfg(target_os = "windows")] mod windows`（`ComGuard`, `WindowGuard`, `Win32Window`, `wry::WebContext`, `wry::WebViewBuilder::build(&window)`、`with_incognito(true)`/`with_devtools(false)`/ナビゲーション・新規ウィンドウ・権限拒否、`GetMessageW > 0`）を実装し、Linux/Windows 両方の単体テスト・Windows MSVC リリースビルド・`cargo fmt -- --check` を通す。
- [x] T2: Windows 11 実機スモーク検証とドキュメント更新
      AC: AC1, AC2, AC3, AC4, AC5
      対象: `scripts/smoke_windows_desktop_webview.py`, `scripts/win_cdp_webview_driver.mjs`, `docs/desktop-assistant.md`
      検証: 隔離 `soda` に対し Windows 11 実機で `soda-desktop-webview.exe` を起動し、CLI 境界・未認証 401・通常 WebView（タイトル、ログイン、日本語 IME→PTY、クリップボード PNG 画像貼り付け→`clipboard-image` 保存＆PTY パス入力、OSC 1337 実描画、外部オリジン遷移ブロック、`WM_CLOSE` 正常終了＆PTY 継続）・再起動時の資格非残存・専用エージェント端末 WebView（タイトル・`#soda-native-agent=...` 固定・同一 run PTY 操作・固定外遷移ブロック・`WM_CLOSE` 正常終了＆PTY 継続）を確認し、`docs/desktop-assistant.md` を更新する。
- [x] T3: 独立レビュー・台帳同期・最終着地
      AC: AC5
      対象: `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261212-native-windows-desktop-webview/test-result.md`, `.aidev/works/20261212-native-windows-desktop-webview/review.md`
      検証: 独立 cross レビュー・fresh 最終レビュー（`FINDINGS: 0`）を通過し、`T10.02.windows` を `accepted` に同期、`python3 scripts/migration-progress.py --check`・`./scripts/aidev smoke`・`./scripts/aidev verify --strict` を通過させて作業ブランチおよび `main` へマージ・push する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/desktop-assistant/Cargo.toml`・`Cargo.lock`・`crates/desktop-assistant/src/webview_main.rs` | Linux/Windows `soda-desktop-webview` の CLI 解析・ナビゲーション許可境界・ビルド | Linux/Windows `cargo test --release --locked -p sodashitsu-desktop-assistant --features native-webview`、Windows `cargo build --release --locked --bin soda-desktop-webview`、`cargo fmt -- --check` |
| `scripts/smoke_windows_desktop_webview.py`・`scripts/win_cdp_webview_driver.mjs` | Windows 11 通常/専用 WebView2 の起動・IME・画像・資格境界・終了・PTY 継続 | `python3 scripts/smoke_windows_desktop_webview.py` |
| `docs/desktop-assistant.md`・`docs/migration/progress.{json,md}`・親台帳 | Windows WebView2 提供範囲仕様・進捗集計整合 | `python3 scripts/migration-progress.py --check --previous <prev>`、`./scripts/aidev smoke` |
