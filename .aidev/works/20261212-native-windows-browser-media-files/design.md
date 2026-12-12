# 仕様策定: Windows 実機ブラウザー（Chrome / Edge）での画像表示・ファイル受け渡し・クリップボードの正式受入（T13.01.windows）

## 1. 方針と既存実装の再利用
- 製品コード（`crates/server`, `web/adopted`）の変更は前提としない（Windows 実機ブラウザー検証で固有不具合が発覚した場合のみ最小修正する）。固定 release バイナリー `target/release/soda` を再利用する。
- WSL2 側オーケストレーター `scripts/smoke_windows_browser_media_files.mjs` が隔離 `soda`（`umask 0o077`, `0o700`, `SODA_*` 除去）を起動・管理し、Windows ホスト側のネイティブ `node.exe`（`C:\Program Files\nodejs\node.exe`, `win32 x64 v24.19.0`）へ `scripts/win_cdp_media_driver.mjs` を渡して実行する二層構成とする。
- Windows `node.exe` は外部依存なし（標準 `fetch` + `WebSocket` のみ）で Windows ネイティブ `chrome.exe` / `msedge.exe` を隔離 `--user-data-dir`（`%TEMP%\soda-win-cdp-*`、終了時削除）＋`--remote-debugging-port=<ephemeral>` で起動し、Windows ローカル CDP（`127.0.0.1:<cdp-port>`）経由で WSL2 `soda`（`http://127.0.0.1:<soda-port>`）を実操作・実観測する。

## 2. 検証設計

### 2.1 WSL2 側オーケストレーター（`scripts/smoke_windows_browser_media_files.mjs` / AC1）
1. **前提・隔離**:
   - Windows 実機バイナリー（`/mnt/c/Program Files/nodejs/node.exe`, `/mnt/c/Program Files/Google/Chrome/Application/chrome.exe`, `/mnt/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe`）の実在を確認する。
   - `process.umask(0o077)`、一時ルート・`HOME`・`XDG_*`・`soda-state`・`work` を `0o700` で作成し、`SODA_*` を除去して `target/release/soda serve --state-dir <state> --listen 127.0.0.1:0` を起動する。
2. **未認証拒否（HTTP 401）**:
   - 未認証で `POST /api/v1/panes/<dummy-uuid>/clipboard-image` および `POST /api/v1/panes/<dummy-uuid>/dropped-file` を送信し、双方 HTTP `401` を確認する。
3. **実 PTY・WS 制御チャネル**:
   - `POST /api/v1/login` → `POST /api/v1/workspaces`（`cwd: WORK_DIR, shell: '/bin/bash'`）→ `GET /api/v1/panes/{id}/status`（`run_id` 取得）→ WS `/api/v1/ws`（`pane_input` 送信用）を確立する。
   - Windows `node.exe` へ `win_cdp_media_driver.mjs` を標準入力クローズ（`stdio: ['ignore', 'pipe', 'pipe']`）で起動し、ローカルの JSON-line 制御プロトコルまたは協調ファイル／HTTP 引数で Chrome 全機能検証と Edge 実機検証を実行する（WSL2 側が PTY への画像シーケンス出力と `dropped-files`/`clipboard-images`/PTY 捕捉ファイル検証を担当し、Windows 側 CDP ドライバーが Windows Chrome/Edge の画面操作・CDP スクリーンショット画素検査・`pageErrors`/`legacyCount` 集計を担当する）。
   - 具体的には、WSL2 側に小さなローカル制御 HTTP サーバー（`127.0.0.1:0`、ランダム 1 回使い切り共有シークレットヘッダ認証付き）を立てて Windows 側ドライバーからステップ要求（`emit-osc1337`, `emit-kitty`, `emit-sixel`, `start-capture`, `wait-dropped`, `wait-clip`, `verify-final-pty`）を呼び出すことで、Windows↔WSL2 間のタイミング競合なし・固定 sleep なしの完全条件待機を実現する。

### 2.2 Windows 側 CDP ドライバー（`scripts/win_cdp_media_driver.mjs` / AC1）
- `assert.equal(process.platform, 'win32')` を確認する。
- Chrome (`chrome.exe`) と Edge (`msedge.exe`) それぞれに対し:
  1. 空き TCP ポートを確保し、`--headless=new --enable-unsafe-swiftshader --no-first-run --no-default-browser-check --window-size=1280,860 --user-data-dir=<temp> --remote-debugging-port=<port> about:blank` で起動する。
  2. `http://127.0.0.1:<port>/json/list` を条件待機してページターゲットの `webSocketDebuggerUrl` へ標準 `WebSocket` で接続する。
  3. `Page.enable`, `Runtime.enable`, `Network.enable`, `DOM.enable` を有効化し、`Runtime.exceptionThrown`（`pageErrors`）および `Network.requestWillBeSent`（`/legacy`・`legacy-` 参照）を監視する。
  4. `Page.navigate` で `soda` URL を開き、採用済み Vue ログイン（`input[type="password"]` へトークン設定＋`button[type="submit"]` クリック）と初回モーダル `"スキップ"` 閉鎖を行い、`.terminal-pane` と `textarea.xterm-helper-textarea` の出現を条件待機する。
  5. `navigator.platform === 'Win32'` および UA（Chrome は `Chrome/` かつ非 `Edg/`、Edge は `Edg/`）を検証する。
  6. **Chrome ケース**:
     - OSC 1337 赤 PNG → Kitty `f=100` 緑 PNG → Sixel 青 の各出力を WSL2 制御サーバーへ依頼し、CDP `Page.captureScreenshot`（`.terminal-pane` の `getBoundingClientRect()` クリップ）＋ページ内 `createImageBitmap(new Blob(...))` でそれぞれの非背景実画素（>= 30 px）を条件待機検証する。
     - 単一ファイル（`win-single.txt`）および複数 2 ファイル（`win-multi-1.txt`, `win-multi-2.txt`）を `.terminal-pane` への `DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer })` で送信し、WSL2 側で `state/dropped-files/` 保存および実 PTY への順序付き引用パス貼り付けを条件待機確認する。
     - フォーカス済み `.xterm-helper-textarea`（`document.activeElement === ta`）へ PNG `File` 付き `ClipboardEvent('paste', { bubbles: true, cancelable: true, clipboardData })` を発火し、WSL2 側で `state/clipboard-images/` 保存および実 PTY へのパス到達を条件待機確認する。
     - 最終コマンドによる実 PTY 継続と `pageErrors === 0`・`legacyCount === 0` を確認する。
  7. **Edge ケース**:
     - ログイン後、OSC 1337 赤 PNG の実画素描画（>= 30 px）、最終コマンドによる実 PTY 継続、および `pageErrors === 0`・`legacyCount === 0` を確認する。
  8. 終了時に `Browser.close`＋プロセス停止＋隔離 `--user-data-dir` 削除を必ず実行する。

### 2.3 ドキュメント・スモーク・台帳更新（AC2・AC3・AC4）
- `docs/web.md`: Windows 実機ブラウザー（Chrome / Edge）での画像表示（OSC 1337 / Kitty / Sixel）・単一/複数ファイルドロップ・クリップボード PNG 貼り付けの提供範囲、および非対応／除外境界（Windows ネイティブ `.exe` 版 `soda` / WebView2 / Windows ネイティブ TUI は別段階 `T9.01.windows`・`T10.02.windows` 等、Windows ブラウザー IME・アクセシビリティ・CLI 画面連携は `T13.04.windows`）を追記する。
- `./scripts/aidev smoke`（17/17 本）を実行して退行なしを確認する。
- `docs/migration/progress.json`（`T13.01.windows` のみ `accepted`、`note`・重み・残余 `T13.01.macos` は不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させる。

## AC 対応
- AC1: `scripts/smoke_windows_browser_media_files.mjs`＋`scripts/win_cdp_media_driver.mjs` による実機 Windows Chrome（全機能）・Windows Edge（ログイン・画像実画素・PTY 継続）E2E（未認証 401・`Win32` 確認・条件待機のみ・`pageErrors===0`・レガシー参照 0）
- AC2: `docs/web.md` への Windows 実機ブラウザー（Chrome / Edge）提供範囲・非対応／除外境界の追記
- AC3: `./scripts/aidev smoke`（17/17 本）全通過
- AC4: `docs/migration/progress.{json,md}`・親 `tasks.md` 同期と `python3 scripts/migration-progress.py --check --previous` 通過
