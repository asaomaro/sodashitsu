# 検証結果: Claude Code 完了通知・run 交代境界の正式受入（T8.17.claude-completion）

## 対象・固定バイナリ
- 基準 HEAD: `a159c813`（`main`）→ 作業ブランチ `feature/native-claude-completion-acceptance`
- 製品変更: `crates/server/src/runtime/panes/hub.rs`（Claude `CompletionScope` の `auto_update` 限定ゲート解除および `begin_completed` の `Kind::Codex | Kind::Claude` 拡張、不要な `auto_enabled` 束縛除去）
- 新規スモーク: `scripts/smoke_claude_completion.py`（`.aidev/config.yml` `smokeCommands` 登録、計 12 本）
- 固定 release バイナリ SHA-256:
  - `target/release/soda`: `2b23be4ec4ac401bea9337d2c0ecb74e630c5ffa8b838f86879e4c1906788b3e`
  - `target/release/sodactl`: `26c8b12567d06b0700578feb0f4bc7231354ddb7878a60aab79283685b427d03`

## 負対照（修正前）
- 修正前の `target/release/soda` に対し実 PTY 上で Claude `SessionStart` → `UserPromptSubmit` → `Stop` を送信したところ、`slot.notices.begin_completed` が `Kind::Codex` 限定だったため `notification_inbox_subscribe` の結果が `inbox=[]` となり完了通知が生成されないことを確認した。

## 実行結果
1. **フォーマット検査（`hub.rs`）**:
   - コマンド: `rustfmt --edition 2024 --config skip_children=true --check crates/server/src/runtime/panes/hub.rs`
   - 結果: exit 0
2. **T1: `sodactl --test agent_hook`（AC1）**:
   - コマンド: `umask 077 && CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodactl --test agent_hook`
   - 結果: exit 0（`5 passed; 0 failed`）
3. **`sodashitsu-server` 完了通知・候補関連単体試験（回帰確認）**:
   - コマンド: `target/release/build/sodashitsu-server/2b0e693d0eaa80f1/out/sodashitsu_server-2b0e693d0eaa80f1 completion`
   - 結果: exit 0（`29 passed; 0 failed`、`only_confirmed_completion_consumes_matching_submit`・`physical_foreground_reports_create_candidate_and_unproven_continuation_cancels_it` 等すべて通過）
4. **T2: 実 PTY スモーク `scripts/smoke_claude_completion.py`（AC2, AC3, AC4）**:
   - コマンド: `python3 scripts/smoke_claude_completion.py`
   - 結果: exit 0
   - 出力: `ok claude completion smoke (WS unauth=401, malformed Stop x2 non-fabricated, valid Stop kind=completed + reconnect notice_id retained, pane restart run1/run2 isolated)`
5. **T3: 進捗台帳整合チェック（AC5）**:
   - コマンド: `python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json`
   - 結果: exit 0（`OK: 受入重み 57.33/67 (85.6%）、完全受入 46/67 (68.7%)。行内訳: 完全 46、部分 20、未受入 1。段階: 受入済み 155/225 件`、前回 **57.22/67 (85.4%)・154/225** から `+1/9` 増加、ベースライン定義不変）。
6. **全体スモーク（`./scripts/aidev smoke`、AC4、12/12 本）**:
   - コマンド: `./scripts/aidev smoke`
   - 結果: exit 0（`smoke: pass (exit 0, 12 本)`、所要 1m17s、`migration-progress.py --check` / web 4本 / workspace_organization / additional_agents / state_schema_boundary / sodactl_command_contract / no_initial_migration / `smoke_claude_completion.py` / `--graph-cli` すべて通過）。
