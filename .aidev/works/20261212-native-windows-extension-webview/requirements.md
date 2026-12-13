# 要件定義: Windowsの専用窓で拡張を使う（T7.14.windows）

## 目的
Windows 11（`x86_64-pc-windows-msvc` + Microsoft Edge WebView2 Runtime）上のネイティブ WebView バイナリー `soda-desktop-webview.exe` において、Rust 拡張および Node.js JS 拡張の承認・UI 操作・状態維持・無効化（失効）・通常終了までの一連のライフサイクルを実機検証し、親台帳 `T7.14.windows` を受け入れる。

## 対象範囲
- **検証対象バイナリー**: 既に実装・ビルド済みの Windows 11 向け `soda-desktop-webview.exe`（`crates/desktop-assistant`、`--features native-webview`）、および隔離されたローカル `soda`・Rust 拡張サンプル（`target/release/examples/app`）・Node.js JS 拡張サンプル（`packages/extension-sdk/examples/app.mjs`）。本番バイナリのセキュリティ境界（`with_devtools(false)`・`with_incognito(true)`・ナビゲーション/新規ウィンドウ/権限拒否）は緩和しない。
- **検証スクリプト**: `scripts/smoke_windows_extension_webview.py` および `scripts/win_cdp_extension_driver.mjs` を新規作成し、Windows 11 実機上の `soda-desktop-webview.exe` を観測・検証する。
- **ドキュメント**: `docs/desktop-assistant.md` に Windows 11 WebView2 での拡張専用窓（承認・操作・失効・終了）の提供範囲と検証手順を追記する。
- **台帳同期**: 検証・レビュー通過後、`docs/migration/progress.json` の `T7.14.windows` のみを `accepted` に更新し、`docs/migration/progress.md` と親 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期する。

## 非対象範囲
- 会話からの拡張操作（`T7.14.conversation`）、通知からの拡張遷移（`T7.14.notification`）、macOS（`T7.14.macos`）。
- 製品 Rust ソースコードの不要な変更（不具合が見つからない限り既存 `soda-desktop-webview.exe` をそのまま検証する）。
- 旧 Node 版の初回移行や後方互換フォールバック。

## 受け入れ基準（AC）
- [ ] AC1: **未認証境界と承認前未起動**: 隔離された `soda` に対し未認証 `GET /api/v1/extensions` と `POST /api/v1/extensions/reload` が HTTP 401 を返すこと、および Rust 拡張・Node.js 拡張の両方で承認前は `decision == "pending"` かつ `run_id` が未発行（`None`）であることを確認する。
- [ ] AC2: **Windows 11 WebView2 での承認後表示と UI 操作**: Rust 拡張・Node.js 拡張それぞれについて承認後に `run_id` が発行され、Windows 11 実機で起動した `soda-desktop-webview.exe`（Win32 タイトル `"操舵室 WebView"`）にログインして拡張アプリタブを開き、初期表示（`"SDK app count 0"` と `"増やす"` ボタン）から `"増やす"` を実行して `"SDK app count 1"` へ更新されること（`pageErrors == 0`）を確認する。
- [ ] AC3: **通常終了・PTY 継続と再起動後の状態維持**: Win32 `WM_CLOSE` で `soda-desktop-webview.exe` が終了コード 0 で終了し、サーバー側の既存 PTY セッションおよび拡張 `run_id` が継続すること、ならびに同一 `WEBVIEW2_USER_DATA_FOLDER` で再起動・再ログイン（インプライベート境界維持）した際に拡張アプリの永続状態 `"SDK app count 1"` が維持されていることを確認する。
- [ ] AC4: **無効化（失効）の反映と旧 run 操作の拒否**: 拡張を無効化した際、API 上の `run_id` が `None` になること、開いている Windows WebView2 の UI から `"増やす"` 操作が消えること、および無効化前の旧 `run_id` に対する `POST /api/v1/displays/action` が HTTP 404 または 409 で拒否されること、さらに最終 `WM_CLOSE`（exit 0）後もサーバーおよび PTY が継続していることを確認する。
- [ ] AC5: **ドキュメント・標準スモーク・台帳整合**: `docs/desktop-assistant.md` に Windows WebView2 での拡張対応範囲と検証手順を追記し、`python3 scripts/migration-progress.py --check --previous <prev>`・`./scripts/aidev smoke`（17/17）・`./scripts/aidev verify --strict` が通過すること。
