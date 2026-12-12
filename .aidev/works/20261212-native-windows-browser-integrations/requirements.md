# 要件定義: Windows 実機ブラウザー（Chrome / Edge）での IME・支援機能・既存 CLI 画面連携の正式受入（T13.04.windows）

## 目的
`docs/migration/progress.json` の未受入段階 `T13.04.windows`（Windows で対応ブラウザー・WebView の画面連携を使う: 実機の IME、支援機能と既存 CLI・画面連携）について、実機 Windows 11 ホスト上のネイティブブラウザー（`Google Chrome for Windows` `chrome.exe` および `Microsoft Edge for Windows` `msedge.exe`、`navigator.platform === "Win32"`）から、固定 release バイナリー `target/release/soda`・`target/release/sodactl`（隔離状態 `0700`・`umask 077`・`SODA_*` 除去）の採用済み Vue へ接続し、未認証 `401` 拒否、IME 確定入力（日本語 UTF-8）、支援機能（ARIA 属性・キーボード操作・`Escape` による端末フォーカス復帰）、および実 PTY 上の `sodactl ask` / `sodactl display set`・`close` による CLI↔Windows ブラウザー画面連携を実機検証し、`docs/web.md` へ提供範囲と除外境界を明記して正式受入する。

## スコープ
- 対象:
  1. **Windows 実機ブラウザー画面連携 E2E スクリプト `scripts/smoke_windows_browser_integrations.mjs`（および Windows `node.exe` 側 CDP ドライバー `scripts/win_cdp_integrations_driver.mjs`）の作成・実行**:
     - **Windows 実機証明**: Windows ネイティブ `node.exe`（`process.platform === "win32"`）から `chrome.exe` および `msedge.exe` を隔離プロファイル＋ローカル CDP（`127.0.0.1:<ephemeral-port>`）で起動し、ページ内で `navigator.platform === "Win32"` および Chrome / Edge の `User-Agent` を確認する。
     - **未認証拒否（HTTP 401）**: 隔離 `soda` へ未認証で `POST /api/v1/workspaces` を送信し、HTTP `401` を確認する。
     - **Windows Chrome（`chrome.exe`）での全機能検証**:
       - **IME 確定入力**: フォーカス済み `.xterm-helper-textarea` へ `compositionstart`/`compositionupdate`/`compositionend`（日本語 UTF-8 `"日本語連携確認"`）を発火し、実 PTY へ届くことを確認する。
       - **支援機能・キーボード操作・フォーカス復帰**: 採用済み Vue の主要 ARIA 要素（ナビゲーション／ボタン群）が存在し、メニューまたは設定モーダルを開いた後にキーボード `Escape` キー（CDP `Input.dispatchKeyEvent`）で閉じて端末（`.xterm-helper-textarea`）へフォーカス復帰し、実 PTY 入力が継続できることを確認する。
       - **既存 CLI ↔ 画面連携（`sodactl ask`）**: 実 PTY から固定 `target/release/sodactl ask --timeout 15000` を起動し、Windows Chrome 上で `dialog[open]`（`<ask-form>` Shadow DOM 内テキスト入力＋選択肢＋送信）を操作して回答を送信し、`sodactl ask` が exit `0`・期待 JSON（`status: "answered"`, 回答値一致）を出力してダイアログが閉じ、実 PTY が継続することを確認する。
       - **既存 CLI ↔ 画面連携（`sodactl display set` / `close`）**: 実 PTY から `sodactl display set` を実行して Windows Chrome 上に `[data-display-grip][aria-label*="Smoke Panel"]` が表示されることを確認し、`sodactl display close` で非表示になり、実 PTY が継続することを確認する。
       - `pageErrors === 0`・レガシー参照 `0` を確認する。
     - **Windows Edge（`msedge.exe`）での実機確認**:
       - `User-Agent` に `Edg/` を含み `navigator.platform === "Win32"` であることを確認し、採用済み Vue ログイン→IME 確定入力（日本語 UTF-8 `"エッジ日本語"`）の実 PTY 到達→`pageErrors === 0`・レガシー参照 `0`・実 PTY 継続を確認する。
  2. **文書・スモーク・台帳同期**:
     - `docs/web.md` に Windows 実機ブラウザー（Chrome / Edge）での IME 確定入力（DOM Composition）・支援機能（ARIA・キーボード `Escape` フォーカス復帰）・既存 CLI（`sodactl ask` / `display`）画面連携の提供範囲、および除外・非対応境界（Windows ネイティブ `.exe` 版 WebView2 `T10.02.windows`・Windows ネイティブ CLI/TUI `T9.01.windows`・Windows OS ネイティブ IME デーモン MS-IME 実変換・外部スクリーンリーダー NVDA/Narrator 音声実機確認・macOS `T13.04.macos`）を追記する。
     - `./scripts/aidev smoke`（17/17 本）が全通過することを確認する。
     - `docs/migration/progress.json`（`T13.04.windows` のみ `accepted`、`T13.04.macos` およびベースライン定義は不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させる。
- 非対象（残差・非対応境界として明記）:
  - 本 work は Windows 11 実機ブラウザー（Chrome / Edge）からローカル `soda`（採用済み Vue）へ接続する画面連携経路を対象とする。
  - 非対応／除外境界: Windows ネイティブ `.exe` 版 WebView2（`T10.02.windows`）、Windows ネイティブ CLI/TUI（`T9.01.windows` 等）、Windows OS ネイティブ IME デーモン（MS-IME）や外部スクリーンリーダー（NVDA/Narrator）の音声実機確認、`T13.04.macos`（対象外: 実機なし）。
  - Node 初回移行・旧互換コードは持ち込まない。製品コードの変更は Windows ブラウザー固有不具合が発覚した場合のみ最小修正とする。

## 受け入れ基準
- [x] AC1: 実機 Windows 11 ホストの `node.exe`（`win32`）＋`chrome.exe`・`msedge.exe`（`navigator.platform === "Win32"`）上で `node scripts/smoke_windows_browser_integrations.mjs` が成功し、未認証 `401`（`POST /api/v1/workspaces`）、Windows Chrome での IME 日本語確定（`"日本語連携確認"`）実 PTY 到達・ARIA 要素＆キーボード `Escape` フォーカス復帰・`sodactl ask` 質問表示→回答→exit `0` JSON 一致・`sodactl display set`/`close` 表示＆非表示、Windows Edge（`Edg/`）でのログイン・IME 日本語確定（`"エッジ日本語"`）実 PTY 到達、および双方での `pageErrors === 0`・レガシー参照 `0`・実 PTY 継続をすべて確認できる（条件待機のみ）。
- [x] AC2: `docs/web.md` に Windows 実機ブラウザー（Chrome / Edge）での IME・支援機能・`sodactl` 画面連携の提供範囲および除外・非対応境界を明記する。
- [x] AC3: `./scripts/aidev smoke`（17/17 本）が全通過する。
- [x] AC4: `docs/migration/progress.json`（`T13.04.windows` のみ `accepted`、残余 `T13.04.macos` とベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過する。
