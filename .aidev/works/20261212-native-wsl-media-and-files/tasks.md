# タスク分解: WSL2 + WSLg 環境での画像・ファイル・クリップボード・IME・選択の正式受入（T13.01.more-linux）

## タスク
- [x] T1: `scripts/smoke_wsl_browser_media_files.mjs` の実装および実機 WSL2 Chromium E2E 実行
      AC: AC1
      検証: 実 `WSL_INTEROP`/`WSL_DISTRO_NAME` 下で `node scripts/smoke_wsl_browser_media_files.mjs` を実行し、未認証 `401`（`POST /api/v1/panes/<id>/clipboard-image`・`POST /api/v1/panes/<id>/dropped-file`）、adopted Vue 実 Chromium でのインライン画像 3 方式（OSC 1337 PNG・Kitty `f=100`・Sixel）実画素描画、`.terminal-pane` への `DragEvent('drop')` による単一・複数ファイルアップロード＆隔離 `state/dropped-files/` 保存＆実 PTY への順序付き引用パス貼り付け、`.xterm-helper-textarea` フォーカス済み `ClipboardEvent('paste')` による PNG 保存（`state/clipboard-images/`）＆実 PTY 到達、IME 日本語確定（`"日本語入力"`）の実 PTY 到達、および端末テキスト選択での非空選択テキスト取得・`pageErrors === 0`・レガシー参照 `0`・実 PTY 継続を確認する。
- [x] T2: WSLg WebView 実機確認および WSL2 `sodashitsu-tui` 単体試験確認
      AC: AC2
      検証: 固定 release バイナリーで `PATH="$PWD/.git/aidev-notification-fixtures/gui/usr/bin:$PATH" xvfb-run -a -s "-screen 0 1280x900x24" dbus-run-session -- python3 scripts/smoke_wsl_desktop_webview.py`（`xclip` PNG 貼り付け＋通常閉鎖）および `cargo test --release --locked -p sodashitsu-tui clipboard`・`graphics`・`image`（各 1 件以上実行・全通過）を確認する。
- [x] T3: `docs/web.md` への WSL2 + WSLg 提供範囲および非対応／除外境界の追記
      AC: AC3
      検証: `docs/web.md` に WSL2 + WSLg 環境でのブラウザー・WebView（`GDK_BACKEND=x11`）・端末におけるインライン画像・ファイル受け渡し・クリップボード画像・IME 確定入力・テキスト選択の提供範囲、既検証 Linux X11 環境との区別、および非対応／除外境界を追記する。
- [x] T4: 標準スモーク（17/17 本）による退行確認
      AC: AC4
      検証: `./scripts/aidev smoke` を実行し 17/17 本全通過を確認する。
- [x] T5: 進捗台帳・親台帳同期、証跡記録、独立レビューおよび着地（ローカルコミット・push・`main` マージ＆push）
      AC: AC5
      検証: `docs/migration/progress.json`（`T13.01.more-linux` のみ `accepted`、`note`・重み・残余 `T13.01.windows`/`T13.01.macos` は不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させた上で、`decisions.md`・`test-result.md` を記録し、独立 cross レビュー・fresh final レビュー通過後に着地する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `scripts/smoke_wsl_browser_media_files.mjs` | WSL2 Chromium 上の画像 3 方式・ファイルドロップ・クリップボード画像・IME・テキスト選択・PTY 継続 | `node scripts/smoke_wsl_browser_media_files.mjs` |
| WSLg WebView / TUI 検証（製品コード無変更） | WSLg `soda-desktop-webview` の `xclip` 画像貼り付け・TUI クリップボード／画像処理 | `scripts/smoke_wsl_desktop_webview.py`、`cargo test --release --locked -p sodashitsu-tui clipboard`/`graphics`/`image` |
| `docs/web.md`・`docs/migration/progress.{json,md}`・親台帳 | WSL2 + WSLg 提供範囲仕様・進捗集計・ベースライン定義整合 | `python3 scripts/migration-progress.py --check --previous <prev>`、`./scripts/aidev smoke` |
