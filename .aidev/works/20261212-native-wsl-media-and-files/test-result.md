# 検証結果: 20261212-native-wsl-media-and-files（T13.01.more-linux）

## 対象・固定バイナリー
- 対象 HEAD（作業開始ベース）: `cceb5cfd`（`main`、製品コード変更なし）
- 実行環境: 実機 WSL2（`WSL_INTEROP`/`WSL_DISTRO_NAME`）+ WSLg（`GDK_BACKEND=x11`, GTK 3.24.41 / WebKitGTK 2.52.6 / AT-SPI / `xclip` / Chromium）
- 固定 release バイナリー SHA-256:
  - `target/release/soda`: `7deb3f2a9a47cd154c588b35d998f15cfd5becfde0d80289247b9c1b3a2c9536`
  - `target/release/soda-desktop-webview`: `f03ce1e35d7830279417d4cff0452405d425e6bce965bd723280bdbefb5286a8`

## 実行記録

### 1. WSL2 ブラウザー（実 Chromium）画像・ファイル・クリップボード・IME・選択 E2E（AC1 / T1）
- コマンド: `node scripts/smoke_wsl_browser_media_files.mjs`
- 結果: **exit 0**
- 観測出力:
  - `PASS: WSL2 browser media/files/IME/selection E2E (unauth=401x2, osc1337=1176px, kitty=1176px, sixel=288px, dropSingle=ok, dropMulti=ordered, clipPng=ok, ime="日本語入力", selected="WSL_SELECT_TARGET_12345                 ", pageErrors=0, legacy=0)`

### 2. WSLg WebView ＆ WSL2 TUI 単体試験（AC2 / T2）
- WSLg WebView コマンド: `PATH="$PWD/.git/aidev-notification-fixtures/gui/usr/bin:$PATH" xvfb-run -a -s "-screen 0 1280x900x24" dbus-run-session -- python3 scripts/smoke_wsl_desktop_webview.py`
  - 結果: **exit 0（14s）**
  - 観測出力: `ok WSLg desktop webview smoke (unauth=401, same-origin+no-ipc+refuse-cross/redirect/popup, normal WebView X11 login+PTY+xclip paste+close exit=0+WebKit reclaimed, fixed-run agent WebView X11 login+same-run PTY+close exit=0+WebKit reclaimed+server alive)`
- TUI 単体試験コマンド:
  - `cargo test --release --locked -p sodashitsu-tui clipboard`: **10 passed; 0 failed**
  - `cargo test --release --locked -p sodashitsu-tui graphics`: **17 passed; 0 failed**
  - `cargo test --release --locked -p sodashitsu-tui image`: **5 passed; 0 failed**

### 3. ドキュメント・台帳・標準スモーク（AC3 / AC4 / AC5）
- `docs/web.md`: WSL2 + WSLg 環境でのブラウザー・WebView（`GDK_BACKEND=x11`）・端末における画像・ファイル・クリップボード・IME・選択の提供範囲、既検証 Linux X11 環境との区別、および非対応／除外境界を追記。
- `python3 scripts/migration-progress.py --check --previous /tmp/prev-progress-t1301-wsl.json`: **exit 0**（`OK: 受入重み 58.49/67 (87.3%）、完全受入 47/67 (70.1%)。行内訳: 完全 47、部分 19、未受入 1。段階: 受入済み 165/225 件`）。
- `./scripts/aidev smoke`: **exit 0（17/17 本 PASS）**。
- 独立 `cross` レビュー: Round 1 `FINDINGS: 1`（`waitForTimeout(300)` 撤去・マーカー選択条件待機化）→ 修正後 Round 2 `FINDINGS: 0`。
