# 設計書: Windowsの通常・専用WebView（T10.02.windows）

## 1. 変更対象ファイル
1. **`crates/desktop-assistant/Cargo.toml`** および **`Cargo.lock`**:
   - `[target.'cfg(any(target_os = "linux", target_os = "windows"))'.dependencies]` へ `url = { version = "=2.5.8", optional = true }` と `wry = { version = "=0.57.2", default-features = false, features = ["os-webview"], optional = true }` を配置（Linux の依存バージョン・feature は一切変えない）。
   - `[target.'cfg(target_os = "windows")'.dependencies]` に `raw-window-handle = { version = "=0.6.2", optional = true }` と `windows-sys = { version = "=0.61.2", features = ["Win32_Foundation", "Win32_Graphics_Gdi", "Win32_System_Com", "Win32_System_LibraryLoader", "Win32_UI_WindowsAndMessaging"], optional = true }` を追加。
   - `[features]` の `native-webview` に `"dep:raw-window-handle"`, `"dep:windows-sys"` を追加（非 Windows ではターゲット依存が無効のため影響なし。すべて `Cargo.lock` 既存バージョンと一致するため、新規クレート追加はなく `Cargo.lock` の `sodashitsu-desktop-assistant` 依存エッジのみを更新し、`--locked` ビルドと整合させる）。
2. **`crates/desktop-assistant/src/webview_main.rs`**:
   - OS 非依存の共通モジュール `common`（`USAGE`, `Launch`, `Target`, `Launch::parse`, `Launch::location`, `permits_navigation`, `permits`, および既存単体テスト群）を抽出し、`linux` と `windows` の両方から共用する。
   - `#[cfg(target_os = "linux")] mod linux` は既存 GTK + WebKit2GTK 実装をそのまま維持する。
   - `#[cfg(target_os = "windows")] mod windows` を新規実装する:
     - CLI 解析（`--help` -> exit 0、`Launch::parse` 失敗 -> stderr + exit 2）は Linux と完全同一契約。
     - Win32 COM STA 初期化を RAII ガード（`ComGuard`）で管理し、`CoInitializeEx(null(), COINIT_APARTMENTTHREADED)` が `S_OK` / `S_FALSE` を返した場合のみ drop 時に `CoUninitialize()` を呼ぶ（`RPC_E_CHANGED_MODE` 等の失敗時は呼ばない）。
     - Win32 ウィンドウクラス登録（`SodashitsuWebViewWindow`）、トップレベルウィンドウ生成（タイトル: 通常 `"操舵室 WebView"` / 専用 `"エージェント端末 WebView"`、初期サイズ 960×680）を RAII ガード（`WindowGuard`）で管理し、早期エラー時を含め確実に `DestroyWindow` する。
     - `Win32Window(HWND)` に `raw_window_handle::HasWindowHandle` を実装し、`wry::WebContext::new(user_data_dir)`（`WEBVIEW2_USER_DATA_FOLDER` 優先、未設定時は `%LOCALAPPDATA%\Sodashitsu\WebView2` または `%TEMP%\soda-desktop-webview`）と `wry::WebViewBuilder::new_with_web_context(&mut web_context)` でトップレベル埋め込み `build(&window)` を呼ぶ（`wry` 0.57.2 の `build(&window)` は内部で `resize_to_parent()` と `SetWindowSubclass` による `WM_SIZE` 自動追従を行うため、`GWLP_USERDATA` への生ポインタ格納や自前 `WM_SIZE` ハンドラを持たず `unsafe` 面を最小化する）。
     - セキュリティ境界は Linux と完全同一:
       - `.with_url(location.as_str())`
       - `.with_incognito(true)`
       - `.with_navigation_handler(move |url| permits_navigation(endpoint, locked_location.as_ref(), &url))`
       - `.with_new_window_req_handler(|_, _| NewWindowResponse::Deny)`
       - `.with_permission_handler(|_| PermissionResponse::Deny)`
       - `.with_devtools(false)`
     - メッセージループは `GetMessageW(&mut msg, null_mut(), 0, 0) > 0`（`-1` エラーでの無限ループを防止）で回し、`WM_CLOSE` -> `DestroyWindow` -> `WM_DESTROY` -> `PostQuitMessage(0)` で終了する。解放順は `WebView` → `WebContext` → `WindowGuard`（未破棄時のみ `DestroyWindow`）→ `ComGuard`（初期化成功時のみ `CoUninitialize`）を RAII で保証し、`ExitCode::SUCCESS` を返す。
   - `#[cfg(not(any(target_os = "linux", target_os = "windows")))]` にフォールバック `main()`（exit 2）を残す。
3. **`scripts/smoke_windows_desktop_webview.py` + `scripts/win_cdp_webview_driver.mjs`**:
   - WSL2 側から隔離された `soda`（ローカル 127.0.0.1 ephemeral port、隔離 `state-dir`/`HOME`）を起動し、Windows 11 側で `soda-desktop-webview.exe` を実機起動・観測するスモークスクリプト。
   - ユーザー名や絶対パスをハードコードせず、`cmd.exe /c echo %USERPROFILE%` / `%TEMP%` + `wslpath` で動的に解決する。
   - 検証項目（AC1〜AC4 の全項目に対応）:
     1. CLI 境界: `--help`(0)、非ループバック URL(2)、不完全/非正規 UUID(2)。
     2. 未認証 API 401 確認（`GET /api/v1/workspaces`、`POST /api/v1/panes/{id}/clipboard-image`）。
     3. 通常 WebView（`--url http://127.0.0.1:<port>`）起動（隔離 `WEBVIEW2_USER_DATA_FOLDER` + 観測用 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<cdp_port>`。本番バイナリの `with_devtools(false)` 等は一切変更しない）:
        - Win32 ウィンドウタイトル `"操舵室 WebView"` の実存在確認。
        - ログイン（トークン入力→接続完了）、WebView2 内での日本語 IME 入力（`Input.imeSetComposition` + `Input.insertText`）→実 PTY 反映確認。
        - クリップボード PNG 画像貼り付け（フォーカスされた `.xterm-helper-textarea` への PNG `paste` イベント）→`POST /api/v1/panes/{id}/clipboard-image` 成功・`state/clipboard-images/` 保存・実 PTY への画像パス入力確認。
        - 端末内画像（OSC 1337 PNG）の実描画（キャンバス非透明ピクセル > 0）確認。
        - 外部オリジン（`https://example.invalid/`）への遷移試行が `permits_navigation` によりブロックされ、同一ループバックオリジンに留まることの確認。
        - Win32 `WM_CLOSE` 送信で `soda-desktop-webview.exe` が終了コード 0 で終了し、サーバー側の既存 PTY セッションが継続していることを確認。
     4. 再起動時の資格非残存（インプライベート境界）: 同じ `WEBVIEW2_USER_DATA_FOLDER` で通常 WebView を再起動した際、前回ログインの認証状態が残らずログイン画面に戻ることを確認し、`WM_CLOSE` で終了コード 0。
     5. 専用エージェント端末 WebView（`--url ... --workspace <ws> --pane <pane> --run <run>`）起動:
        - Win32 ウィンドウタイトル `"エージェント端末 WebView"` の実存在確認。
        - URL が `#soda-native-agent=<ws>&pane=<pane>&run=<run>` へ固定されていること、ログイン後に同じ run の実 PTY 出力・操作が通ること、固定 URL 以外（ルート `/` や別フラグメント）への遷移がブロックされることを確認。
        - `WM_CLOSE` で終了コード 0、サーバー側 PTY 継続確認。
4. **`docs/desktop-assistant.md`**:
   - Windows 11 WebView2（`soda-desktop-webview.exe`）のビルド・起動・CLI 引数・インプライベート/ナビゲーション/権限境界・提供範囲（通常/専用 WebView）と検証コマンドを追記。
5. **台帳同期（AC5）**:
   - `docs/migration/progress.json`（`T10.02.windows` を `accepted` に更新）、`docs/migration/progress.md`（`scripts/migration-progress.py` で再生成）、`.aidev/works/20261115-native-sodashitsu/tasks.md`（親台帳の同期）。

## 2. リスクと対策
- **Win32 `unsafe` と解放順**: `wry::WebViewBuilder::build(&window)` の内部リサイズ追従を使うことで `GWLP_USERDATA` 生ポインタや自前 `WM_SIZE` を排除し、`ComGuard`・`WindowGuard` による RAII でエラー経路・通常終了時の解放順（`WebView` → `WebContext` → `DestroyWindow` → `CoUninitialize`）と `GetMessageW > 0` を保証する。
- **WSL→Win32 への引数・環境変数受け渡し**: Windows `.exe` 起動時は必ず `stdin=subprocess.DEVNULL` を渡し、隔離 `WEBVIEW2_USER_DATA_FOLDER` と `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` は `WSLENV` 経由（パス変換なしの `/w`）で明示的に渡す。

## 3. 検証計画
- Linux 既存回帰: `cargo test --release --locked -p sodashitsu-desktop-assistant --features native-webview` および `cargo fmt -- --check`
- Windows MSVC ビルド＆単体テスト:
  - `cargo test --release --locked --manifest-path \\wsl.localhost\Ubuntu\workspaces\sodashitsu-rust\Cargo.toml --target-dir %TEMP%\soda-win-target -p sodashitsu-desktop-assistant --features native-webview --bin soda-desktop-webview`
  - `cargo build --release --locked --manifest-path \\wsl.localhost\Ubuntu\workspaces\sodashitsu-rust\Cargo.toml --target-dir %TEMP%\soda-win-target -p sodashitsu-desktop-assistant --features native-webview --bin soda-desktop-webview`
- 実機 Windows 11 スモーク: `python3 scripts/smoke_windows_desktop_webview.py`
- 台帳・標準検証: `python3 scripts/migration-progress.py --check`, `./scripts/aidev smoke`, `./scripts/aidev verify --strict`
