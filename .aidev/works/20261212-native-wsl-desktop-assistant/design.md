# 仕様設計: WSLg 上でのネイティブデスクトップ表示の実機確認・正式受入（T10.01.linux-wsl）

## 設計方針
1. **固定 release バイナリーの直接検証（製品コード変更なし）**:
   - `target/release/soda` および `target/release/soda-desktop-assistant` をそのまま用い、まず `cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant` で既存単体試験の通過を確認する（実機検証で不具合が出た場合のみ別途修正する）。
2. **実機 WSLg E2E 検証スクリプト `scripts/smoke_wsl_desktop_assistant.py`**:
   - 既存 `scripts/desktop_accessibility.py` および `scripts/smoke_wsl_desktop_webview.py` の `start_soda`/`http_json` ヘルパーを再利用し、実機 WSLg（`dbus-run-session` + `DISPLAY=:0` + `GDK_BACKEND=x11` + `NO_AT_BRIDGE=0`）で実行する。
   - **前提・隔離**:
     - `DISPLAY` および `WSL_INTEROP or WSL_DISTRO_NAME` の存在をアサートする。
     - `soda` と `soda-desktop-assistant` の双方へ隔離した一時ディレクトリ（`umask 077`, `0700`）の `HOME`・`XDG_CONFIG_HOME`・`XDG_STATE_HOME`・`XDG_DATA_HOME` を設定し、実ユーザーの設定や資格情報を一切変更しない。
     - 未認証 `POST /api/v1/workspaces` → HTTP `401` を確認する。
   - **7 画面の実機 WSLg AT-SPI 観測・接続完了検証・通常閉鎖**:
     - 隔離 `soda` にワークスペース＋bash PTY ペイン（`workspace_id`, `pane_id`, `run_id`）を作成し、認証済み `SODA_SESSION` を `soda-desktop-assistant` のサーバー接続型 4 画面へ渡す。
     - 以下の全 7 画面を順次起動し、各ウィンドウの正確なタイトル・主要操作部品・（サーバー接続型 4 画面では）接続完了状態を AT-SPI 条件待機で観測し、`"閉じる"` ボタンの `do_action(0)` による通常終了（exit `0`）を確認する:
       1. `portrait` → タイトル `"操舵室の立ち絵"`・`"閉じる"`
       2. `portrait --live --url <URL>` → タイトル `"操舵室の立ち絵"`・`"立ち絵の状態"` ノードの `Atspi.Text.get_text` で接続完了後の状態（`"担当がいません"` 等、`not in ("接続中", "認証が必要です", "接続が切断されました")`）を確認・`"閉じる"`
       3. `settings` → タイトル `"操舵室の設定"`・`"閉じる"`
       4. `notices --url <URL> --workspace <W>` → タイトル `"操舵室の待機通知"`・`"入力待ち 0件"` 出現かつ `"接続中"`/`"認証が必要です"`/`"接続が切断されました"` 不在・`"閉じる"`
       5. `conversation --url <URL> --workspace <W> --pane <P> --run <R>` → タイトル `"操舵室の会話"`・`"現在の会話はありません"` 出現かつ `"接続中"`/`"会話を取得中"`/`"認証が必要です"`/`"接続が切断されました"`/`"指定した実行の会話を取得できませんでした"` 不在・`"閉じる"`
       6. `reminders --url <URL>` → タイトル `"リマインダー"`・スナップショット読込後の `"予約"`・`"届いたお知らせ"`・`"新しい予約"`（`SENSITIVE`）および定常状態 `"接続中"` を確認し、エラー文言（`"認証が失効しました"`/`"接続できません"`/`"現在の一覧を確認できません"` を含むノード）が不在であること・`"閉じる"`
       7. `screenshot` → タイトル `"操舵室のスクリーンショット"`・`"取得"`・`"閉じる"`
     - 全 7 画面終了後、`GET /api/v1/panes/{pane_id}/status` で同一 `run_id` かつ `status == "running"` を確認する。
3. **文書・台帳同期**:
   - `docs/desktop-assistant.md` に `soda-desktop-assistant` の WSL2 + WSLg 提供水準（`GDK_BACKEND=x11` on `DISPLAY=:0` での 7 画面対応、既検証の隔離 Linux X11 環境との区別、WSLg Wayland 非対応）を追記する。
   - `docs/migration/progress.json`（`T10.01.linux-wsl` のみ `accepted`、残余 `T10.01.*`・`T10.03`・ベースライン不変）・`docs/migration/progress.md`・親 `tasks.md` を同期する。

## AC 対応
- AC1: `cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant`
- AC2: 実機 WSLg `DISPLAY=:0` での `scripts/smoke_wsl_desktop_assistant.py` 実行（未認証 401・隔離 `HOME`/`XDG_*`・7 画面 AT-SPI＋接続型 4 画面接続完了＋`"閉じる"` exit `0`・サーバー PTY 継続）
- AC3: `docs/desktop-assistant.md` への WSLg 提供水準追記
- AC4: `./scripts/aidev smoke`（17/17 本）通過
- AC5: `docs/migration/progress.{json,md}`・親 `tasks.md` 同期と `migration-progress.py --check --previous`
