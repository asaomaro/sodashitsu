# タスク一覧: WSLg 専用窓での拡張メインアプリ承認・操作・失効の正式受入（T7.14.linux-wsl）

## 変更と検証の対応
- 変更対象: `scripts/smoke_wsl_extension_webview.py`（新規）、`docs/desktop-assistant.md`、`docs/migration/progress.json`、`docs/migration/progress.md`、`.aidev/works/20261115-native-sodashitsu/tasks.md`（製品バイナリーの再ビルドは WSL 固有不具合が発覚した場合のみ）。
- 壊れ得る利用操作: WSL2 + WSLg `soda-desktop-webview` での拡張登録・承認・操作・再ログイン・無効化失効・通常閉鎖・別セッション実 PTY 継続、および既存 17 本の標準スモーク。

## タスク
- [x] T1: `scripts/smoke_wsl_extension_webview.py` の実装および WSL2 物理 X11 対話 E2E（`--mode xvfb`）確認
      AC: AC1
      検証: `PATH="$PWD/.git/aidev-notification-fixtures/gui/usr/bin:$PATH" xvfb-run -a -s "-screen 0 1280x900x24" dbus-run-session -- python3 scripts/smoke_wsl_extension_webview.py --mode xvfb` を実 `WSL_INTEROP`/`WSL_DISTRO_NAME` 下で実行し、未認証 401・Rust 拡張＆Node.js JS 拡張の承認前未起動→承認→実 X11 ログイン・操作（0→1）→通常閉鎖＆別セッション実 PTY 継続＆再ログイン状態維持（1）→無効化失効（旧 run アクション 404/409＋UI/API 反映）→通常閉鎖・WebKit 子プロセス全回収を確認する。
- [x] T2: 実機 WSLg `DISPLAY=:0` での `soda-desktop-webview` 起動・通常閉鎖・拡張/PTY 継続確認（`--mode wslg`）
      AC: AC2
      検証: `GDK_BACKEND=x11 NO_AT_BRIDGE=0 dbus-run-session -- python3 scripts/smoke_wsl_extension_webview.py --mode wslg` を実行し、承認済み拡張を持つ隔離 `soda` に対する `"操舵室 WebView"` の起動・AT-SPI 観測・`"閉じる"` による exit `0`・WebKit 子プロセス全回収および閉鎖後の承認済み拡張・サーバー実 PTY 継続を確認する。
- [x] T3: `docs/desktop-assistant.md` への WSLg 拡張専用窓対応の追記
      AC: AC3
      検証: `docs/desktop-assistant.md` に WSL2 + WSLg（`GDK_BACKEND=x11`）での拡張専用窓対応（Rust・Node.js JS、既検証 Linux WebKitGTK 環境との区別、WSLg ネイティブ Wayland `GDK_BACKEND=wayland` 非対応境界）を追記する。
- [x] T4: 標準スモーク（17/17 本）による退行確認
      AC: AC4
      検証: `./scripts/aidev smoke` を実行し 17/17 本全通過を確認する。
- [x] T5: 進捗台帳・親台帳同期、証跡記録、独立レビューおよび着地（ローカルコミット・push・`main` マージ＆push）
      AC: AC5
      検証: `docs/migration/progress.json`（`T7.14.linux-wsl` のみ `accepted`、`note`・重み・残余 `T7.14.*` は不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過させ、`test-result.md`・`decisions.md` を記録して独立 cross レビュー・fresh final レビュー通過後に着地する。
