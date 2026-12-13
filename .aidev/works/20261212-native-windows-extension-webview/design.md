# 設計書: Windowsの専用窓で拡張を使う（T7.14.windows）

## 1. 変更対象ファイル
1. **`scripts/win_cdp_extension_driver.mjs`**:
   - Windows ネイティブ `node.exe`（v24+、外部依存なし）で動作し、Windows 11 実機上の `soda-desktop-webview.exe`（WebView2）へ CDP 接続して拡張アプリの UI 操作・状態維持・無効化反映を観測するドライバー。
   - 2 つのモードを提供:
     - `operate`: ログイン画面確認 → トークン入力＆送信 → オンボーディング `"スキップ"` 解除 → 拡張アプリタブを開く → `"SDK app count 0"` と `"増やす"` ボタンを観測 → `"増やす"` クリック → `"SDK app count 1"` への遷移を確認（`pageErrors == 0`）。
     - `relogin-and-disable`: 同一 `WEBVIEW2_USER_DATA_FOLDER` での再起動後にログイン画面が出ること（インプライベート境界）を確認 → 再ログイン → 拡張アプリタブを開き永続状態 `"SDK app count 1"` を確認 → ローカル制御 HTTP 通知（またはファイルシグナル）で Python オーケストレーター側へ無効化実行を指示 → 無効化後の UI から `"増やす"` ボタンが消滅することを確認（`pageErrors == 0`）。
2. **`scripts/smoke_windows_extension_webview.py`**:
   - `T7.14.linux-wsl`（`scripts/smoke_wsl_extension_webview.py` / `scripts/smoke_desktop_extension_webview.py`）と同一の拡張ライフサイクル契約を Windows 11 実機 `soda-desktop-webview.exe` で実行するオーケストレーター。
   - ローカルユーザー名や固定パスをハードコードせず、`cmd.exe /c echo %TEMP%` + `wslpath` で Windows 側一時ディレクトリと `soda-desktop-webview.exe` を動的解決する。
   - 実行手順（AC1〜AC4 の全項目に対応）:
     1. `soda`・`soda-desktop-webview.exe`（PE `MZ`）・Rust 拡張（`target/release/examples/app`）・Node.js JS 拡張（`packages/extension-sdk/examples/app.mjs`）の SHA-256 を記録。
     2. 隔離された `soda serve`（`127.0.0.1:<port>`、隔離 `HOME`/`state-dir` `0700`）を起動し、未認証 `GET /api/v1/extensions`・`POST /api/v1/extensions/reload` が HTTP 401 を返すことを確認（AC1）。
     3. 隔離ワークスペース＋実 bash PTY を作成し、Rust 拡張と Node.js 拡張の 2 ケースをそれぞれ独立に検証:
        - プロジェクト内 `.soda/extensions.json` へ拡張を登録＆リロードし、承認前は `decision == "pending"` かつ `run_id is None` であることを確認（AC1）。
        - 拡張を承認し、`run_id` 発行とアプリ登録を確認（AC2）。
        - Windows 11 実機で `soda-desktop-webview.exe --url http://127.0.0.1:<port>` を隔離 `WEBVIEW2_USER_DATA_FOLDER` + 観測用 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<cdp_port>` で起動（本番バイナリの `with_devtools(false)` 等は一切変更しない）。Win32 タイトル `"操舵室 WebView"` を確認し、`win_cdp_extension_driver.mjs --mode=operate` でログイン・タブ表示・`"SDK app count 0"` → `"増やす"` → `"SDK app count 1"`（`pageErrors == 0`）を確認（AC2）。
        - Win32 `WM_CLOSE`（`CloseMainWindow()`）で `soda-desktop-webview.exe` が終了コード 0 で終了すること、およびサーバー側 PTY `run_id` と拡張 `run_id` が継続していることを確認（AC3）。
        - 同一 `WEBVIEW2_USER_DATA_FOLDER` で `soda-desktop-webview.exe` を再起動し、`--mode=relogin-and-disable` で再ログイン（インプライベート境界）と永続状態 `"SDK app count 1"` を確認した上で、拡張を無効化（AC3/AC4）。
        - 無効化後に API 上の `run_id` が `None` になること、開いている WebView2 UI から `"増やす"` ボタンが消滅すること、および無効化前の旧 `run_id` に対する `POST /api/v1/displays/action` が HTTP 404 または 409 で拒否されることを確認（AC4）。
        - 最終 `WM_CLOSE`（exit 0）後もサーバーおよび PTY が継続していることを確認（AC4）。
3. **`docs/desktop-assistant.md`**:
   - Windows 11 WebView2（`soda-desktop-webview.exe`）の記述へ、Rust 拡張および Node.js JS 拡張の専用窓ライフサイクル（承認・UI 操作・再ログイン状態維持・無効化/旧 run 拒否・通常終了）と実機検証コマンド（`python3 scripts/smoke_windows_extension_webview.py`）を追記し、未対象範囲（`T7.14.conversation`/`T7.14.notification`/`T7.14.macos`）を明確化する（AC5）。
4. **台帳同期（AC5）**:
   - `docs/migration/progress.json`（`T7.14.windows` のみ `accepted`）、`docs/migration/progress.md`、`.aidev/works/20261115-native-sodashitsu/tasks.md`。

## 2. 検証計画
- 実機 Windows 11 スモーク: `python3 scripts/smoke_windows_extension_webview.py`（Rust 拡張 + Node.js 拡張の両方を連続検証）
- 標準スモーク一式: `./scripts/aidev smoke`（17/17）
- 台帳・厳格検証: `python3 scripts/migration-progress.py --check --previous <prev>`、`./scripts/aidev verify --strict`
