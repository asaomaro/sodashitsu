# 要件定義: ほかの入口からの親子関係作成・確認の正式受入（T8.18.other-lineage）

## 目的
`docs/migration/progress.json` の未受入段階 `T8.18.other-lineage`（ほかの入口から親子関係を作り確認する: CLI 分割のほかの対象 UI・起動方法を検証）について、既に受入済みの CLI 分割親子線（`20261124-native-local-agent-lineage-split`）および Web グラフ新規ペイン作成＋任意監督（`20261204-native-web-graph-pane-create`）に加え、`sodashitsu-server` の `lineage_tests` 単体試験群（自動親子線・fork 起源親子線 8 試験）・Web グラフ単体試験 3 ファイル・および固定 release `soda`/`sodactl`＋実 Chromium E2E スモーク `scripts/smoke_graph_other_lineage.mjs`（CLI 分割起動＋Web グラフ画面での親子ノード／監督・承認線の可視確認＋リロード保持＋端末復帰＆実 PTY エコー）で検証し正式受入する。

## スコープ
- 対象:
  1. `sodashitsu-server` の `lineage` 単体試験 8 件（`auto_lineage_*` および `fork_origin_*`）と Web グラフ単体試験 3 ファイル（`web/tests/graph-links.test.ts`、`web/tests/graph-pane-operation.test.ts`、`web/tests/graph-pane.test.ts`）の再確認。
  2. 隔離環境（`0700`・`umask 077`・`SODA_*`/`DISPLAY`/`WAYLAND_DISPLAY` 除去）の固定 release `target/release/soda`・`target/release/sodactl` と実 Chromium による E2E スモーク `scripts/smoke_graph_other_lineage.mjs` の作成と `.aidev/config.yml` `smokeCommands` 登録:
     - **未認証拒否**: 未認証 HTTP リクエスト（`POST /api/v1/workspaces`）が HTTP `401` で拒否されること。
     - **CLI 分割からの自動親子線生成（`sodactl pane split --current --direction right`）**:
       - 親ペインの実 PTY 内から `sodactl pane split --current --direction right` を実行して子ペインを生成し、子ペインの実 PTY 内から `/bin/cat <payload> | sodactl agent report-hook --engine claude` で `SessionStart` を報告することで、子→親（`from = child`, `to = parent`）の自動親子線（監督線・承認線）が 1 改訂として確定保存され、`sodactl graph show --json --url <URL>` の JSON 出力に親子リンクが含まれること。
     - **Web グラフ画面での親子ノード・線描画・リロード保持・端末復帰＆実 PTY エコー**:
       - 実 Chromium でログインしてグラフ画面（`グラフ`）を開き、親ペイン・子ペイン双方のノードおよび自動生成された親子線（SVG エッジ）が可視 DOM に描画されることを条件待機で確認する（`waitForTimeout` のみに依存しない）。
       - ページリロード後に再度グラフ画面を開いても同一の親子リンク構成が保持されていること。
       - グラフ画面を閉じて基本端末画面へ戻り、親ペインの `.xterm` からブラウザー側で観測する実 PTY エコー（WebSocket `framereceived`＋実行証拠ファイル）が通ること、`pageErrors == 0`、レガシー経路リクエスト `0` 件であること。
  3. `docs/migration/progress.json`（`T8.18.other-lineage` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義および `T8.18.other-forks`/`T8.18.graph-remote` 不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` の同期。
- 非対象（残差として明記）:
  - `T8.18.other-forks`（他エンジン・別機器での分岐）および `T8.18.graph-remote`（別機器のグラフ確認・操作）は別段階として `remaining` を維持する。
  - 利用者承認待ち候補画面（`WorkInspection` / `RegistrationEditor`）は本採用しない。
  - Node 初回移行・旧互換コードは持ち込まない。

## 受け入れ基準
- [x] AC1: `sodashitsu-server` の `lineage` 単体試験 8 件および Web グラフ Vitest 3 ファイル（`graph-links`・`graph-pane-operation`・`graph-pane`）が全通過している。
- [x] AC2: 隔離 release `soda`/`sodactl`＋実 Chromium（`scripts/smoke_graph_other_lineage.mjs`）で、親ペイン実 PTY 内の `sodactl pane split --current --direction right` と子ペイン実 PTY 内の `sodactl agent report-hook --engine claude`（`SessionStart`）報告により子→親（`from = child`, `to = parent`）の親子線（監督・承認）が確定保存され、`sodactl graph show --json` と実 Chromium のグラフ画面可視 DOM（親子ノード・`.graph-edges` SVG エッジ）双方で確認できる。
- [x] AC3: `scripts/smoke_graph_other_lineage.mjs` で、未認証 HTTP `401` 拒否、ページリロード後のグラフ親子構成保持、グラフ閉鎖後の親ペイン実 PTY エコー（`framereceived`＋実行証拠ファイル）、および `pageErrors == 0`・レガシー経路 `0` 件を確認できる（条件待機のみ）。
- [x] AC4: `scripts/smoke_graph_other_lineage.mjs` を `.aidev/config.yml` `smokeCommands` に登録し、`./scripts/aidev smoke`（16/16 本）が全通過する。
- [x] AC5: `docs/migration/progress.json`（`T8.18.other-lineage` → `accepted`、`evidence`・`progressNote` 更新、ベースライン定義および `T8.18.other-forks`/`T8.18.graph-remote` 不変）・`docs/migration/progress.md`・親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` を同期し、`python3 scripts/migration-progress.py --check --previous <前回progress.json>` を通過する。
