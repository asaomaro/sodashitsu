# 検証結果: WSLg 上での WebView と専用窓の実機確認・正式受入（T10.02.wsl）

## 対象・固定バイナリ
- 基準 HEAD: `86457e46`（`main`）→ 作業ブランチ `feature/native-wsl-desktop-webview`
- 変更製品ファイル: `crates/tui/src/clipboard.rs`（WSL 環境のローカル X11 クリップボード許可・SSH および WSL Wayland 拒否維持）
- 新規検証スクリプト: `scripts/smoke_wsl_desktop_webview.py`
- 固定 release バイナリ SHA-256:
  - `target/release/soda`: `7deb3f2a9a47cd154c588b35d998f15cfd5becfde0d80289247b9c1b3a2c9536`
  - `target/release/soda-desktop-webview`: `f03ce1e35d7830279417d4cff0452405d425e6bce965bd723280bdbefb5286a8`

## 実行結果
1. **T1: `soda-desktop-webview` および `sodashitsu-tui` `clipboard` 単体試験（AC1）**:
   - `rustfmt --edition 2024 --config skip_children=true --check crates/tui/src/clipboard.rs`: exit 0
   - `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-desktop-assistant --features native-webview --bin soda-desktop-webview`: exit 0（`4 passed; 0 failed`）
   - `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-tui --lib -- clipboard`: exit 0（`10 passed; 0 failed`、`selects_the_declared_local_session_and_excludes_ssh_and_wsl_wayland` 含む）
   - `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-desktop-assistant --features native-webview --bin soda-desktop-webview`: exit 0（所要 28.62s）
2. **T2: 実機 WSL2 + WSLg E2E 検証（AC2）**:
   - **実機 WSLg `DISPLAY=:0` (`GDK_BACKEND=x11`) 起動・AT-SPI・通常閉鎖**:
     - `live WSLg DISPLAY=:0 OK: 操舵室 WebView (exit=0, WebKit reclaimed)`
     - `live WSLg DISPLAY=:0 OK: エージェント端末 WebView (exit=0, WebKit reclaimed)`
     - （対照確認: `GDK_BACKEND=wayland` では WSLg Weston 上で WebKitGTK 読込が進行しないことを実測し、`docs/desktop-assistant.md` へ制限を明記）
   - **実 `WSL_INTEROP`/`WSL_DISTRO_NAME` 下の物理 X11 `XTest`＋`xclip`＋AT-SPI 一気通貫 E2E**:
     - コマンド: `PATH="$PWD/.git/aidev-notification-fixtures/gui/usr/bin:$PATH" xvfb-run -a -s "-screen 0 1280x900x24" dbus-run-session -- python3 scripts/smoke_wsl_desktop_webview.py`
     - 結果: exit 0（所要 13s）
     - 出力:
       - `ok GTK WebView follows same-origin links and refuses cross-origin navigation, redirects, new windows and native IPC`
       - `ok WSLg desktop webview smoke (unauth=401, same-origin+no-ipc+refuse-cross/redirect/popup, normal WebView X11 login+PTY+xclip paste+close exit=0+WebKit reclaimed, fixed-run agent WebView X11 login+same-run PTY+close exit=0+WebKit reclaimed+server alive)`
3. **T3: 文書・進捗台帳整合チェック（AC3, AC5）**:
   - `docs/desktop-assistant.md` に WSLg 提供水準（`GDK_BACKEND=x11`・`xclip` 画像貼付・通常窓／固定 run 専用窓・WSLg Wayland 非対応）を追記。
   - `python3 scripts/migration-progress.py --check --previous /tmp/progress-prev-wsl-webview.json`: exit 0（`OK: 受入重み 57.97/67 (86.5%）、完全受入 47/67 (70.1%)。段階: 受入済み 161/225 件`、前回 **57.85/67 (86.3%)・160/225** から `+1/8` 増加、残余段階およびベースライン定義不変）。
4. **全体スモーク（`./scripts/aidev smoke`、AC4、17/17 本）**:
   - コマンド: `./scripts/aidev smoke`
   - 結果: exit 0（`smoke: pass (exit 0, 17 本)`、所要 3m57s、全 17 本通過）。
5. **独立横断点検（`cross`）**:
   - Round 1（3 件指摘: `send_ctrl_c()` 型付き `ctypes` 化＆未使用/死コード除去、WSL 環境変数前提アサート追加、`tasks.md` への `crates/tui/src/clipboard.rs` 追記）→ 修正・再実行（13s exit 0）後、Round 2 で `FINDINGS: 0`（`./scripts/aidev taskcheck report cross --findings 0` 記録済み）。
