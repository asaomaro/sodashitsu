# レビュー結果: Windowsの専用窓で拡張を使う（T7.14.windows）

- 実施者: 独立最終レビュー（fresh context `9b629b53-0fe3-413c-961d-1cc23cdf4f03`）
- 判定: **APPROVED**
- 指摘件数: **FINDINGS: 0**（MUST: 0 / SHOULD: 0 / NIT: 2）

## 確認項目
- AC1〜AC4: 未認証 401、Rust 拡張・Node.js JS 拡張の承認前 `pending`/`run_id=None`、承認後 `soda-desktop-webview.exe`（`"操舵室 WebView"`）でのサンドボックス iframe（OOPIF）実ポインター操作（`Input.dispatchMouseEvent`, `ev.isTrusted === true`）による `0→1` 更新（HTTP 202, `pageErrors == []`）、`WM_CLOSE`（exit 0）と PTY/拡張 `run_id` 継続、同一 `WEBVIEW2_USER_DATA_FOLDER` 再起動時のインプライベート再ログインと永続状態 `1` 維持、無効化時の `run_id == None`・UI ボタン消滅・新規 `operation_id` による旧 run `POST /api/v1/displays/action` HTTP 404 拒否、最終 `WM_CLOSE` 後のサーバー・PTY 継続を確認。
- AC5: `docs/desktop-assistant.md` 追記、`docs/migration/progress.json` の `T7.14.windows` のみ `accepted` 化（`T7.14.conversation`/`notification`/`macos` 不変）、`docs/migration/progress.md`・親台帳同期、`migration-progress.py --check --previous`（`59.27/67 → 59.44/67`）および `aidev smoke`（17/17 PASS）を確認。
- セキュリティ境界: `crates/` 無変更、`with_incognito(true)`・`with_devtools(false)`・ナビゲーション/新規窓/権限拒否を維持、ローカルユーザー名・固定パスなし。

## NIT（非ブロッキング）
1. `scripts/smoke_windows_extension_webview.py` の `ExitStack.callback` 登録順（`server_close` を先、`shutdown` を後にすると LIFO 順でより整理される）。
2. `review.md` 記録・承認後に `./scripts/aidev verify --strict` を最終実行すること（実行済み）。
