# 仕様策定: Windows 実機ブラウザー（Chrome / Edge）での IME・支援機能・既存 CLI 画面連携の正式受入（T13.04.windows）

## 1. 方針と既存実装の再利用
- 製品コード（`crates/server`, `crates/cli`, `web/adopted`）の変更は前提としない（Windows 実機ブラウザー検証で固有不具合が発覚した場合のみ最小修正する）。固定 release バイナリー `target/release/soda` および `target/release/sodactl` を再利用する。
- `T13.01.windows` で確立した二層構成（WSL2 側オーケストレーター＋Windows ネイティブ `node.exe` 外部依存ゼロ CDP ドライバー）を再利用し、`scripts/smoke_windows_browser_integrations.mjs` と `scripts/win_cdp_integrations_driver.mjs` を作成する。

## 2. 検証設計

### 2.1 WSL2 側オーケストレーター（`scripts/smoke_windows_browser_integrations.mjs` / AC1）
1. **前提・隔離**:
   - 固定バイナリー（`target/release/soda`, `target/release/sodactl`）および Windows 実機バイナリー（`/mnt/c/Program Files/nodejs/node.exe`, `chrome.exe`, `msedge.exe`）の実在を確認する。
   - `process.umask(0o077)`、一時ルート・`HOME`・`XDG_*`・`soda-state`・`work` を `0o700` で作成し、`SODA_*` を除去して `target/release/soda serve --state-dir <state> --listen 127.0.0.1:0` を起動する。
2. **未認証拒否（HTTP 401）**:
   - 未認証で `POST /api/v1/workspaces` を送信し、HTTP `401` を確認する。
3. **実 PTY・制御 HTTP サーバー**:
   - `POST /api/v1/login` → `POST /api/v1/workspaces`（`cwd: WORK_DIR, shell: '/bin/bash'`）→ `GET /api/v1/panes/{id}/status`（`run_id` 取得）→ WS `/api/v1/ws`（`pane_input` 送信用）を確立し、`pty-ready.txt` で実 PTY 稼働を確認する。
   - per-run 共有シークレットヘッダ（`X-Soda-Win-Secret`）認証付きのローカル制御 HTTP サーバー（`127.0.0.1:0`）を起動し、以下の制御アクションを提供する:
     - `/start-capture`: 実 PTY で `cat > '<WORK_DIR>/<name>'` を開始。
     - `/wait-ime`: 捕捉ファイルに期待 UTF-8 文字列（Chrome: `"日本語連携確認"`, Edge: `"エッジ日本語"`）が届くまで条件待機（`\n` フラッシュ後 `\x03\n`）。
     - `/start-ask`: `ask-spec.json`（`title: "Windows CLI統合テスト質問"`, `summary` テキスト設問 + `choice` 単一選択 `adopt`「採用する」/ `skip`「見送る」）とラッパースクリプトを `WORK_DIR` に生成し、実 PTY 内で `sodactl ask --timeout 15000 < ask-spec.json > ask-out.json` をバックグラウンド起動する（実 PTY には `SODA_URL`・`SODA_TOKEN`・`SODA_WORKSPACE_ID`・`SODA_PANE_ID` がサーバーにより注入済み）。
     - `/wait-ask`: `ask-done.code` の出現を条件待機し、exit code `0` および `ask-out.json` の `status === "answered"`, `answers.summary === "Windows統合OK"`, `answers.choice === "adopt"` を検証する。
     - `/display-set`: 実 PTY 内で `sodactl display set smoke-panel --kind panel --format markdown --title 'Smoke Panel' --text 'Windows CLI Display Body'` を実行し、exit `0` を条件待機確認する。
     - `/display-close`: 実 PTY 内で `sodactl display close smoke-panel` を実行し、exit `0` を条件待機確認する。
     - `/verify-final-pty`: 呼び出しごとの一意マーカーファイル作成コマンドを実 PTY へ送り、ファイル生成を条件待機確認する。
4. **Windows `node.exe` 起動**:
   - `stdio: ['ignore', 'pipe', 'pipe']`（標準入力クローズ）で `scripts/win_cdp_integrations_driver.mjs` を実行し、JSON サマリーを検証後、制御サーバー・WS・`soda`・一時ディレクトリを確実に回収する。

### 2.2 Windows 側 CDP ドライバー（`scripts/win_cdp_integrations_driver.mjs` / AC1）
- `assert.equal(process.platform, 'win32')` を確認する。
- Chrome (`chrome.exe`) と Edge (`msedge.exe`) それぞれを `--headless=new --enable-unsafe-swiftshader --no-first-run --no-default-browser-check --window-size=1280,860 --user-data-dir=<temp> --remote-debugging-port=<port> about:blank` で起動し、`Page.enable`, `Runtime.enable`, `Network.enable`, `DOM.enable` を有効化して `pageErrors`（`Runtime.exceptionThrown`）と `legacyCount`（`/legacy`・`legacy-` および旧未バージョン API `/api/login`・`/api/session`・`/api/login-settings`・`/api/workspaces`・`/ws` への参照）を監視する。
- ログイン後、`navigator.platform === 'Win32'` および UA（Chrome: `Chrome/` かつ非 `Edg/`、Edge: `Edg/`）を検証し、可視 `"スキップ"` モーダルを閉じて `.terminal-pane textarea.xterm-helper-textarea` を条件待機する。
- **Chrome ケース**:
  1. **IME 日本語確定**: `/start-capture` → フォーカス済み `.xterm-helper-textarea` へ CDP `Input.imeSetComposition`＋`Input.insertText`（`"日本語連携確認"`、ブラウザー側の信頼済み DOM Composition イベントを発火）を実行 → `/wait-ime` で実 PTY 到達を確認。
  2. **支援機能（ARIA・キーボード `Escape` フォーカス復帰・ブラウザー入力継続）**:
     - 主要 ARIA 要素（`[aria-label="画面の切り替え"]`・`[aria-label="通知の一覧"]`・`button[data-sidebar-act="menu"]` 等）の存在を確認する。
     - `button[data-sidebar-act="menu"]`（「メニュー」ボタン）をクリックしてメニューを開き、CDP `Input.dispatchKeyEvent`（`keyDown`/`keyUp`, `key: "Escape"`, `code: "Escape"`, `windowsVirtualKeyCode: 27`）を送信してメニューを閉じる。採用済み Vue の `ContextMenu.vue` の `returnFocusTo` 契約に従い、`document.activeElement` が有効な復帰先（`.xterm` 内要素または `button.sidebar-footer-menu`）へ必須で復帰していることを検証した上で、端末（`.xterm-helper-textarea`）へフォーカスを戻し、ブラウザー側キーボード入力（CDP `Input.insertText`＋`Enter`）で実 PTY へマーカーファイル（`win-chrome-kbd-ok.txt`）を作成できることを確認する。
  3. **`sodactl ask` CLI↔画面連携**:
     - `/start-ask` を呼び出し、Windows Chrome 上で `dialog[open]` 配下の `<ask-form>` の open `shadowRoot` 内 `h1[data-ask-title]` に `"Windows CLI統合テスト質問"` が描画されることを条件待機する（生 CDP は Shadow DOM を自動貫通しないため `askForm.shadowRoot` を明示参照する）。
     - `<ask-form>` の `shadowRoot` 内でテキスト入力欄へ `"Windows統合OK"` を入力（`input` イベント発火）、`"採用する"` 選択肢をクリック、`button[data-ask-submit]` をクリックして送信する。
     - `dialog[open]` の非表示を条件待機し、`/wait-ask` で `sodactl ask` の exit `0`・回答 JSON 一致を確認する。
  4. **`sodactl display set` / `close` CLI↔画面連携**:
     - `/display-set` を呼び出し、`[data-display-grip][aria-label*="Smoke Panel"]` の表示を条件待機する。
     - `/display-close` を呼び出し、`[data-display-grip][aria-label*="Smoke Panel"]` の非表示を条件待機する。
  5. `/verify-final-pty`（一意マーカー `win-chrome-int-ok.txt`）および `pageErrors === 0`・`legacyCount === 0` を確認する。
- **Edge ケース**:
  1. ログイン後、`/start-capture` → フォーカス済み `.xterm-helper-textarea` へ CDP `Input.imeSetComposition`＋`Input.insertText`（`"エッジ日本語"`）を実行 → `/wait-ime` で実 PTY 到達を確認。
  2. `/verify-final-pty`（一意マーカー `win-edge-int-ok.txt`）および `pageErrors === 0`・`legacyCount === 0` を確認する。
- 終了時は `Browser.close`＋プロセス停止＋隔離 `--user-data-dir` 削除を必ず実行する。

### 2.3 ドキュメント・スモーク・台帳更新（AC2・AC3・AC4）
- `docs/web.md`: Windows 実機ブラウザー（Chrome / Edge）節へ、IME 確定入力（DOM Composition）・支援機能（ARIA・キーボード `Escape` フォーカス復帰）・既存 CLI（`sodactl ask` / `display set`・`close`）画面連携の提供範囲、および除外・非対応境界（Windows ネイティブ `.exe` 版 WebView2 `T10.02.windows`・Windows ネイティブ CLI/TUI `T9.01.windows`・Windows OS ネイティブ IME デーモン MS-IME 実変換・外部スクリーンリーダー NVDA/Narrator 音声実機確認・macOS `T13.04.macos`）を追記する。
- `./scripts/aidev smoke`（17/17 本）を実行して退行なしを確認する。
- `docs/migration/progress.json`（`T13.04.windows` のみ `accepted`、`note`・重み・残余 `T13.04.macos` は不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させる。

## AC 対応
- AC1: `scripts/smoke_windows_browser_integrations.mjs`＋`scripts/win_cdp_integrations_driver.mjs` による実機 Windows Chrome（IME・ARIA/Escape 復帰・`sodactl ask`・`sodactl display set`/`close`）・Windows Edge（ログイン・IME・PTY 継続）E2E（未認証 401・`Win32` 確認・条件待機のみ・`pageErrors===0`・レガシー参照 0）
- AC2: `docs/web.md` への Windows 実機ブラウザー（Chrome / Edge）IME・支援機能・`sodactl` 画面連携提供範囲および除外・非対応境界の追記
- AC3: `./scripts/aidev smoke`（17/17 本）全通過
- AC4: `docs/migration/progress.{json,md}`・親 `tasks.md` 同期と `python3 scripts/migration-progress.py --check --previous` 通過
