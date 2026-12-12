# 要件定義: WSL2 + WSLg 環境での画像・ファイル・クリップボード・IME・選択の正式受入（T13.01.more-linux）

## 目的
`docs/migration/progress.json` の未受入段階 `T13.01.more-linux`（Linux/WSL の追加環境で画像とファイルを扱う: ブラウザー・WebView・端末、IME・選択の組合せを提供範囲で確認）について、実機 WSL2 + WSLg 環境（`WSL_INTEROP`/`WSL_DISTRO_NAME`, `GDK_BACKEND=x11`, GTK 3.24.41 / WebKitGTK 2.52.6 / AT-SPI / `xclip` / Chromium）上で、固定 release バイナリー `target/release/soda`・`target/release/soda-desktop-webview` を用いて、以下の提供範囲を実機確認し、`docs/web.md` へ WSL2 + WSLg 提供範囲と非対応／除外境界を明記して正式受入する。
- **ブラウザー（実 Chromium on WSL2）**: インライン画像 3 方式（OSC 1337 PNG / Kitty `f=100` / Sixel）・ファイル受け渡し（単一・複数アップロードと引用パス貼り付け・`dropped-files` 隔離保存）・クリップボード PNG 画像貼り付け・IME 確定入力（日本語 UTF-8）・端末テキスト選択（選択成立と選択テキスト取得）の組合せ実機 E2E。
- **WSLg WebView（`soda-desktop-webview`, `GDK_BACKEND=x11`）**: adopted Vue 共通 UI 上での実 X11 ログイン・`xclip` PNG クリップボード貼り付け（`POST /api/v1/panes/{id}/clipboard-image`）の実 PTY 到達・通常閉鎖（exit `0`・WebKit 子プロセス回収）の実機確認。
- **WSL2 端末（実 PTY / `sodashitsu-tui`）**: 実 PTY でのインライン画像出力および `sodashitsu-tui` の画像・クリップボード単体試験。

## スコープ
- 対象:
  1. **WSL2 ブラウザー（実 Chromium）画像・ファイル・クリップボード・IME・選択 E2E スクリプト `scripts/smoke_wsl_browser_media_files.mjs` の作成・実行**（実 `WSL_INTEROP`/`WSL_DISTRO_NAME` 下、隔離 `state`/`HOME`/`XDG_*` `0700`、`SODA_*` 除去）:
     - **未認証拒否**: `POST /api/v1/panes/<id>/clipboard-image` および `POST /api/v1/panes/<id>/dropped-file` への未認証リクエストが HTTP `401` で拒否されること。
     - **インライン画像 3 方式（OSC 1337 PNG / Kitty `f=100` / Sixel）**: 実 PTY から出力した画像を adopted Vue の端末ペインへ描画し、要素スクリーンショット＋`createImageBitmap` で非背景実画素（赤／緑／青等）の描画を確認する。
     - **ファイル受け渡し（単一・複数）**: ブラウザー UI の端末ペイン（`.terminal-pane`）へのドラッグ＆ドロップ（単一および複数 2 件の `File` を含む `DragEvent('drop')`）により、`POST /api/v1/panes/<id>/dropped-file` 経由で隔離 `dropped-files` へ保存され、順序通り引用された保存先パスが実 PTY へ貼り付けられることを確認する。
     - **クリップボード画像貼り付け**: ブラウザーから PNG 画像を貼り付け（`ClipboardEvent` / 実 API 経由）、隔離 `clipboard-images` へ保存され、保存先パスが実 PTY へ届くことを確認する。
     - **IME 確定入力＋テキスト選択との組合せ**: 同一ペインで画像表示・ファイル貼り付け後に、IME 合成確定（`compositionstart`→`compositionupdate`→`compositionend` で日本語 `"日本語入力"`）を実行して実 PTY へ UTF-8 文字列が届くこと、および端末画面上のテキスト選択操作で非空の選択テキストが取得でき、その後もページエラー `0`・レガシー参照 `0`・実 PTY が継続動作することを確認する。
  2. **WSL2 + WSLg WebView（`soda-desktop-webview`）＆端末（TUI/PTY）画像・クリップボード組合せ確認**:
     - 既存の `scripts/smoke_wsl_desktop_webview.py`（実 `WSL_INTEROP`/`WSL_DISTRO_NAME` 下での `soda-desktop-webview` X11 ログイン・`xclip` PNG→`"画像を貼り付け"`→実 PTY 到達・`"閉じる"` exit `0`・WebKit 子プロセス回収）および実 PTY インライン画像プロトコル（`cargo test --release --locked -p sodashitsu-tui --lib` 等の既存 TUI 画像／クリップボード単体試験または実 PTY 検証）で WSL2 端末＋WSLg WebView の整合を確認する。
  3. **文書・スモーク・台帳同期**:
     - `docs/web.md` に WSL2 + WSLg 環境でのブラウザー・WebView（`GDK_BACKEND=x11`）・端末におけるインライン画像・ファイル受け渡し・クリップボード画像・IME 確定入力・選択の提供範囲（既検証の Linux X11 環境との区別、および WSLg ネイティブ Wayland `GDK_BACKEND=wayland`・他ディストリビューション／未検証端末の境界を含む）を追記する。
     - `./scripts/aidev smoke`（17/17 本）が全通過することを確認する。
     - `docs/migration/progress.json`（`T13.01.more-linux` のみ `accepted`、`T13.01.windows`/`T13.01.macos` およびベースライン定義は不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させる。
- 非対象（残差・非対応境界として明記）:
  - 既検証の Linux X11 環境（`T13.01.png`/`kitty`/`sixel`/`clipboard`/`file-transfer`/`file-links`/`tui-images`/`extra-protocols`）とは区別し、本 work は WSL2 + WSLg 追加環境での 3 経路・IME/選択組合せの提供範囲確認を対象とする。
  - 非対応／除外境界: WSLg ネイティブ Wayland（`GDK_BACKEND=wayland`）、未検証の Linux ディストリビューション、外部 IME デーモン（Fcitx5/IBus による実デーモン変換は既検証 Linux X11 範囲とし、WSL2 ブラウザーでは標準 DOM Composition イベントによる IME 確定入力まで）、WSLg WebView 内での OS ファイルピッカー／ネイティブ外部端末エミュレーター（Kitty/Xterm 実ウィンドウ画素）の自動検証、`T13.01.windows`（Windows 実機の画像表示・ファイル受け渡し・クリップボード）、`T13.01.macos`（対象外: 実機なし）。
  - Node 初回移行・旧互換コードは持ち込まない。製品コードの変更は WSL 固有不具合が発覚した場合のみ最小修正とする。

## 受け入れ基準
- [x] AC1: 実 `WSL_INTEROP`/`WSL_DISTRO_NAME` 下で `scripts/smoke_wsl_browser_media_files.mjs` が成功し、未認証 `401`（`POST /api/v1/panes/<id>/clipboard-image`・`POST /api/v1/panes/<id>/dropped-file`）、adopted Vue 実 Chromium でのインライン画像 3 方式（OSC 1337 PNG・Kitty `f=100`・Sixel）の実画素描画、端末ペイン（`.terminal-pane`）へのドロップによる単一・複数ファイルアップロードと隔離 `dropped-files` 保存＆実 PTY への順序付き引用パス貼り付け、クリップボード PNG 画像貼り付けの実 PTY 到達、IME 確定入力（日本語 UTF-8 `"日本語入力"`）の実 PTY 到達、および端末テキスト選択での非空選択テキスト取得・ページエラー `0`・レガシー参照 `0`・実 PTY 継続をすべて確認できる（条件待機のみ）。
- [x] AC2: WSL2 + WSLg 環境の WebView（`soda-desktop-webview`, `GDK_BACKEND=x11`）で `xclip` PNG 貼り付け＋通常閉鎖（`scripts/smoke_wsl_desktop_webview.py` または同等の固定バイナリー実機確認）と、WSL2 TUI 側の画像・クリップボード単体試験（`cargo test --release --locked -p sodashitsu-tui` の該当範囲）が通過することを確認できる。
- [x] AC3: `docs/web.md` に WSL2 + WSLg 環境でのブラウザー・WebView（`GDK_BACKEND=x11`）・端末における画像・ファイル・クリップボード・IME・選択の提供範囲、既検証 Linux X11 環境との区別、および非対応／除外境界（WSLg ネイティブ Wayland 等）を明記する。
- [x] AC4: `./scripts/aidev smoke`（17/17 本）が全通過する。
- [x] AC5: `docs/migration/progress.json`（`T13.01.more-linux` のみ `accepted`、残余 `T13.01.windows`/`T13.01.macos` とベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過する。
