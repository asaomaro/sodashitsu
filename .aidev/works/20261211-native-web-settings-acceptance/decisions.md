# 判断ログ（autonomous）: Web 端末・表示・接続・エージェント・通知設定の正式受入（T13.02.terminal-settings / T13.02.agent-settings）

## D1: 採用済み Vue `SettingsDialog` の実ブラウザ E2E による正式受入
- 判断: `SettingsDialog.vue` はすでにテーマ・表示・端末・ログイン／接続・通知・エージェント連携の全現行設定が組込み release `soda` に結線済みのため、製品コード変更を行わず、Vitest 10 ファイル 61 試験と実 Chromium E2E スモーク（`scripts/smoke_web_settings.mjs`）で `T13.02.terminal-settings`・`T13.02.agent-settings` を正式受入する。
- 根拠: `AGENTS.md` および `.aidev/conventions/e2e-observe-browser.md`。

## D2: 進捗台帳ベースライン維持と残差分離
- 判断: `docs/migration/progress.json` はベースライン定義（`note`・`legacyStatus`・`weight`）を変更せず、`T13.02.terminal-settings`・`T13.02.agent-settings` の `status`・`evidence`・`progressNote` のみ更新し、`T13.02.extended-questions` は `remaining` を維持する。
- 根拠: `AGENTS.md`。
