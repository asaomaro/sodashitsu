# テスト結果: Windowsの通常・専用WebView（T10.02.windows）

## 対象・成果物識別
- **対象ブランチ / ベース HEAD**: `feature/native-windows-desktop-webview`（`main` @ `3124310f` 起点）
- **Linux 固定 `soda` SHA-256**: `7deb3f2a9a47cd154c588b35d998f15cfd5becfde0d80289247b9c1b3a2c9536`
- **Windows MSVC `soda-desktop-webview.exe` SHA-256**: `5ed80c924ac7ac109e119dab85e090ca1542a2189187a1750c172a2f8fea4b3a`（PE `MZ` 確認済み、Rust 1.100.0 `x86_64-pc-windows-msvc` / Microsoft Edge WebView2 Runtime 158.0.4370.61）

## 実行結果一覧

| 項目 | コマンド | exit | 結果 |
| --- | --- | ---: | --- |
| 書式検査（対象クレート） | `cargo fmt -p sodashitsu-desktop-assistant -- --check` | 0 | PASS |
| Linux 単体テスト（回帰） | `cargo test --release --locked -p sodashitsu-desktop-assistant --features native-webview --bin soda-desktop-webview` | 0 | PASS（4 passed / 0 failed） |
| Windows MSVC 単体テスト | `cargo test --release --locked --manifest-path \\wsl.localhost\Ubuntu\workspaces\sodashitsu-rust\Cargo.toml --target-dir %TEMP%\soda-win-target -p sodashitsu-desktop-assistant --features native-webview --bin soda-desktop-webview` | 0 | PASS（3 passed / 0 failed） |
| Windows MSVC リリースビルド | `cargo build --release --locked --manifest-path \\wsl.localhost\Ubuntu\workspaces\sodashitsu-rust\Cargo.toml --target-dir %TEMP%\soda-win-target -p sodashitsu-desktop-assistant --features native-webview --bin soda-desktop-webview` | 0 | PASS |
| Windows 11 実機 WebView2 スモーク | `python3 scripts/smoke_windows_desktop_webview.py` | 0 | PASS（11s） |
| 標準スモーク一式 | `./scripts/aidev smoke` | 0 | PASS（17/17） |

## Windows 11 実機 WebView2 スモーク詳細（AC1〜AC4）
- **AC1（CLI 境界）**:
  - `--help`: exit `0`（`Usage: soda-desktop-webview`）
  - 非ループバック URL（`http://example.invalid:3000`）・不完全指定（`--workspace` のみ）・非正規大文字 UUID: 全 3 件 exit `2`
- **AC2（通常 WebView・IME・画像・ナビゲーション/権限境界）**:
  - 未認証 HTTP API: `GET /api/v1/state` = `401`, `POST /api/v1/panes/{id}/clipboard-image` = `401`
  - Win32 実ウィンドウタイトル: `"操舵室 WebView"`
  - 日本語 IME（`Input.imeSetComposition` + `Input.insertText`）→ 実 PTY 出力 `WIN_WV_IME_日本語確認`: PASS
  - クリップボード PNG 貼り付け → `POST /api/v1/panes/{id}/clipboard-image` HTTP `201`、`state/clipboard-images/*.png` 保存（1 件）、実 PTY への画像パス配信: PASS
  - 端末内画像（OSC 1337 PNG）実描画: 赤ピクセル `840` px 確認（`pageErrors: []`）
  - 外部オリジン（`https://example.invalid/`）への遷移試行: `permits_navigation` によりブロックされ `http://127.0.0.1:<port>` 維持
- **AC3（専用エージェント端末 WebView と同じ run）**:
  - Win32 実ウィンドウタイトル: `"エージェント端末 WebView"`
  - 固定 URL `#soda-native-agent=<ws>&pane=<pane>&run=<run>` 確認
  - 通常窓で設定した環境変数 `WIN_WV_RUN_GUARD=alive_wv2` を専用窓の同一 run PTY から観測（`WIN_WV_AGENT_SAME_RUN:alive_wv2`）: PASS
  - 固定 URL 以外（ルート `/`）への遷移試行: `permits_navigation` によりブロックされ固定 URL 維持
- **AC4（ウィンドウ終了・PTY 継続・再起動時の資格非残存）**:
  - 通常窓・再起動窓・専用窓のすべてで Win32 `WM_CLOSE`（`CloseMainWindow()`）による正常終了（exit `0`）を確認
  - 同一 `WEBVIEW2_USER_DATA_FOLDER` での再起動時にログイン画面へ戻る（`requiresLogin: true`, `hasTerminal: false`、`with_incognito(true)` 境界）を確認
  - 通常窓・専用窓の終了後もサーバー側の対象 `run_id` が継続していることを確認（`ptyRunContinued: true`）
