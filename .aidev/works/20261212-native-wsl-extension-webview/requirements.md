# 要件定義: WSLg 専用窓での拡張メインアプリ承認・操作・失効の正式受入（T7.14.linux-wsl）

## 目的
`docs/migration/progress.json` の未受入段階 `T7.14.linux-wsl`（Linux の追加環境と WSL で専用窓を使う: 既検証の WebKitGTK 環境と区別し、追加提供環境を実機で確認）について、実機 WSL2 + WSLg 環境（`WSL_INTEROP`/`WSL_DISTRO_NAME`, `GDK_BACKEND=x11`, GTK 3.24.41 / WebKitGTK 2.52.6 / AT-SPI）上で、固定 release バイナリー `target/release/soda`・`target/release/soda-desktop-webview` と実拡張（Rust `target/release/examples/app`（`crates/extension-sdk/examples/app.rs`） および Node.js `packages/extension-sdk/examples/app.mjs`）を用いて、専用窓（`"操舵室 WebView"`）での拡張登録→承認→アプリタブ起動→UI 操作（`"増やす"` による状態遷移）→通常閉鎖・再起動再ログイン後の状態維持→無効化による旧実行失効（旧 run アクション拒否＋状態反映）→通常閉鎖（exit `0`＋WebKit 子プロセス全回収＋別セッション実 PTY 継続）を検証し、WSL 提供水準を `docs/desktop-assistant.md` へ明記して正式受入する。

## スコープ
- 対象:
  1. **WSL2 物理 X11 対話 E2E スクリプト `scripts/smoke_wsl_extension_webview.py` の作成・実行**（実 `WSL_INTEROP`/`WSL_DISTRO_NAME` が有効な同一 WSL2 カーネル上の隔離 X11 `xvfb-run`＋`dbus-run-session`＋`GDK_BACKEND=x11`＋AT-SPI＋`XTest` で実行。隔離状態 `0700`・`umask 077`・`SODA_*` 除去）:
     - **未認証拒否**: 実拡張 API エンドポイント（`GET /api/v1/extensions` および `POST /api/v1/extensions/reload`）への未認証リクエストが HTTP `401` で拒否されること。
     - **Rust 拡張（`target/release/examples/app`（`crates/extension-sdk/examples/app.rs`））および Node.js JS 拡張（`packages/extension-sdk/examples/app.mjs`）双方の一連検証**:
       - 隔離プロジェクトへ拡張を登録し、承認前は未起動（`run_id == None` / 実行なし）であることを確認した上で承認する。
       - `soda-desktop-webview --url <SODA_URL>` を起動し、実 X11（`XTest`）でトークン入力→ログインし、拡張アプリタブを開いて拡張 UI（`"SDK app count 0"`・`"増やす"`）を AT-SPI 観測し、`"増やす"` 操作により `"SDK app count 1"` へ状態更新されることを確認する。
       - `"閉じる"` ボタンで通常終了（exit `0`・事前観測した `WebKitWebProcess`/`WebKitNetworkProcess` 全回収）した後、別セッションの実 PTY が継続動作していることを確認し、再度 `soda-desktop-webview` を起動して再ログインし、同一実行の拡張状態（`"SDK app count 1"`）が維持されていることを確認する。
       - 拡張を無効化（disable）して旧実行の失効を確認する（旧 `run_id` へのアクション要求が HTTP `404` または `409` で拒否され、かつ拡張状態／UI に無効化が反映されること）。
       - `"閉じる"` ボタンで通常終了（exit `0`・WebKit 子プロセス全回収）後も `soda` サーバーと別セッションの通常実 PTY が継続動作していることを確認する。
  2. **実機 WSLg `DISPLAY=:0` 上での起動・通常閉鎖確認**:
     - 実機 WSLg XWayland（`DISPLAY=:0`, `GDK_BACKEND=x11`, `dbus-run-session`）上で、承認済み拡張を持つ隔離 `soda` に対して `soda-desktop-webview --url <SODA_URL>` を起動し、AT-SPI で `"操舵室 WebView"`・`"ログイン"`・`"閉じる"` を観測し、`"閉じる"` ボタンで exit `0`・WebKit 子プロセス全回収を確認する（閉鎖後も承認済み拡張とサーバー実 PTY が継続動作すること）。
  3. **文書・スモーク・台帳同期**:
     - `docs/desktop-assistant.md` に WSL2 + WSLg 環境（`GDK_BACKEND=x11`）の `soda-desktop-webview` で Rust・Node.js JS 拡張メインアプリの承認・操作・再ログイン・失効に対応すること（既検証の Linux WebKitGTK 環境との区別および WSLg ネイティブ Wayland `GDK_BACKEND=wayland` 非対応境界を含む）を明記する。
     - `./scripts/aidev smoke`（17/17 本）が全通過することを確認する。
     - `docs/migration/progress.json`（`T7.14.linux-wsl` のみ `accepted`、`T7.14.conversation`/`T7.14.notification`/`T7.14.windows`/`T7.14.macos` は `remaining` 維持、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させる。
- 非対象（残差として明記）:
  - `T7.14.conversation`（会話からの拡張専用操作）、`T7.14.notification`（通知から拡張への導線）、`T7.14.windows`（Windows WebView2 実機）、`T7.14.macos`（対象外: 実機なし）は `remaining` を維持する。
  - Node 初回移行・旧互換コードは持ち込まない。`WorkInspection`/`RegistrationEditor` は自動採用しない。

## 受け入れ基準
- [x] AC1: 実 `WSL_INTEROP`/`WSL_DISTRO_NAME` 下の隔離 X11（`xvfb-run`＋`dbus-run-session`＋`GDK_BACKEND=x11`＋AT-SPI＋`XTest`＋隔離 `0700`）で `scripts/smoke_wsl_extension_webview.py` が成功し、未認証 `GET /api/v1/extensions`・`POST /api/v1/extensions/reload` の HTTP `401` 拒否、Rust 拡張（`examples/app`）と Node.js JS 拡張（`packages/extension-sdk/examples/app.mjs`）双方の承認前未起動→承認→`soda-desktop-webview` 内実 X11 ログイン＆アプリ表示→`"増やす"` による `"SDK app count 0"`→`"SDK app count 1"` 状態更新→`"閉じる"`（exit `0`・WebKit 子プロセス全回収）→再起動・再ログイン後の `"SDK app count 1"` 維持→無効化による旧 `run_id` アクション拒否（HTTP `404`/`409`）および無効化状態反映→`"閉じる"`（exit `0`・WebKit 子プロセス全回収）→別セッション実 PTY 継続をすべて確認できる（条件待機のみ）。
- [x] AC2: 実機 WSLg `DISPLAY=:0`（`GDK_BACKEND=x11`＋`dbus-run-session`）上で、承認済み拡張を持つ隔離 `soda` に対し `soda-desktop-webview` を起動し、AT-SPI で `"操舵室 WebView"`・`"ログイン"`・`"閉じる"` を観測して `"閉じる"` で exit `0`・WebKit 子プロセス全回収および閉鎖後の承認済み拡張・サーバー実 PTY 継続を確認できる。
- [x] AC3: `docs/desktop-assistant.md` に WSL2 + WSLg（`GDK_BACKEND=x11`）での拡張専用窓対応（Rust・Node.js JS、既検証 Linux WebKitGTK 環境との区別、WSLg ネイティブ Wayland `GDK_BACKEND=wayland` 非対応境界）を明記する。
- [x] AC4: `./scripts/aidev smoke`（17/17 本）が全通過する。
- [x] AC5: `docs/migration/progress.json`（`T7.14.linux-wsl` のみ `accepted`、残余 `T7.14.*` とベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過する。
