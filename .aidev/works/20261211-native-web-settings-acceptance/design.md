# 仕様設計: Web 端末・表示・接続・エージェント・通知設定の正式受入（T13.02.terminal-settings / T13.02.agent-settings）

## 方針
採用済み Vue（`SettingsDialog.vue`・`LoginSettings.vue`・`AgentToolsSettings.vue`・`ExtensionSettings.vue` ほか）はすでに組込み release `soda` の現行 API（`web_preferences`・`agent_integrations_status`・`login_settings` 等）に結線されている。本 work では製品コードへ不要な設定画面を追加せず、既存 Vitest 契約単体試験と実 Chromium＋隔離 release `soda` による E2E スモーク `scripts/smoke_web_settings.mjs` で AC1〜AC5 を検証し、進捗台帳を同期する。

## AC ごとの検証設計

### AC1: Web 設定・通知・表示・端末ファイル Vitest 単体試験
- `pnpm --dir web exec vitest run tests/native-notification-controller.test.ts tests/native-notification-store.test.ts tests/notification-delivery.test.ts tests/notification-history.test.ts tests/notification-summary.test.ts tests/notifications.test.ts tests/terminal-file-api.test.ts tests/terminal-file-link-controller.test.ts tests/terminal-file-links.test.ts tests/display-layout.test.ts` を実行し全通過を確認する。

### AC2: 端末・表示・接続設定 E2E（`scripts/smoke_web_settings.mjs`）
- 隔離 `0700` 一時ディレクトリ（`HOME`・`XDG_*`・`SODA_STATE`、`SODA_*` / `DISPLAY` / `WAYLAND_DISPLAY` 除去）で固定 release `target/release/soda` を起動し、実 Chromium でログイン・ワークスペース作成後にメニュー（`button[data-sidebar-act="menu"]` → `[role="menuitem"]:has-text("設定")`）から `SettingsDialog` を開く。
- 見出し「テーマ」「表示」「端末」およびログイン／接続設定領域が描画されていることを確認する。
- テーマ設定（例: ライトテーマ選択）および表示／端末設定のチェックボックス／選択項目を変更し、ダイアログを閉じて `document.documentElement` のテーマ反映を確認する。
- `page.reload()` 後に `document.documentElement` のテーマ属性／反映が復元されていることを確認し、再度 `SettingsDialog` を開いて変更したテーマおよび表示／端末設定が復元されていること、ダイアログを閉じて実 PTY へコマンドを実行し出力ファイル生成を確認する。

### AC3: エージェント・通知設定 E2E（`scripts/smoke_web_settings.mjs`）
- 同じ `SettingsDialog` で見出し「通知」「エージェント連携」が描画されていることを確認する。
- 「通知」セクション内のチェックボックス／トグル設定を変更し、リロード後に同じチェック状態が復元されていることを確認する。
- 「エージェント連携」セクションに実サーバ（`agent_integrations_status`）由来のエージェント一覧（`Claude` / `Codex` 等）が表示されていることを確認する。
- 全手順を通じて `pageerror` 0 件・レガシー URL 要求（`/api/login`・`/api/session`・`/api/login-settings`・`/ws`）0 件であることを確認する。

### AC4: スモーク登録
- `.aidev/config.yml` の `smokeCommands` へ `node scripts/smoke_web_settings.mjs` を追加し、`./scripts/aidev smoke`（9/9 本）全通過を確認する。

### AC5: 進捗台帳同期
- `docs/migration/progress.json` の `T13.02.terminal-settings` および `T13.02.agent-settings` を `status: "accepted"` へ更新（ベースライン `note`・`legacyStatus`・`weight` 不変更、`evidence`・`progressNote` 更新）、`docs/migration/progress.md` 再生成、親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` の `T13.02` 行更新、`python3 scripts/migration-progress.py --check --previous` 通過を確認する。

## 受け入れ基準との対応
- AC1: Web 通知・表示・端末ファイル設定 Vitest 10 ファイルの全通過。
- AC2: `scripts/smoke_web_settings.mjs` による「テーマ」「表示」「端末」・接続／ログイン設定描画、テーマ／表示・端末設定変更とリロード後復元・DOM 反映・実 PTY 入力確認。
- AC3: `scripts/smoke_web_settings.mjs` による「通知」「エージェント連携」描画、通知設定変更のリロード後復元、実サーバ由来エージェント状態表示、`pageerror=0`・`legacyRequests=0` 確認。
- AC4: `.aidev/config.yml` 登録と `./scripts/aidev smoke`（9/9 本）全通過。
- AC5: `docs/migration/progress.{json,md}`・親台帳同期および `migration-progress.py --check --previous` 通過。
