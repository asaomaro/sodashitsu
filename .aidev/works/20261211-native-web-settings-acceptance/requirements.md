# 要件定義: Web 端末・表示・接続・エージェント・通知設定の正式受入（T13.02.terminal-settings / T13.02.agent-settings）

## 目的
`docs/migration/progress.json` の未受入段階 `T13.02.terminal-settings`（端末・表示・接続に関する残る設定を使う）および `T13.02.agent-settings`（エージェント・通知・関連機能の残る設定を使う）について、採用済み Vue（`SettingsDialog.vue` ほか、組込み release `soda` 配信）の契約単体試験と実 Chromium ブラウザ E2E スモークで設定の描画・変更・保存・リロード後復元を検証し正式受入する。

## スコープ
- 対象:
  1. Web 設定・通知・表示設定・端末ファイル設定関連の Vitest 契約単体試験の再確認。
  2. 固定 release バイナリー（`target/release/soda`）＋実 Chromium（Playwright）による隔離 E2E スモーク `scripts/smoke_web_settings.mjs` の作成と `.aidev/config.yml` `smokeCommands` 登録（`.aidev/conventions/e2e-observe-browser.md` 準拠: 実ブラウザ・`pageerror` 0・レガシー URL 要求 0）:
     - **端末・表示・接続設定（`T13.02.terminal-settings`）**: 設定ダイアログ（`SettingsDialog`）の「テーマ」「表示」「端末」および接続／ログイン設定セクションが描画され、テーマ設定（ライト／ダーク切替）および端末・表示設定の項目を変更・保存し、ページリロード後も設定値および DOM 反映（テーマ属性等）が復元され、実 PTY 入力が継続できることを確認する。
     - **エージェント・通知・関連機能設定（`T13.02.agent-settings`）**: 設定ダイアログの「通知」「エージェント連携」セクションが描画され、通知設定のトグル変更・保存がページリロード後も復元され、「エージェント連携」セクションが実サーバ（`agent_integrations_status`）由来のエージェント一覧を表示して `pageerror` 0・レガシー URL 要求 0 であることを確認する。
  3. `docs/migration/progress.json`（`T13.02.terminal-settings`・`T13.02.agent-settings` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` の同期。
- 非対象（残差として明記）:
  - 残る追加質問形式・画面間質問操作（`T13.02.extended-questions`）は別段階として `remaining` を維持する。
  - OS ネイティブ通知権限ダイアログの実許可や実外部音声合成バイナリー実行、および利用者承認待ち候補画面（`WorkInspection` / `RegistrationEditor`）の本採用は非対象。

## 受け入れ基準
- [ ] AC1: Web 設定・通知・表示設定・端末ファイル設定関連の Vitest 契約単体試験が `pnpm --dir web exec vitest run ...` で全通過している。
- [ ] AC2: 隔離 release `soda` ＋実 Chromium（`scripts/smoke_web_settings.mjs`）で、設定ダイアログの「テーマ」「表示」「端末」および接続／ログイン設定セクションが描画され、テーマおよび表示／端末設定の変更がページリロード後も復元・反映され、設定変更・リロード後も実 PTY 入力できる。
- [ ] AC3: 隔離 release `soda` ＋実 Chromium（`scripts/smoke_web_settings.mjs`）で、設定ダイアログの「通知」「エージェント連携」セクションが描画され、通知設定の変更がページリロード後も復元され、「エージェント連携」セクションに実サーバ由来のエージェント状態が表示され、`pageerror` 0・レガシー URL 要求 0 である。
- [ ] AC4: `scripts/smoke_web_settings.mjs` を `.aidev/config.yml` `smokeCommands` に登録し `./scripts/aidev smoke`（9/9 本）が全通過する。
- [ ] AC5: `docs/migration/progress.json`（`T13.02.terminal-settings`・`T13.02.agent-settings` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous` を通過する。
