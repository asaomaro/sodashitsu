# タスク分解: WSLg 上でのネイティブデスクトップ表示の実機確認・正式受入（T10.01.linux-wsl）

## タスク
- [x] T1: `soda-desktop-assistant` 既存単体試験（`--release --locked --features native-ui`）の確認
      AC: AC1
      検証: `cargo test --release --locked -p sodashitsu-desktop-assistant --features native-ui --bin soda-desktop-assistant` を実行し全通過を `test-result.md` へ記録する。
- [x] T2: 実機 WSLg E2E 検証スクリプト `scripts/smoke_wsl_desktop_assistant.py` の作成・実機実行
      AC: AC2
      検証: 既存 `scripts/desktop_accessibility.py`・`scripts/smoke_wsl_desktop_webview.py` のヘルパーを再利用して `scripts/smoke_wsl_desktop_assistant.py` を作成し、実機 WSLg（`dbus-run-session`＋`DISPLAY=:0`＋`GDK_BACKEND=x11`＋`NO_AT_BRIDGE=0`＋実 `WSL_INTEROP`/`WSL_DISTRO_NAME`＋隔離 `HOME`/`XDG_*` `0700`）で実行して、未認証 401、全 7 ネイティブ GTK 画面（`portrait`・`portrait --live`・`settings`・`notices`・`conversation`・`reminders`・`screenshot`）の実ウィンドウ AT-SPI 観測・サーバー接続型 4 画面の接続完了状態確認・全 7 画面の `"閉じる"` による通常終了（exit `0`）・サーバーおよび対象同一 run PTY 継続を確認する。
- [x] T3: `docs/desktop-assistant.md`・進捗台帳・親台帳同期および独立横断点検（`cross`）
      AC: AC3, AC4, AC5
      検証: `docs/desktop-assistant.md` に `soda-desktop-assistant` の WSLg 提供水準（`GDK_BACKEND=x11`・7 画面対応・既検証 Linux X11 環境との区別・WSLg Wayland 制限）を記載し、`docs/migration/progress.json`（`T10.01.linux-wsl` のみ `accepted`、残余 `T10.01.*`・`T10.03`・ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期して `python3 scripts/migration-progress.py --check --previous <prev>` を通過させる。`decisions.md`・`test-result.md` を記録し、独立 `cross` 点検で `FINDINGS: 0` を確認する（`./scripts/aidev smoke` 17/17 本は `test` 工程で 1 回のみ正式実行する）。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `scripts/smoke_wsl_desktop_assistant.py` | WSLg 上の `soda-desktop-assistant` 7 画面起動・認証済みサーバー接続・通常閉鎖・PTY 継続 | `dbus-run-session -- python3 scripts/smoke_wsl_desktop_assistant.py` |
| `docs/desktop-assistant.md`・`docs/migration/progress.{json,md}`・親台帳 | WSLg 提供水準仕様・進捗集計・ベースライン定義整合 | `python3 scripts/migration-progress.py --check --previous <prev>`、`./scripts/aidev smoke` |
