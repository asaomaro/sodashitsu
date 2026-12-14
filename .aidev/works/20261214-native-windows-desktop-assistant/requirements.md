# 要件定義: Windows でネイティブ表示と関連操作を使う（T10.01.windows）

## 目的
Windows 11（`x86_64-pc-windows-msvc`）上で、立ち絵（`portrait`）・待機通知（`notices`）・会話（`conversation`）・設定（`settings`）の 4 種のネイティブ Win32 ウィンドウ表示と関連操作（認証済みサーバー状態取得・設定の schema 1 厳格保存／読込・`WM_CLOSE` 正常終了）を提供するネイティブバイナリー `soda-desktop-assistant-win` を実装・検証する。Node.js 互換層や初回移行処理は追加しない。

## 対象範囲
- **クロスプラットフォーム設定・CLI 解析コア (`crates/desktop-assistant/src/windows_assistant.rs`)**:
  - 4 サブコマンド:
    - `portrait [--character ID] [--always-on-top]`: 立ち絵ネイティブ窓（タイトル `"操舵室の立ち絵"`、`--always-on-top` 時は `WS_EX_TOPMOST`）。
    - `notices --url <LOOPBACK_URL> --workspace <UUID>`: `SODA_SESSION` で認証し、`GET /api/v1/extension-notices` で拡張通知を取得して待機通知ネイティブ窓（タイトル `"操舵室の待機通知"`）を表示。
    - `conversation --url <LOOPBACK_URL> --workspace <UUID> --pane <UUID> --run <UUID>`: `SODA_SESSION` で認証し、`GET /api/v1/panes/{pane}/status` で対象ペイン状態と `run_id` を照合して会話ネイティブ窓（タイトル `"操舵室の会話"`）を表示。
    - `settings [--config <PATH>] [--theme system|light|dark] [--window-layer normal|always_on_top] [--tray-enabled true|false] [--save]`: schema 1 設定 JSON（`#[serde(deny_unknown_fields)]`、未知バージョン・未知フィールド・不正値は fail-closed で exit `1`・元ファイル不変）を読み書きし、`--save` 時は一時ファイル＋置換で保存して完了 JSON を出力、`--save` 省略時は設定ネイティブ窓（タイトル `"操舵室の設定"`）を表示。
  - 終了コード境界: `0` 正常終了（`--help`・`WM_CLOSE`・`settings --save`）、`2` 不正引数・非ループバック URL・不正 UUID・未設定/不正 `SODA_SESSION`、`3` 認証拒否（HTTP 401/403）、`1` 通信失敗・対象 `run_id` 不一致・不正設定ファイル・非 Windows での窓表示要求。
- **Windows 11 Win32 ネイティブウィンドウバイナリー (`crates/desktop-assistant/src/windows_assistant_main.rs`, `soda-desktop-assistant-win`)**:
  - `CreateWindowExW` / `ShowWindow` / `UpdateWindow` / `WM_PAINT`（GDI テキスト描画）/ `WM_CLOSE`（`PostQuitMessage(0)` → exit `0`）による純 Win32 ネイティブ窓。

## 非対象範囲（明示）
- macOS（`T10.01.macos` は別範囲）。
- ブラウザ WebView 表示（`T10.02.windows` は完了済み別範囲）。
- Windows タスクトレイ常駐アイコンの実シェル通知領域統合（設定値 `tray_enabled` の永続化・表示までを対象とし、常駐トレイアイコン本体は別範囲）。

## 受け入れ基準（AC）
- [ ] AC1: `crates/desktop-assistant/src/windows_assistant.rs` と `crates/desktop-assistant/src/windows_assistant_main.rs`（`soda-desktop-assistant-win`）が Linux / Windows MSVC 双方でビルド・単体テストを通過し、4 サブコマンドの引数検証・schema 1 設定の fail-closed 保存/読込・終了コード `0/1/2/3`・Win32 窓ライフサイクルを満たすこと。
- [ ] AC2: `scripts/smoke_windows_desktop_assistant.py` が Windows 11 実機 `soda-desktop-assistant-win.exe`（PE `MZ`・SHA-256 記録）と隔離 `soda serve`＋実 bash PTY を用い、(1) `--help` exit `0`・不正引数/非ループバック/未設定 `SODA_SESSION` exit `2`・無効 43 文字 `SODA_SESSION` での `notices`/`conversation` exit `3`、(2) `settings --save` の schema 1 永続化・再読込・未知 schema 2 での fail-closed 拒否（exit `1`・元ファイル SHA-256 不変）、(3) 4 種の全実 Win32 窓（`"操舵室の立ち絵"`, `"操舵室の待機通知"`, `"操舵室の会話"`, `"操舵室の設定"`）の可視表示観測と `WM_CLOSE` 正常終了（exit `0`）、および (4) サーバーと実 PTY の同一 `run_id` 継続を確認すること。
- [ ] AC3: `docs/desktop-assistant.md`・`docs/windows-release.md` を更新し、`docs/migration/progress.json` の `T10.01.windows`（`1/11`）のみを `accepted` に同期、`migration-progress.py --check --previous`・`aidev smoke`（17/17）・独立最終レビュー（`FINDINGS: 0`）・`aidev verify --strict` を通過すること。
