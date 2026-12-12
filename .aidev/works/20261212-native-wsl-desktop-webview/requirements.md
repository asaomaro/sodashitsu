# 要件定義: WSLg 上での WebView と専用窓の実機確認・正式受入（T10.02.wsl）

## 目的
`docs/migration/progress.json` の未受入段階 `T10.02.wsl`（WSL の WebView と専用窓を実機確認する: 提供水準、入力・画像・終了を記録）について、実機 WSL2 + WSLg 環境（`DISPLAY=:0`, `WAYLAND_DISPLAY=wayland-0`, GTK 3.24.41 / WebKitGTK 2.52.6 / AT-SPI / `xclip`）上で、固定 release バイナリー `target/release/soda`・`target/release/soda-desktop-webview` を用いて通常 WebView 窓（`"操舵室 WebView"`）および固定 run 専用窓（`"エージェント端末 WebView"`）の起動・読込・実 X11 入力・`xclip` 画像貼付・同一オリジン境界・通常閉鎖終了（exit `0`＋WebKit 子プロセス回収＋サーバー PTY 継続）を実機検証し、WSLg 提供水準を `docs/desktop-assistant.md` へ明記して正式受入する。

## スコープ
- 対象:
  1. **WSLg 実機提供水準の確定と文書化**（`docs/desktop-assistant.md`）:
     - WSL2 + WSLg（XWayland `DISPLAY=:0`）上で `GDK_BACKEND=x11` を用いて `soda-desktop-webview`（通常窓および `--workspace`/`--pane`/`--run` 固定専用窓）が動作することを実機確認し、`xclip` による画像貼付を含む提供水準を記載する。
     - WSLg ネイティブ Wayland（Weston `GDK_BACKEND=wayland`）では WebKitGTK の描画・読込が進まないため、`GDK_BACKEND=x11` を指定する運用条件・制限を明記する。
  2. **実機 WSLg E2E 検証スクリプト `scripts/smoke_wsl_desktop_webview.py` の作成・実行**（既存 `scripts/desktop_accessibility.py`・`scripts/smoke_desktop_webview.py` の AT-SPI / X11 ヘルパーを再利用し、`dbus-run-session`＋実 WSLg `DISPLAY=:0`＋`GDK_BACKEND=x11` で実行）:
     - 隔離状態ディレクトリ（`0700`・`umask 077`・`SODA_*` 除去）で固定 release `target/release/soda` を起動し、未認証 `POST /api/v1/workspaces` → HTTP `401` を確認する。
     - **同一オリジン境界検証**: テスト用ローカル HTTP サーバー経由で `soda-desktop-webview --url <ORIGIN>` を起動し、AT-SPI で `"操舵室 WebView"`・同一オリジン遷移成功・`window.ipc` 未公開を確認し、別オリジンリンク・別オリジンリダイレクト・`target="_blank"` ポップアップが拒否されることを確認し、`"閉じる"` ボタンで終了コード `0`・WebKit 子プロセス全回収を確認する。
     - **通常 WebView 窓（`"操舵室 WebView"`）の実入力・画像貼付・通常閉鎖**:
       - 隔離 `soda`（採用済み Vue 埋込済み）に対して `soda-desktop-webview --url <SODA_URL>` を実 WSLg X11 で起動し、AT-SPI で `"操舵室 WebView"` ウィンドウと WebKit 子プロセス群の実在を確認する。
       - WebView 内のログインフォームへ実 X11（`XTest`）でトークンを入力してログインし、採用済み Vue 端末へ実 X11 入力したコマンドが対象実 PTY で実行されること（実行証拠ファイル確認）を検証する。
       - `xclip -selection clipboard -t image/png` に実 PNG を配置し、WebView 窓の `"画像を貼り付け"` ボタンを AT-SPI 経由で操作して `POST /api/v1/panes/{id}/clipboard-image` により画像がサーバー保存され、その保存パスが同一実 PTY へ入力されることを確認する。
       - 窓の `"閉じる"` ボタンで通常終了し、終了コード `0`・事前観測した WebKit 子プロセス群（`WebKitWebProcess`/`WebKitNetworkProcess`）の残留ゼロ・および `soda` サーバーと対象実 PTY の継続動作を確認する。
     - **固定 run 専用窓（`"エージェント端末 WebView"`）の実入力・通常閉鎖**:
       - 同一隔離 `soda` の既存ワークスペース・ペイン・run に対し、`soda-desktop-webview --url <SODA_URL> --workspace <W> --pane <P> --run <R>` を実 WSLg X11 で起動し、AT-SPI で専用窓タイトル `"エージェント端末 WebView"` と WebKit 子プロセス群の実在を確認する。
       - 専用窓内でログインし、指定された同一 run の実 PTY へ実 X11 入力したコマンドが届くこと（実行証拠ファイル確認）を検証する。
       - 窓の `"閉じる"` ボタンで通常終了し、終了コード `0`・WebKit 子プロセス全回収・サーバー側同一 run PTY の継続動作を確認する。
  3. **既存単体試験・スモーク回帰および台帳同期**:
     - `cargo test --release --locked -p sodashitsu-desktop-assistant --features native-webview --bin soda-desktop-webview` が通過することを確認する。
     - `./scripts/aidev smoke`（17/17 本）が全通過することを確認する（実 WSLg X11 ソケットを必要とする `scripts/smoke_wsl_desktop_webview.py` は実機 WSLg 検証コマンドとして明示実行・記録する）。
     - `docs/desktop-assistant.md`、`docs/migration/progress.json`（`T10.02.wsl` のみ `accepted`、`T10.02.wayland-input`/`T10.02.windows`/`T10.02.macos` は `remaining` 維持、ベースライン定義不変）、`docs/migration/progress.md`、親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させる。
- 非対象（残差として明記）:
  - `T10.02.wayland-input`（Sway 以外の Linux Wayland IME/画像）、`T10.02.windows`（Windows WebView2 実機）、`T10.02.macos`（対象外: 実機なし）は `remaining` を維持する。
  - Node 初回移行・旧互換コードは持ち込まない。`WorkInspection`/`RegistrationEditor` は自動採用しない。

## 受け入れ基準
- [x] AC1: `cargo test --release --locked -p sodashitsu-desktop-assistant --features native-webview --bin soda-desktop-webview` が通過する。
- [x] AC2: 実機 WSLg（`dbus-run-session`＋`DISPLAY=:0`＋`GDK_BACKEND=x11`）で `scripts/smoke_wsl_desktop_webview.py` が成功し、(a) 未認証 `401` 拒否、(b) `"操舵室 WebView"` の同一オリジン遷移＋`window.ipc` 非公開＋別オリジン遷移／リダイレクト／ポップアップ拒否、(c) 隔離 `soda` に対する通常 WebView 窓（`"操舵室 WebView"`）での実 X11 ログイン・実 X11 端末入力→実 PTY 実行・`xclip` 実 PNG の `"画像を貼り付け"` ボタン経由による `POST /api/v1/panes/{id}/clipboard-image` 保存＆同一実 PTY へのパス入力・`"閉じる"` による exit `0`＋WebKit 子プロセス全回収＋サーバー PTY 継続、(d) 固定 run 専用窓（`"エージェント端末 WebView"`）の起動・実 X11 ログイン・指定同一 run 実 PTY への入力到達・`"閉じる"` による exit `0`＋WebKit 子プロセス全回収＋サーバー PTY 継続をすべて確認できる（条件待機のみ）。
- [x] AC3: `docs/desktop-assistant.md` に WSLg の提供水準（`GDK_BACKEND=x11`・`xclip` による画像貼付・通常窓／固定 run 専用窓・WSLg Wayland 制限）を明記する。
- [x] AC4: `./scripts/aidev smoke`（17/17 本）が全通過する。
- [x] AC5: `docs/migration/progress.json`（`T10.02.wsl` のみ `accepted`、残余段階とベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過する。
