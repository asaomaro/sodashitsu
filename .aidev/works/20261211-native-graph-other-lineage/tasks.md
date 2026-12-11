# タスク分解: ほかの入口からの親子関係作成・確認の正式受入（T8.18.other-lineage）

## タスク
- [x] T1: `sodashitsu-server` `lineage` 単体試験 8 件＋Web グラフ Vitest 3 ファイルの再確認
      AC: AC1
      検証: release ビルド済み `sodashitsu-server` lib テストバイナリー（`cargo test --release --locked -p sodashitsu-server --lib lineage`）の全 8 試験 PASS および `web/` での `npx vitest run tests/graph-links.test.ts tests/graph-pane-operation.test.ts tests/graph-pane.test.ts` 全通過を `test-result.md` へ記録する。
- [x] T2: 実 Chromium E2E スモーク `scripts/smoke_graph_other_lineage.mjs` 作成・単独実行と `.aidev/config.yml` 登録
      AC: AC2, AC3, AC4
      検証: `node scripts/smoke_graph_other_lineage.mjs` を単独実行し、隔離 `0700` 環境の固定 release `soda`/`sodactl`＋実 Chromium で (1) 未認証 HTTP `401` 拒否、(2) 親ペイン実 PTY 内 `sodactl pane split --current --direction right`→子ペイン実 PTY 内 `/bin/cat <payload> | sodactl agent report-hook --engine claude`（`SessionStart`）→`from = child, to = parent` 自動親子線（監督・承認）の `sodactl graph show --json` と実 Chromium グラフ画面可視 DOM（`.graph-node[data-node-key]`・`.graph-edges .graph-edge[data-link-id]`）確認、(3) ページリロード後のグラフ親子構成保持、グラフ閉鎖後の親ペイン実 PTY エコー（`framereceived`＋実行証拠ファイル）、`pageErrors == 0`・レガシー経路 `0` 件を確認したうえで `.aidev/config.yml` へ登録する（全体の `./scripts/aidev smoke` 16/16 本は T3 の台帳同期後の `test` 工程で 1 回のみ正式実行する）。
- [x] T3: 進捗台帳・親台帳の同期と独立 `cross` 点検
      AC: AC5
      検証: `docs/migration/progress.json`（`T8.18.other-lineage` のみ `accepted`、`evidence`・`progressNote` 更新、ベースライン定義および `T8.18.other-forks`/`T8.18.graph-remote` 不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json` 通過と独立 `cross` 点検を確認する。

## 変更箇所と検証の対応
| 変更箇所 | 壊れ得る利用操作 | 確認する試験 |
| --- | --- | --- |
| `scripts/smoke_graph_other_lineage.mjs`・`.aidev/config.yml` | CLI 分割自動親子線・Web グラフ可視描画／リロード保持・親ペイン PTY 復帰・全スモーク | `node scripts/smoke_graph_other_lineage.mjs`、`./scripts/aidev smoke` |
| `docs/migration/progress.{json,md}`・親台帳 | 進捗集計・ベースライン定義整合 | `python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json` |
