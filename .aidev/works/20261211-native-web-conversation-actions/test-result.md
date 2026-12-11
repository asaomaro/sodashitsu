# 検証結果: 残る会話・エージェント画面操作の正式受入（T13.03.conversation-actions）

## 対象・固定バイナリ
- 基準 HEAD: `5356e254`（`main`）→ 作業ブランチ `feature/native-web-conversation-actions`
- 製品コード変更: なし（既存採用済み Vue・`soda`・`sodactl` で全項目通過）
- 新規 E2E スモーク: `scripts/smoke_web_conversation_actions.mjs`（`.aidev/config.yml` `smokeCommands` 登録、計 15 本）
- 固定 release バイナリ SHA-256:
  - `target/release/soda`: `2b23be4ec4ac401bea9337d2c0ecb74e630c5ffa8b838f86879e4c1906788b3e`
  - `target/release/sodactl`: `26c8b12567d06b0700578feb0f4bc7231354ddb7878a60aab79283685b427d03`

## 実行結果
1. **T1: 対象 Vitest 単体試験 6 ファイル（AC1）**:
   - コマンド: `cd web && npx vitest run tests/agent-conversation.test.ts tests/agent-subagents.test.ts tests/agent-history.test.ts tests/agent-observation.test.ts tests/agent-display.test.ts tests/session-tools.test.ts`
   - 結果: exit 0（`Test Files 6 passed (6)`, `Tests 34 passed (34)`, `Duration 378ms`）
2. **T2: 実 Chromium E2E スモーク `scripts/smoke_web_conversation_actions.mjs`（AC2, AC3）**:
   - コマンド: `node scripts/smoke_web_conversation_actions.mjs`
   - 結果: exit 0（所要 21s）
   - 出力: `ok web conversation actions smoke (unauth=401, smoke-agent rename+SubagentStart/Stop->SubagentListDialog, Statusline+Usage popover+Escape auto-focus+same-pane PTY, pageErrors=0, legacy=0)`
3. **T3: 進捗台帳整合チェック（AC5）**:
   - コマンド: `python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json`
   - 結果: exit 0（`OK: 受入重み 57.66/67 (86.1%）、完全受入 47/67 (70.1%)。行内訳: 完全 47、部分 19、未受入 1。段階: 受入済み 158/225 件`、前回 **57.58/67 (85.9%)・157/225** から `+1/12` 増加、ベースライン定義および `T13.03.remote-operations` 不変）。
4. **全体スモーク（`./scripts/aidev smoke`、AC4、15/15 本）**:
   - コマンド: `./scripts/aidev smoke`
   - 結果: exit 0（`smoke: pass (exit 0, 15 本)`、所要 3m31s、`migration-progress.py --check` / web 7本（`smoke_web_conversation_actions.mjs` の非空虚 `SubagentStart`→`SubagentStop` サイドバー遷移・`PaneInfoPopover` Escape フォーカス復帰を含む） / workspace_organization / additional_agents / state_schema_boundary / sodactl_command_contract / no_initial_migration / claude_completion / `--graph-cli` すべて通過）。
