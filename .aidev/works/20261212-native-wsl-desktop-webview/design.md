# 仕様設計: WSLg 上での WebView と専用窓の実機確認・正式受入（T10.02.wsl）

## 設計方針
1. **既存製品実装・固定 release バイナリーの直接検証（製品コード変更なし）**:
   - 通常 WebView 窓（`"操舵室 WebView"`）の採用済み Vue は既に `web/adopted/packages/web/src/native-main.ts:588` で `document.addEventListener(nativeClipboardStart, event => imagePaster.nativePaste(event))` を結線しており、`web/candidate/native-file-input.ts` の `NativeImageInput.nativePaste()` が `nativeClipboardRequestId(event.detail)` → `[data-pane-id]` / 所有権検査 → `client.inputClipboardImage()`（同期的に `readNativeClipboardImage(document, id, signal)` で `document[Symbol.for('soda-native-clipboard-transfer')]` を設定し `POST /api/v1/panes/{id}/clipboard-image` へアップロード）および `AbortController` 取消・クリーンアップを担う。
   - 固定 run 専用窓（`"エージェント端末 WebView"`、`#soda-native-agent=...`）は `web/src/main.ts` → `AgentTerminalWindow.vue` → `TerminalPane.vue` で稼働する。
   - したがって、製品コード変更・`web/dist`・`soda` 再ビルドは行わず、固定 release バイナリー `target/release/soda`・`target/release/soda-desktop-webview` を実機 WSLg 上で直接検証する（実機検証で不具合が出た場合のみ別途修正する）。
2. **実機 WSLg E2E 検証スクリプト `scripts/smoke_wsl_desktop_webview.py`**:
   - 既存 `scripts/desktop_accessibility.py`・`scripts/smoke_desktop_webview.py` の AT-SPI / X11 `XTest` ヘルパーを再利用し、実機 WSLg（`dbus-run-session` + `DISPLAY=:0` + `GDK_BACKEND=x11` + `NO_AT_BRIDGE=0`）で以下を条件待機のみで検証する:
     1. 隔離状態（`0700`・`umask 077`・`SODA_*` 除去）で固定 release `target/release/soda` を起動し、未認証 `POST /api/v1/workspaces` → HTTP `401` を確認。
     2. ローカル HTTP フィクスチャで `soda-desktop-webview --url <ORIGIN>` を起動し、AT-SPI で `"操舵室 WebView"`・同一オリジン遷移成功・`window.ipc === undefined` を確認。別オリジン遷移・リダイレクト・`target="_blank"` ポップアップが拒否されることを確認し、`"閉じる"` ボタンで exit `0`＋WebKit 子プロセス全回収を確認。
     3. 隔離 `soda` にワークスペース＋bash PTY ペインを作成し、`soda-desktop-webview --url <SODA_URL>` を起動。AT-SPI で `"操舵室 WebView"` と WebKit 子プロセス群（`WebKitWebProcess`/`WebKitNetworkProcess`）の実在を確認し、実 X11（`XTest`）でトークン入力→ログイン→採用済み Vue 端末へコマンド入力→実行証拠ファイルで実 PTY 実行を確認。
     4. `xclip -selection clipboard -t image/png` に実 PNG を配置し、端末へフォーカスした状態で AT-SPI 経由で `"画像を貼り付け"` ボタンを押下し、`POST /api/v1/panes/{id}/clipboard-image` によりサーバー側状態ディレクトリ `clipboard-images/` に PNG が保存され、その保存パスが同一実 PTY へ入力されたこと（`read` による証拠ファイル確認）を検証。
     5. 窓の `"閉じる"` ボタンで通常終了し、exit `0`・事前観測した `WebKitWebProcess`/`WebKitNetworkProcess` 残留ゼロ・`soda` サーバーおよび対象実 PTY 継続動作を確認。
     6. 同一隔離 `soda` の既存ワークスペース・ペイン・run に対し、`soda-desktop-webview --url <SODA_URL> --workspace <W> --pane <P> --run <R>` を起動。AT-SPI で `"エージェント端末 WebView"` と WebKit 子プロセス群の実在を確認し、実 X11 ログイン＋端末入力→同一 run 実 PTY での実行証拠ファイル確認後、`"閉じる"` ボタンで exit `0`・WebKit 子プロセス全回収・サーバー同一 run PTY 継続を確認。
3. **文書・台帳同期**:
   - `docs/desktop-assistant.md` に WSLg 提供水準（`GDK_BACKEND=x11` on `DISPLAY=:0`、`xclip` 画像貼付、通常窓／固定 run 専用窓、WSLg Wayland Weston バックエンドの制限）を明記。
   - `docs/migration/progress.json`（`T10.02.wsl` のみ `accepted`、残余段階・ベースライン定義不変）・`docs/migration/progress.md`・親 `tasks.md` を同期。

## AC 対応
- AC1: `cargo test --release --locked -p sodashitsu-desktop-assistant --features native-webview --bin soda-desktop-webview`
- AC2: 実機 WSLg 上での `scripts/smoke_wsl_desktop_webview.py` 実行（未認証 401・同一オリジン境界・通常窓実入力＆`xclip` 画像貼付＆通常閉鎖・固定 run 専用窓実入力＆通常閉鎖）
- AC3: `docs/desktop-assistant.md` への WSLg 提供水準記載
- AC4: `./scripts/aidev smoke`（17/17 本）通過
- AC5: `docs/migration/progress.{json,md}`・親 `tasks.md` 同期と `migration-progress.py --check --previous`
