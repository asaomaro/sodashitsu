# 検証結果: 残る追加形式・画面間の質問操作の正式受入（T13.02.extended-questions）

## 対象・固定バイナリ
- 基準 HEAD: `a5c5412e`（`main`）→ 作業ブランチ `feature/native-web-extended-questions`
- 製品コード変更: なし（既存採用済み Vue・`soda`・`sodactl` で全項目通過）
- 新規 E2E スモーク: `scripts/smoke_web_extended_questions.mjs`（`.aidev/config.yml` `smokeCommands` 登録、計 14 本）
- 固定 release バイナリ SHA-256:
  - `target/release/soda`: `2b23be4ec4ac401bea9337d2c0ecb74e630c5ffa8b838f86879e4c1906788b3e`
  - `target/release/sodactl`: `26c8b12567d06b0700578feb0f4bc7231354ddb7878a60aab79283685b427d03`

## 実行結果
1. **T1: `sodashitsu-server` `pane_questions` 単体試験群（AC1）**:
   - コマンド: `target/release/build/sodashitsu-server/2b0e693d0eaa80f1/out/sodashitsu_server-2b0e693d0eaa80f1 pane_questions`
   - 結果: exit 0（`13 passed; 0 failed; finished in 0.93s`、ローカル・遠隔ブリッジ・ソケット失効・同時画面枠すべて通過）
2. **T2: 2 実 Chromium 画面 E2E スモーク `scripts/smoke_web_extended_questions.mjs`（AC2, AC3）**:
   - コマンド: `node scripts/smoke_web_extended_questions.mjs`
   - 結果: exit 0（所要 1m6s）
   - 出力: `ok web extended questions smoke (unauth=401, 2-screen single->show_if/multi/edit answer sync+focus+PTY, 2-screen explicit cancel sync+focus+PTY, pageErrors=0, legacy=0)`
3. **T3: 進捗台帳整合チェック（AC5）**:
   - コマンド: `python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json`
   - 結果: exit 0（`OK: 受入重み 57.58/67 (85.9%）、完全受入 47/67 (70.1%)。行内訳: 完全 47、部分 19、未受入 1。段階: 受入済み 157/225 件`、前回 **57.44/67 (85.7%)・完全受入 46/67・156/225** から `+1/7` 増加し `T13.02` が 7/7 完全受入、ベースライン定義不変）。
4. **全体スモーク（`./scripts/aidev smoke`、AC4、14/14 本）**:
   - コマンド: `./scripts/aidev smoke`
   - 結果: exit 0（`smoke: pass (exit 0, 14 本)`、所要 3m29s、`migration-progress.py --check` / web 6本（`smoke_web_extended_questions.mjs` 含む） / workspace_organization / additional_agents / state_schema_boundary / sodactl_command_contract / no_initial_migration / claude_completion / `--graph-cli` すべて通過）。
