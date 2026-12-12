# 仕様策定: WSL2 + WSLg 環境での画像・ファイル・クリップボード・IME・選択の正式受入（T13.01.more-linux）

## 1. 方針と既存実装の再利用
- 製品コード（`crates/server`, `crates/tui`, `crates/desktop-assistant`, `web/adopted`）の変更は前提としない（実機検証で WSL 固有不具合が発覚した場合のみ最小修正する）。
- 固定 release バイナリー `target/release/soda` および `target/release/soda-desktop-webview` を再利用する。
- ブラウザー E2E は `scripts/smoke_extra_image_protocols.mjs` の隔離 `soda` 起動・Playwright Chromium ログイン・`paneEl.screenshot()`＋`createImageBitmap` 実画素検査パターンを再利用し、WSL2 固有前提（実 `WSL_INTEROP`/`WSL_DISTRO_NAME` 確認）とファイル受け渡し・クリップボード画像・IME 確定入力・端末テキスト選択を組み合わせた `scripts/smoke_wsl_browser_media_files.mjs` を作成する。

## 2. 検証設計

### 2.1 WSL2 ブラウザー実機 E2E（`scripts/smoke_wsl_browser_media_files.mjs` / AC1）
- **前提・隔離**:
  - 実機 WSL2 証明として `process.env.WSL_INTEROP || process.env.WSL_DISTRO_NAME` の存在を確認する。
  - 作業一時ディレクトリ・`HOME`・`XDG_*`・`state` は `0o700`、環境変数から `SODA_*` を除去して隔離 `target/release/soda serve --state-dir <state> --listen 127.0.0.1:0` を起動する。
  - 待機はすべて条件待機（`waitFor` / `until`）とし、固定 sleep での合否判定は行わない。`pageerror` と旧レガシー参照は全工程で `0` を確認する。
- **検証手順**:
  1. **未認証拒否（HTTP 401）**: 隔離 `soda` へ未認証で `POST /api/v1/panes/<dummy-uuid>/clipboard-image` および `POST /api/v1/panes/<dummy-uuid>/dropped-file` を送信し、双方 HTTP `401` を確認する。
  2. **ログイン・実 PTY 準備**: Playwright Chromium で隔離 `soda` を開き、adopted Vue ログイン画面（`input[type="password"]` + `button[type="submit"]`）でログインし、初回モーダル（`"スキップ"`）があれば閉じる。実 PTY ペイン（`workspace_id`, `pane_id`, `run_id`）の稼働を確認する。
  3. **インライン画像 3 方式の実画素描画**:
     - 実 PTY へ OSC 1337 iTerm2 PNG（赤 PNG）、Kitty `f=100` PNG（緑 PNG）、Sixel（`#0;2;0;0;100` 青）を順次出力し、都度 `paneEl.screenshot()` をページ内 `createImageBitmap(new Blob(...))` でデコードしてそれぞれの非背景実画素（赤・緑・青）が描画されていることを確認する。
  4. **ファイル受け渡し（単一・複数）**:
     - フォーカス済み端末ペイン（`.terminal-pane`）へ、`wsl-single.txt`（単一 1 件）および `wsl-multi-1.txt`・`wsl-multi-2.txt`（複数 2 件）を `DataTransfer` へ格納した `DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer })` を発火し、`TerminalPane.vue` `@drop`→`useTerminalSurface` `onDrop`→`NativeFileInput.dropTransfer`→`POST /api/v1/panes/{id}/dropped-file` 経路を実行する。
     - 隔離 `state/dropped-files/` 配下にファイルが保存され、実 PTY 入力（`cat >` による捕捉ファイル）へ順序通り引用された保存先パスが貼り付けられることを確認する。
  5. **クリップボード PNG 画像貼り付け**:
     - `.xterm-helper-textarea` をフォーカス（`document.activeElement === textarea`）した状態で、PNG `File` を含む `DataTransfer` 付き `ClipboardEvent('paste', { bubbles: true, cancelable: true, clipboardData })` を発火させ、adopted Vue の `TerminalRegistry`（capture リスナー）→`NativeImageInput`→`POST /api/v1/panes/{id}/clipboard-image` 経路で隔離 `state/clipboard-images/` へ PNG が保存され、保存先パスが実 PTY へ届くことを確認する。
  6. **IME 確定入力＋テキスト選択との組合せ**:
     - 同一ペインの `.xterm-helper-textarea` へ `compositionstart`→`compositionupdate`→`compositionend`（`data: "日本語入力"`）を発火し、実 PTY（捕捉ファイル）へ UTF-8 文字列 `"日本語入力"` が届くことを確認する。
     - 実 PTY へ識別行（例: `WSL_SELECT_TARGET_12345`）を出力し、端末ペイン上でマウスドラッグによるテキスト選択を行い、選択テキスト（`document.execCommand('copy')` または xterm 選択／`window.getSelection()`・選択コピー経由）が非空であることを確認する。
     - 最後に実 PTY へ通常コマンドを実行して継続動作すること、および `pageErrors === 0`・レガシー参照 `0` を確認する。

### 2.2 WSLg WebView ＆ WSL2 端末（TUI）確認（AC2）
- **WSLg WebView**: `PATH="$PWD/.git/aidev-notification-fixtures/gui/usr/bin:$PATH" xvfb-run -a -s "-screen 0 1280x900x24" dbus-run-session -- python3 scripts/smoke_wsl_desktop_webview.py` を固定 release バイナリーで実行し、実 `WSL_INTEROP`/`WSL_DISTRO_NAME` 下の `soda-desktop-webview`（`GDK_BACKEND=x11`）で `xclip` PNG→`"画像を貼り付け"`→`POST /api/v1/panes/{id}/clipboard-image`→実 PTY 到達および `"閉じる"` exit `0`・WebKit 子プロセス全回収を確認する。
- **WSL2 端末（TUI）**: `cargo test --release --locked -p sodashitsu-tui clipboard`、`cargo test --release --locked -p sodashitsu-tui graphics`、および `cargo test --release --locked -p sodashitsu-tui image` を実行し（各フィルタで 1 件以上実行・全通過を確認）、WSL2 上の TUI クリップボード・インライン画像処理の通過を確認する。

### 2.3 ドキュメント・スモーク・台帳更新（AC3・AC4・AC5）
- `docs/web.md`: WSL2 + WSLg 環境でのブラウザー・WebView（`GDK_BACKEND=x11`）・端末におけるインライン画像・ファイル受け渡し・クリップボード画像・IME 確定入力・テキスト選択の提供範囲、既検証 Linux X11 環境との区別、および非対応／除外境界（WSLg ネイティブ Wayland `GDK_BACKEND=wayland`、未検証ディストリビューション、外部 IME 実デーモン変換、WSLg WebView 内 OS ファイルピッカー／外部端末エミュレーター実画素）を追記する。
- `./scripts/aidev smoke`（17/17 本）を実行して退行なしを確認する。
- `docs/migration/progress.json`（`T13.01.more-linux` のみ `accepted`、`note`・重み・残余 `T13.01.windows`/`T13.01.macos` は不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させる。

## AC 対応
- AC1: `scripts/smoke_wsl_browser_media_files.mjs` による実機 WSL2 Chromium E2E（未認証 401・インライン画像 3 方式実画素・単一/複数ファイルアップロード＆PTY 引用パス・クリップボード PNG 貼り付け＆PTY 到達・IME 日本語確定＆PTY 到達・テキスト選択非空取得・pageErrors=0・レガシー参照 0・実 PTY 継続）
- AC2: WSLg WebView（`scripts/smoke_wsl_desktop_webview.py`）の `xclip` PNG 貼り付け＋通常閉鎖実機確認および `sodashitsu-tui` クリップボード／インライン画像単体試験通過
- AC3: `docs/web.md` への WSL2 + WSLg 提供範囲・既検証 Linux X11 環境との区別・非対応／除外境界の追記
- AC4: `./scripts/aidev smoke`（17/17 本）全通過
- AC5: `docs/migration/progress.{json,md}`・親 `tasks.md` 同期と `python3 scripts/migration-progress.py --check --previous` 通過
