# タスク計画: Windowsの専用窓で拡張を使う（T7.14.windows）

## タスク
- [x] T1: Windows 11 実機拡張 WebView スモークスクリプト作成と検証実行
      AC: AC1, AC2, AC3, AC4
      対象: `scripts/win_cdp_extension_driver.mjs`, `scripts/smoke_windows_extension_webview.py`
      検証: 隔離 `soda` と Windows 11 実機 `soda-desktop-webview.exe`（WebView2）に対して、未認証 401（`GET /api/v1/extensions`, `POST /api/v1/extensions/reload`）、Rust 拡張・Node.js JS 拡張それぞれの承認前未起動（`decision == "pending"`, `run_id is None`）、承認後 `run_id` 発行・ログイン・拡張アプリタブ表示・`"SDK app count 0"`→`"増やす"`→`"SDK app count 1"`（`pageErrors == 0`）、`WM_CLOSE`（exit 0）後の PTY・拡張 `run_id` 継続、同一 `WEBVIEW2_USER_DATA_FOLDER` 再起動時のインプライベート再ログインと `"SDK app count 1"` 状態維持、無効化による `run_id == None`・UI から `"増やす"` 消滅・旧 `run_id` に対する `POST /api/v1/displays/action` の HTTP 404/409 拒否、最終 `WM_CLOSE`（exit 0）後のサーバー・PTY 継続を実機実行で検証する。
- [x] T2: ドキュメント更新・標準スモーク・台帳同期と独立最終レビュー
      AC: AC5
      対象: `docs/desktop-assistant.md`, `docs/migration/progress.json`, `docs/migration/progress.md`, `.aidev/works/20261115-native-sodashitsu/tasks.md`, `.aidev/works/20261212-native-windows-extension-webview/test-result.md`, `.aidev/works/20261212-native-windows-extension-webview/review.md`
      検証: `docs/desktop-assistant.md` に Windows 11 WebView2 での拡張専用窓対応範囲と実機検証コマンドを追記し、独立最終レビュー通過後に `T7.14.windows` を `accepted` に同期、`python3 scripts/migration-progress.py --check --previous <prev>`・`./scripts/aidev smoke`・`./scripts/aidev verify --strict` を通して `main` へマージ・push する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `scripts/win_cdp_extension_driver.mjs`・`scripts/smoke_windows_extension_webview.py` | Windows 11 WebView2 での Rust/Node.js 拡張の承認・UI 操作・状態維持・失効・終了 | `python3 scripts/smoke_windows_extension_webview.py` |
| `docs/desktop-assistant.md`・`docs/migration/progress.{json,md}`・親台帳 | Windows WebView2 拡張仕様・進捗集計・標準スモーク整合 | `python3 scripts/migration-progress.py --check --previous <prev>`、`./scripts/aidev smoke`、`./scripts/aidev verify --strict` |
