# 要件定義: Windows 実機ブラウザー（Chrome / Edge）での画像表示・ファイル受け渡し・クリップボードの正式受入（T13.01.windows）

## 目的
`docs/migration/progress.json` の未受入段階 `T13.01.windows`（Windows で画像とファイルを扱う: 実機の画像表示、ファイル受け渡し、クリップボード）について、実機 Windows 11 ホスト上のネイティブブラウザー（`Google Chrome for Windows` `chrome.exe` および `Microsoft Edge for Windows` `msedge.exe`、`navigator.platform === "Win32"`）から、固定 release バイナリー `target/release/soda`（隔離状態 `0700`・`umask 077`・`SODA_*` 除去）の採用済み Vue へ接続し、未認証 `401` 拒否、インライン画像 3 方式（OSC 1337 iTerm2 PNG / Kitty `f=100` PNG / Sixel）の実画素描画、単一・複数ファイルドロップ（`POST /api/v1/panes/{id}/dropped-file`→`state/dropped-files/` 保存＆実 PTY 順序付き引用パス貼り付け）、クリップボード PNG 画像貼り付け（`POST /api/v1/panes/{id}/clipboard-image`→`state/clipboard-images/` 保存＆実 PTY パス到達）、および Edge 実機でのログイン・画像実画素描画・実 PTY 継続を検証し、`docs/web.md` へ Windows ブラウザー提供範囲と非対応／除外境界を明記して正式受入する。

## スコープ
- 対象:
  1. **Windows 実機ブラウザー E2E スクリプト `scripts/smoke_windows_browser_media_files.mjs`（および Windows `node.exe` 側 CDP ドライバー `scripts/win_cdp_media_driver.mjs`）の作成・実行**:
     - **Windows 実機証明**: Windows ネイティブ `node.exe`（`process.platform === "win32"`）から Windows ネイティブ `chrome.exe` および `msedge.exe` を隔離プロファイル（`--user-data-dir`、`--no-first-run`）＋ローカル CDP（`127.0.0.1:<ephemeral-port>`）で起動し、ページ内で `navigator.platform === "Win32"`（および Chrome / Edge それぞれの `User-Agent`）を確認する。
     - **未認証拒否（HTTP 401）**: 隔離 `soda` へ未認証で `POST /api/v1/panes/<id>/clipboard-image` および `POST /api/v1/panes/<id>/dropped-file` を送信し、双方 HTTP `401` を確認する。
     - **Windows Chrome（`chrome.exe`）での全機能検証**:
       - 採用済み Vue ログイン→初回モーダル `"スキップ"` 閉鎖→実 PTY 稼働確認。
       - インライン画像 3 方式（OSC 1337 PNG 赤 / Kitty `f=100` PNG 緑 / Sixel 青）を実 PTY から出力し、CDP `Page.captureScreenshot`＋ページ内 `createImageBitmap` によりそれぞれの非背景実画素描画を確認する。
       - `.terminal-pane` への単一および複数（2 件）ファイルドロップ（`DragEvent('drop')`）により、`state/dropped-files/` へ保存され、順序通り引用された保存先パスが実 PTY へ貼り付けられることを確認する。
       - フォーカス済み `.xterm-helper-textarea` へのクリップボード PNG 画像貼り付け（`ClipboardEvent('paste')`）により、`state/clipboard-images/` へ保存され、保存先パスが実 PTY へ届くことを確認する。
       - `pageErrors === 0`・レガシー参照 `0`・最終コマンドによる実 PTY 継続を確認する。
     - **Windows Edge（`msedge.exe`）での実機確認**:
       - `User-Agent` に `Edg/` を含み `navigator.platform === "Win32"` であることを確認し、採用済み Vue ログイン→インライン画像（OSC 1337 PNG 赤）の実画素描画→`pageErrors === 0`・レガシー参照 `0`・実 PTY 継続を確認する。
  2. **文書・スモーク・台帳同期**:
     - `docs/web.md` に Windows 実機ブラウザー（Chrome / Edge）での画像表示（OSC 1337 / Kitty / Sixel）・ファイルドロップ・クリップボード PNG 貼り付けの提供範囲、および非対応／除外境界（Windows ネイティブ `.exe` サーバー／WebView2／ネイティブ Windows TUI は別段階 `T9.01.windows`・`T10.02.windows` 等で扱う旨）を追記する。
     - `./scripts/aidev smoke`（17/17 本）が全通過することを確認する。
     - `docs/migration/progress.json`（`T13.01.windows` のみ `accepted`、`T13.01.macos` およびベースライン定義は不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させる。
- 非対象（残差・非対応境界として明記）:
  - 本 work は Windows 実機ブラウザー（Chrome / Edge）からローカル `soda`（WSL2 `127.0.0.1` 転送経由）へ接続する Web 利用経路を対象とする。
  - 非対応／除外境界: Windows ネイティブ `.exe` 版 `soda` / `soda-desktop-webview`（WebView2） / Windows ネイティブ TUI（`T9.01.windows`・`T10.02.windows` 等）、`T13.04.windows`（Windows ブラウザーでの IME・アクセシビリティ・CLI 画面連携、次 work で実施）、`T13.01.macos`（対象外: 実機なし）。
  - Node 初回移行・旧互換コードは持ち込まない。製品コードの変更は Windows ブラウザー固有不具合が発覚した場合のみ最小修正とする。

## 受け入れ基準
- [x] AC1: 実機 Windows 11 ホストの `node.exe`（`win32`）＋`chrome.exe`・`msedge.exe`（`navigator.platform === "Win32"`）上で `node scripts/smoke_windows_browser_media_files.mjs` が成功し、未認証 `401`（`clipboard-image`/`dropped-file`）、Windows Chrome での採用済み Vue ログイン・インライン画像 3 方式（OSC 1337 / Kitty `f=100` / Sixel）実画素描画・単一/複数ファイルドロップ（`state/dropped-files/` 保存＆実 PTY 順序付き引用パス）・クリップボード PNG 貼り付け（`state/clipboard-images/` 保存＆実 PTY 到達）、Windows Edge（`Edg/`）でのログイン・画像実画素描画・実 PTY 継続、および双方での `pageErrors === 0`・レガシー参照 `0` をすべて確認できる（条件待機のみ）。
- [x] AC2: `docs/web.md` に Windows 実機ブラウザー（Chrome / Edge）での画像・ファイル・クリップボード提供範囲および非対応／除外境界を明記する。
- [x] AC3: `./scripts/aidev smoke`（17/17 本）が全通過する。
- [x] AC4: `docs/migration/progress.json`（`T13.01.windows` のみ `accepted`、残余 `T13.01.macos` とベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過する。
