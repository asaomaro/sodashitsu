# 要件定義: WSLg 上でのネイティブデスクトップ表示の実機確認・正式受入（T10.01.linux-wsl）

## 目的
`docs/migration/progress.json` の未受入段階 `T10.01.linux-wsl`（Linux の追加環境と WSL でネイティブ表示を使う: 既検証環境と対応範囲を区別する）について、実機 WSL2 + WSLg 環境（`DISPLAY=:0`, `GDK_BACKEND=x11`, GTK 3.24.41 / AT-SPI）上で、固定 release バイナリー `target/release/soda`・`target/release/soda-desktop-assistant` を用いて、ネイティブ GTK 表示機能一式（立ち絵 `portrait` / 連動立ち絵 `portrait --live` / 接続設定 `settings` / 待機通知 `notices` / 会話 `conversation` / リマインダー `reminders` / スクリーンショット `screenshot`）の起動・認証済みサーバー接続後の AT-SPI 状態観測・通常閉鎖終了（exit `0`）およびサーバー PTY 継続を実機検証し、WSL 提供水準と既検証 Linux 環境との区別を `docs/desktop-assistant.md` へ明記して正式受入する。

## スコープ
- 対象:
  1. **既存単体試験の確認**:
     - `cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant` が通過することを確認する。
  2. **実機 WSL2 + WSLg E2E 検証スクリプト `scripts/smoke_wsl_desktop_assistant.py` の作成・実行**:
     - `WSL_INTEROP` または `WSL_DISTRO_NAME` および `DISPLAY` の前提を検査し、隔離状態（`0700`・`umask 077`・`SODA_*` 除去）で固定 release `target/release/soda` を起動し、未認証 `POST /api/v1/workspaces` → HTTP `401` を確認する。
     - `soda-desktop-assistant` 実行側にも隔離した `HOME`・`XDG_CONFIG_HOME`・`XDG_STATE_HOME`・`XDG_DATA_HOME`（`0700`）を設定し、実ユーザーの `$XDG_CONFIG_HOME/sodashitsu/desktop.json` や実資格情報を一切変更しない。
     - 隔離 `soda` にワークスペース＋bash PTY ペインを作成し、`SODA_SESSION` 認証下で以下の全 7 ネイティブ GTK 画面を `GDK_BACKEND=x11`＋`dbus-run-session`（AT-SPI）で順次起動し、各ウィンドウのタイトル・主要操作部品の可視観測（特にサーバー接続型 4 画面は認証失敗・切断・接続中停滞がなく隔離 `soda` との接続完了状態へ到達すること）および `"閉じる"` ボタンによる通常終了（exit `0`）を確認する（条件待機のみ）:
       - `portrait`（`"操舵室の立ち絵"`・`"閉じる"`）
       - `portrait --live --url <URL>`（`"操舵室の立ち絵"`・サーバー接続完了後の状態表示かつ `"接続中"`/`"認証が必要です"`/`"接続が切断されました"` 不在・`"閉じる"`）
       - `settings`（接続先設定ウィンドウ・`"閉じる"`）
       - `notices --url <URL> --workspace <W>`（待機通知ウィンドウ・`"入力待ち 0件"` 等の接続完了状態かつ `"接続中"`/`"認証が必要です"`/`"接続が切断されました"` 不在・`"閉じる"`）
       - `conversation --url <URL> --workspace <W> --pane <P> --run <R>`（会話ウィンドウ・初期読込完了かつ `"接続中"`/`"認証が必要です"`/`"接続が切断されました"` 不在・`"閉じる"`）
       - `reminders --url <URL>`（リマインダーウィンドウ・初期スナップショット読込後の `"予約"`/`"届いたお知らせ"`/`"新しい予約"` 表示かつ認証失効・接続エラー不在・`"閉じる"`）
       - `screenshot`（スクリーンショットウィンドウ・`"取得"`/`"閉じる"`）
     - 全ウィンドウ終了後も `soda` サーバーと対象実 PTY（同一 `run_id`、`status == "running"`）が継続動作していることを確認する。
     - 実機 WSLg `DISPLAY=:0` 上で直接実行して通過させる。
  3. **文書・スモーク・台帳同期**:
     - `docs/desktop-assistant.md` に `soda-desktop-assistant` の WSL2 + WSLg 提供水準（`GDK_BACKEND=x11` on `DISPLAY=:0` での 7 画面対応、既検証の隔離 Linux X11 環境との区別、WSLg ネイティブ Wayland 非対応の制限）を明記する。
     - `./scripts/aidev smoke`（17/17 本）が全通過することを確認する。
     - `docs/migration/progress.json`（`T10.01.linux-wsl` のみ `accepted`、`T10.01.settings-actions`/`T10.01.windows`/`T10.01.macos` は `remaining` 維持、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させる。
- 非対象（残差として明記）:
  - `T10.01.settings-actions`（未実装の音声・外見ネイティブ設定）、`T10.01.windows`（Windows ネイティブ実機）、`T10.01.macos`（対象外: 実機なし）は `remaining` を維持する。
  - `screenshot` サブコマンドは `soda-desktop-assistant` 7 画面の動作網羅確認として検証するが、`T10.03` の進捗行は変更しない。
  - Node 初回移行・旧互換コードは持ち込まない。`WorkInspection`/`RegistrationEditor` は自動採用しない。

## 受け入れ基準
- [x] AC1: `cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant` が通過する。
- [x] AC2: 実機 WSLg（`dbus-run-session`＋`DISPLAY=:0`＋`GDK_BACKEND=x11`＋実 `WSL_INTEROP`/`WSL_DISTRO_NAME`＋隔離 `HOME`/`XDG_*` `0700`）で `scripts/smoke_wsl_desktop_assistant.py` が成功し、未認証 `401` 拒否、7 種のネイティブ GTK 画面（`portrait`・`portrait --live`・`settings`・`notices`・`conversation`・`reminders`・`screenshot`）の実ウィンドウ AT-SPI 観測、うちサーバー接続型 4 画面（`portrait --live`・`notices`・`conversation`・`reminders`）での隔離 `soda` 接続完了状態確認（認証エラー・切断エラー不在かつ各画面の接続後表示を観測）、全 7 画面の `"閉じる"` による通常終了（exit `0`）、および終了後の `soda` サーバー＆対象同一 run PTY 継続をすべて確認できる（条件待機のみ）。
- [x] AC3: `docs/desktop-assistant.md` に `soda-desktop-assistant` の WSLg 提供水準（`GDK_BACKEND=x11`・7 画面対応・既検証 Linux X11 環境との区別・WSLg Wayland 制限）を明記する。
- [x] AC4: `./scripts/aidev smoke`（17/17 本）が全通過する。
- [x] AC5: `docs/migration/progress.json`（`T10.01.linux-wsl` のみ `accepted`、残余段階と `T10.03` およびベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過する。
