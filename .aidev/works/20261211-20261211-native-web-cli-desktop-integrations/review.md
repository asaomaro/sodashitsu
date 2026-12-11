# レビュー記録: 残る CLI・デスクトップとの画面連携の正式受入（T13.04.cli-desktop-integrations）

## タスク点検ログ
- `cross` R1（独立 `research` サブエージェント）: `FINDINGS: 0`（文書・E2E スモーク・`.aidev/config.yml` 13 本・進捗台帳／親台帳・製品コード無変更境界すべて整合）。

## 独立最終レビュー
- レビュアー: 独立 `research` サブエージェント（`T13.04-CLI Fresh Final Reviewer`、fresh context）
- 判定: **APPROVE**（`FINDINGS: 1`、must 0 / should 0 / nit 1）
- 確認事項:
  - `crates/`・`web/` 無変更、`WorkInspection`/`RegistrationEditor` 不採用、レガシー移行／互換コード非導入を確認。
  - `scripts/smoke_web_cli_desktop_integrations.mjs`: 隔離 `0700`/`umask(0o077)`・`SODA_*`/`DISPLAY`/`WAYLAND_DISPLAY` 除去・`finally` 清掃・`.aidev/conventions/e2e-observe-browser.md` 準拠（ブラウザー受信 WS フレーム＋可視 DOM＋`document.activeElement`＋条件待機、`waitForTimeout` なし）で、未認証 401・`sodactl ask`（成果物／コード選択肢→回答返却→フォーカス／PTY エコー）・`sodactl display set|close`（grip／iframe 描画→閉鎖→フォーカス／PTY エコー）・`SettingsDialog`（通知音／拡張→`Escape` フォーカス／PTY エコー）・`pageErrors=0`・`legacy=0` を実証。
  - Vitest 8/8（108 試験）・固定 release バイナリ SHA・`./scripts/aidev smoke` 13/13・`docs/migration/progress.{json,md}`（`57.44/67 = 85.7%`、`156/225`、`T13.04` `7/9`、`T13.04.windows`/`T13.04.macos` 維持）・親台帳がすべて整合。
  - `[nit]`（非ブロッキング）: `scripts/smoke_web_cli_desktop_integrations.mjs` L215–216 の `artifactPath` は未使用の一時ファイル書込み（`finally` で削除され、インライン成果物・コード選択肢プレビューは検証済み）。
