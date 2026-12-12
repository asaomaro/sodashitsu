# タスク分解: WSLg 上での WebView と専用窓の実機確認・正式受入（T10.02.wsl）

## タスク
- [x] T1: `soda-desktop-webview` 既存単体試験（`--release --locked`）の確認
      AC: AC1
      検証: `cargo test --release --locked -p sodashitsu-desktop-assistant --features native-webview --bin soda-desktop-webview` を実行し全通過を `test-result.md` へ記録する。
- [x] T2: 実機 WSLg E2E 検証スクリプト `scripts/smoke_wsl_desktop_webview.py` の作成・実機実行
      AC: AC2
      検証: 既存 `scripts/desktop_accessibility.py`・`scripts/smoke_desktop_webview.py` の AT-SPI / X11 ヘルパーを再利用して `scripts/smoke_wsl_desktop_webview.py` を作成し、実機 WSLg（`dbus-run-session`＋`DISPLAY=:0`＋`GDK_BACKEND=x11`＋`NO_AT_BRIDGE=0`）で実行して (a) 未認証 401、(b) `"操舵室 WebView"` 同一オリジン遷移＋`window.ipc` 非公開＋別オリジン／リダイレクト／ポップアップ拒否＋通常閉鎖 exit `0`、(c) 隔離 `soda` 通常 WebView 窓での実 X11 ログイン・実 X11 端末入力→実 PTY 実行・`xclip` 実 PNG の `"画像を貼り付け"` 経由による `POST /api/v1/panes/{id}/clipboard-image` 保存＆同一実 PTY へのパス入力・`"閉じる"` による exit `0`＋WebKit 子プロセス全回収＋サーバー PTY 継続、(d) 固定 run 専用窓（`"エージェント端末 WebView"`）の起動・実 X11 ログイン・指定同一 run 実 PTY への入力到達・`"閉じる"` による exit `0`＋WebKit 子プロセス全回収＋サーバー PTY 継続を確認する。
- [x] T3: `docs/desktop-assistant.md`・進捗台帳・親台帳同期および独立横断点検（`cross`）
      AC: AC3, AC4, AC5
      検証: `docs/desktop-assistant.md` に WSLg 提供水準（`GDK_BACKEND=x11`・`xclip` 画像貼付・通常窓／固定 run 専用窓・WSLg Wayland 制限）を記載し、`docs/migration/progress.json`（`T10.02.wsl` のみ `accepted`、残余段階とベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期して `python3 scripts/migration-progress.py --check --previous <prev>` を通過させる。`decisions.md`・`test-result.md` を記録し、独立 `cross` 点検で `FINDINGS: 0` を確認する（`./scripts/aidev smoke` 17/17 本は `test` 工程で 1 回のみ正式実行する）。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `crates/tui/src/clipboard.rs` | WSL ローカル X11 画像貼付（SSH・WSL Wayland 拒否維持） | `cargo test --release --locked -p sodashitsu-tui --lib -- clipboard`、`soda-desktop-webview` 再ビルド＋`smoke_wsl_desktop_webview.py` |
| `scripts/smoke_wsl_desktop_webview.py` | WSLg 通常 WebView 窓／固定 run 専用窓のログイン・実入力・`xclip` 画像貼付・通常閉鎖・子プロセス回収 | `xvfb-run ... dbus-run-session -- python3 scripts/smoke_wsl_desktop_webview.py` |
| `docs/desktop-assistant.md`・`docs/migration/progress.{json,md}`・親台帳 | WSLg 提供水準仕様・進捗集計・ベースライン定義整合 | `python3 scripts/migration-progress.py --check --previous <prev>`、`./scripts/aidev smoke` |
