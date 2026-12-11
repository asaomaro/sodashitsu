# 検証結果: 残る CLI・デスクトップとの画面連携の正式受入（T13.04.cli-desktop-integrations）

## 対象・固定バイナリ
- 基準 HEAD: `b326c246`（`main`）→ 作業ブランチ `feature/native-web-cli-desktop-integrations`
- 製品コード変更: なし（既存採用済み Vue・`soda`・`sodactl` で全項目通過）
- 新規 E2E スモーク: `scripts/smoke_web_cli_desktop_integrations.mjs`（`.aidev/config.yml` `smokeCommands` 登録、計 13 本）
- 固定 release バイナリ SHA-256:
  - `target/release/soda`: `2b23be4ec4ac401bea9337d2c0ecb74e630c5ffa8b838f86879e4c1906788b3e`
  - `target/release/sodactl`: `26c8b12567d06b0700578feb0f4bc7231354ddb7878a60aab79283685b427d03`

## 実行結果
1. **T1: 対象 Vitest 単体試験 8 ファイル（AC1）**:
   - コマンド: `cd web && npx vitest run tests/pane-questions.test.ts tests/question-screen.test.ts tests/question-artifact-frame.test.ts tests/display-client.test.ts tests/display-focus.test.ts tests/displays.test.ts tests/extensions.test.ts tests/extension-packages.test.ts`
   - 結果: exit 0（`Test Files 8 passed (8)`, `Tests 108 passed (108)`, `Duration 2.45s`）
2. **T2: 実 Chromium E2E スモーク `scripts/smoke_web_cli_desktop_integrations.mjs`（AC2, AC3）**:
   - コマンド: `node scripts/smoke_web_cli_desktop_integrations.mjs`
   - 結果: exit 0
   - 出力: `ok web cli desktop integrations smoke (unauth=401, sodactl ask+artifact->browser answer+focus+PTY, sodactl display set/close+focus+PTY, Settings sound/ext+Escape focus+PTY, pageErrors=0, legacy=0)`
3. **T3: 進捗台帳整合チェック（AC5）**:
   - コマンド: `python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json`
   - 結果: exit 0（`OK: 受入重み 57.44/67 (85.7%）、完全受入 46/67 (68.7%)。行内訳: 完全 46、部分 20、未受入 1。段階: 受入済み 156/225 件`、前回 **57.33/67 (85.6%)・155/225** から `+1/9` 増加、ベースライン定義および `T13.04.windows`/`T13.04.macos` 不変）。
4. **全体スモーク（`./scripts/aidev smoke`、AC4、13/13 本）**:
   - コマンド: `./scripts/aidev smoke`
   - 結果: exit 0（`smoke: pass (exit 0, 13 本)`、所要 2m30s、`migration-progress.py --check` / web 5本（`smoke_web_cli_desktop_integrations.mjs` の `Smoke Artifact Text`・`#settings-extensions` 検証を含む） / workspace_organization / additional_agents / state_schema_boundary / sodactl_command_contract / no_initial_migration / claude_completion / `--graph-cli` すべて通過）。
