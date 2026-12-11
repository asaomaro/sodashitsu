# 検証結果: ほかの入口からの親子関係作成・確認の正式受入（T8.18.other-lineage）

## 対象・固定バイナリ
- 基準 HEAD: `1f4efe7b`（`main`）→ 作業ブランチ `feature/native-graph-other-lineage`
- 製品コード変更: なし（既存採用済み Vue・`soda`・`sodactl` で全項目通過）
- 新規 E2E スモーク: `scripts/smoke_graph_other_lineage.mjs`（`.aidev/config.yml` `smokeCommands` 登録、計 16 本）
- 固定 release バイナリ SHA-256:
  - `target/release/soda`: `2b23be4ec4ac401bea9337d2c0ecb74e630c5ffa8b838f86879e4c1906788b3e`
  - `target/release/sodactl`: `26c8b12567d06b0700578feb0f4bc7231354ddb7878a60aab79283685b427d03`

## 実行結果
1. **T1: `sodashitsu-server` `lineage` 単体 8 件＋Web グラフ Vitest 3 ファイル（AC1）**:
   - コマンド 1: `target/release/build/sodashitsu-server/2b0e693d0eaa80f1/out/sodashitsu_server-2b0e693d0eaa80f1 lineage`
   - 結果 1: exit 0（`8 passed; 0 failed; finished in 6.25s`、`auto_lineage_*`・`fork_origin_*` 全通過）
   - コマンド 2: `cd web && npx vitest run tests/graph-links.test.ts tests/graph-pane-operation.test.ts tests/graph-pane.test.ts`
   - 結果 2: exit 0（`Test Files 3 passed (3)`, `Tests 21 passed (21)`, `Duration 359ms`）
2. **T2: 実 Chromium E2E スモーク `scripts/smoke_graph_other_lineage.mjs`（AC2, AC3）**:
   - コマンド: `node scripts/smoke_graph_other_lineage.mjs`
   - 結果: exit 0（所要 34s、`.graph-node[data-node-key]` 親子一致および `.graph-edges .graph-edge[data-link-id]` 全 ID 一致検証済み）
   - 出力: `ok graph other lineage smoke (unauth=401, CLI split->child SessionStart->from=child/to=parent x2 links, Web Graph nodes+SVG edges+reload persist+parent PTY, pageErrors=0, legacy=0)`
3. **T3: 進捗台帳整合チェック（AC5）**:
   - コマンド: `python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json`
   - 結果: exit 0（`OK: 受入重み 57.76/67 (86.2%）、完全受入 47/67 (70.1%)。行内訳: 完全 47、部分 19、未受入 1。段階: 受入済み 159/225 件`、前回 **57.66/67 (86.1%)・158/225** から `+1/11` 増加、ベースライン定義および `T8.18.other-forks`/`T8.18.graph-remote` 不変）。
4. **全体スモーク（`./scripts/aidev smoke`、AC4、16/16 本）**:
   - コマンド: `./scripts/aidev smoke`
   - 結果: exit 0（`smoke: pass (exit 0, 16 本)`、所要 4m5s、全 16 本通過）。
5. **独立横断点検（`cross`）**:
   - Round 1（2 件指摘: 広範な `svg path[d]` セレクタ、doc の子 PTY フック記述統一）→ Round 2（1 件指摘: `.graph-edge[data-link-id], path.graph-edge-line` の二重カウント）→ Round 3 修正後に `FINDINGS: 0` を確認（`./scripts/aidev taskcheck report cross --findings 0` 記録済み）。
