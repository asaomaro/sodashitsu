# 検証結果: 20261212-native-wsl-extension-webview（T7.14.linux-wsl）

## 対象・固定バイナリー / フィクスチャ
- 対象 HEAD（作業開始ベース）: `6e55b837`（`main`、製品コード変更なし）
- 実行環境: 実機 WSL2（`WSL_INTEROP` / `WSL_DISTRO_NAME` 存在）+ WSLg（`DISPLAY=:0`, `GDK_BACKEND=x11`, GTK 3.24.41 / WebKitGTK 2.52.6 / AT-SPI）
- 固定 release バイナリー / フィクスチャ SHA-256:
  - `target/release/soda`: `7deb3f2a9a47cd154c588b35d998f15cfd5becfde0d80289247b9c1b3a2c9536`
  - `target/release/soda-desktop-webview`: `f03ce1e35d7830279417d4cff0452405d425e6bce965bd723280bdbefb5286a8`
  - `target/release/examples/app`（Rust SDK app）: `0a041677b5ba8ab647b1f2a3901696f2c447f3999c1fe8899312b6f8415ad604`
  - `packages/extension-sdk/examples/app.mjs`（Node.js JS SDK app）: `352bd7823eb92d655f50cfa36cc47a468b3bcc9816618a7b7b255421c52fd44b`

## 実行記録

### 1. WSL2 物理 X11 対話 E2E（AC1 / T1）
- コマンド: `PATH="$PWD/.git/aidev-notification-fixtures/gui/usr/bin:$PATH" xvfb-run -a -s "-screen 0 1280x900x24" dbus-run-session -- python3 scripts/smoke_wsl_extension_webview.py --mode xvfb`
- 結果: **exit 0（22s）**
- 観測出力:
  - `unauth extension API: GET=401 POST reload=401`
  - `rust: count 0->1, persist=1, disable stale-run action HTTP 404`
  - `node: count 0->1, persist=1, disable stale-run action HTTP 404`
  - `PASS: WSL2 xvfb extension WebView E2E (Rust + Node.js)`
- 確認事項: 実 `WSL_INTEROP`/`WSL_DISTRO_NAME` 保持、隔離 `0700`/`0600`・`umask 077`・`SODA_*` 除去、未認証 401、Rust 拡張・Node.js JS 拡張双方の承認前未起動→承認→実 X11 ログイン＆アプリ表示→`"増やす"`（`0→1`）→`"閉じる"`（exit `0`・WebKit 子プロセス全回収）→別セッション実 PTY 継続→再起動・再ログイン後 `"SDK app count 1"` 維持→無効化による旧 `run_id` アクション HTTP `404` 拒否＋UI/API 反映→最終閉鎖（exit `0`・WebKit 子プロセス全回収）＋別セッション実 PTY 継続。

### 2. 実機 WSLg `DISPLAY=:0` 起動・通常閉鎖確認（AC2 / T2）
- コマンド: `GDK_BACKEND=x11 NO_AT_BRIDGE=0 dbus-run-session -- python3 scripts/smoke_wsl_extension_webview.py --mode wslg`
- 結果: **exit 0**
- 観測出力:
  - `PASS: WSLg live DISPLAY=:0 extension WebView launch/AT-SPI/close/continuity`
- 確認事項: 承認済み Rust 拡張＋実 PTY を持つ隔離 `soda` に対し、実機 WSLg `DISPLAY=:0` で `soda-desktop-webview` を起動し、AT-SPI で `"操舵室 WebView"`・`"ログイン"`・`"閉じる"` と `WebKitWebProcess`/`WebKitNetworkProcess` を観測、`"閉じる"` 押下で exit `0`・WebKit 子プロセス全回収を確認し、閉鎖後も承認済み拡張（同一 `run_id`）および別セッション実 PTY が継続動作することを確認。

### 3. ドキュメント・台帳・標準スモーク（AC3 / AC4 / AC5）
- `docs/desktop-assistant.md`: WSL2 + WSLg（`GDK_BACKEND=x11`）での Rust・Node.js JS 拡張メインアプリ対応、既検証 Linux WebKitGTK 環境との区別、および WSLg ネイティブ Wayland（`GDK_BACKEND=wayland`）非対応境界を追記。
- `python3 scripts/migration-progress.py --check --previous /tmp/prev-progress-t714-wsl.json`: **exit 0**（`OK: 受入重み 58.23/67 (86.9%）、完全受入 47/67 (70.1%)。行内訳: 完全 47、部分 19、未受入 1。段階: 受入済み 163/225 件`）。
- `./scripts/aidev smoke`: **exit 0（17/17 本 PASS）**（初回のみ高負荷下の一過性タイムアウトで `smoke_web_conversation_actions.mjs` 1 本失敗、製品コード無変更で再実行し 17/17 全通過）。
- 独立 `cross` レビュー: **FINDINGS: 0**（契約・入口・隔離条件・文書・台帳すべて整合）。
