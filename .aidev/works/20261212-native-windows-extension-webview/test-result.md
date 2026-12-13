# 検証結果: Windowsの専用窓で拡張を使う（T7.14.windows）

## 対象
- ブランチ: `feature/native-windows-extension-webview`
- 検証時 T1 コミット: `87052e63`（製品 Rust ソース変更なし）
- 対象バイナリー / サンプル SHA-256:
  - `target/release/soda`: `7deb3f2a9a47cd154c588b35d998f15cfd5becfde0d80289247b9c1b3a2c9536`
  - `soda-desktop-webview.exe`（PE `MZ`）: `5ed80c924ac7ac109e119dab85e090ca1542a2189187a1750c172a2f8fea4b3a`
  - `target/release/examples/app`（Rust 拡張）: `0a041677b5ba8ab647b1f2a3901696f2c447f3999c1fe8899312b6f8415ad604`
  - `packages/extension-sdk/examples/app.mjs`（Node.js JS 拡張）: `352bd7823eb92d655f50cfa36cc47a468b3bcc9816618a7b7b255421c52fd44b`

## 1. Windows 11 実機 WebView2 拡張ライフサイクル検証（AC1〜AC4）
- コマンド: `python3 scripts/smoke_windows_extension_webview.py`
- 終了コード: `0`（所要 19s、`status: "PASS"`）
- 確認内容:
  - **AC1（未認証境界・承認前未起動）**:
    - 未認証 `GET /api/v1/extensions` = HTTP `401`、未認証 `POST /api/v1/extensions/reload` = HTTP `401`。
    - Rust 拡張・Node.js JS 拡張ともに承認前は `decision == "pending"` かつ `run_id == None`。
  - **AC2（承認・Windows 11 WebView2 表示・実ポインター操作）**:
    - 承認後に両拡張で `run_id` 発行（Rust: `ff6a4982-1b97-4186-ae0f-66d5ffefe2ce`, Node.js: `f5261863-7ac7-46c1-b0e3-005771c4e18c`）。
    - Windows 11 実機で起動した `soda-desktop-webview.exe`（Win32 タイトル `"操舵室 WebView"`）にログインし、拡張アプリタブを開いてサンドボックス iframe（OOPIF）内の `"SDK app count 0"` と `"増やす"` を観測。
    - 実ポインター操作（CDP `Input.dispatchMouseEvent`、`ev.isTrusted === true`）で `"増やす"` を押下し、`POST /api/v1/displays/action`（HTTP `202`）経由で `"SDK app count 1"` へ更新（`pageErrors: []`）。
  - **AC3（通常終了・PTY/拡張継続・再起動後の状態維持）**:
    - Win32 `WM_CLOSE` で終了コード `0`、サーバー側 PTY および拡張 `run_id` が継続。
    - 同一 `WEBVIEW2_USER_DATA_FOLDER` での再起動時にログイン画面を要求（インプライベート境界維持）、再ログイン後に永続状態 `"SDK app count 1"` を確認。
  - **AC4（無効化失効・旧 run 操作拒否・最終終了後継続）**:
    - 拡張無効化後に API の `disabled_by_user == true`・`run_id == None`、開いている WebView2 UI から `"増やす"` ボタンが消滅（`pageErrors: []`）。
    - 無効化前の旧 run に対する `POST /api/v1/displays/action`（新規 `operation_id`）が HTTP `404` で拒否（Rust・Node.js 両方）。
    - 最終 `WM_CLOSE`（終了コード `0`）後もサーバーおよび PTY が継続。

## 2. 標準スモーク・台帳整合・厳格検証（AC5）
- `python3 scripts/migration-progress.py --check --previous <prev>`: exit `0`（`OK: 受入重み 59.44/67 (88.7%）、完全受入 47/67 (70.1%)。段階: 受入済み 172/225 件`、`59.27/67 (88.5%) → 59.44/67 (88.7%)`、`T7.14.windows` のみ追加受入）
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke`: exit `0`（`smoke: pass (exit 0, 17 本)`、4m32s）
- `./scripts/aidev verify --strict`: 独立最終レビュー通過・承認後に確認済み（exit `0`）
