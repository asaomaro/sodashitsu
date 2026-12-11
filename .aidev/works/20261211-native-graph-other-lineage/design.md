# 仕様設計: ほかの入口からの親子関係作成・確認の正式受入（T8.18.other-lineage）

## 方針
`sodashitsu-server` の自動親子線（`graph_lineage.rs`）・CLI 分割（`sodactl pane split --current --direction right`）・`sodactl graph show --json`・採用済み Vue のグラフ画面（ノード・SVG エッジ・リロード保持）は既に実装・結線済みである。本 work では原則として製品コードを追加せず（実ブラウザー試験で欠損が見つかった場合のみ最小修正と負対照を記録）、`sodashitsu-server` の `lineage` 単体試験 8 件・Web グラフ Vitest 3 ファイル・および固定 release `soda`/`sodactl`＋実 Chromium E2E スモーク `scripts/smoke_graph_other_lineage.mjs` で AC1〜AC5 を検証し、進捗台帳を同期する。

## 非対象・境界
- `T8.18.other-forks`（他エンジン・別機器での分岐）および `T8.18.graph-remote`（別機器のグラフ確認・操作）は `docs/migration/progress.json` 上で `remaining` のまま変更しない。
- 利用者承認待ち候補画面（`WorkInspection` / `RegistrationEditor`）は本採用しない。
- Node 初回移行・旧保存／旧認証フォールバック・レガシー互換コードは持ち込まない。

## AC ごとの検証設計

### AC1: `sodashitsu-server` `lineage` 単体試験 8 件＋Web グラフ Vitest 3 ファイル
- release ビルド済み `sodashitsu-server` lib テストバイナリー（`cargo test --release --locked -p sodashitsu-server --lib lineage`）で全 8 試験 PASS（0 failed）を確認する。
- `web/` で `npx vitest run tests/graph-links.test.ts tests/graph-pane-operation.test.ts tests/graph-pane.test.ts` を実行し全通過（0 failed）を確認する。

### AC2: CLI 分割＋子ペイン前景 `claude` `SessionStart` による自動親子線生成と CLI／Web グラフ可視確認
- 隔離 `0700` 一時ディレクトリ（`umask 077`・`SODA_*`/`DISPLAY`/`WAYLAND_DISPLAY` 除去）で固定 release `target/release/soda` を `127.0.0.1:0` 起動する。
- 認証済み `sodactl workspace create --cwd <work> --shell /bin/bash --url <URL>` で親ペインを作成し、Playwright 実 Chromium でログインして親ペインの `.xterm` が稼働していることをブラウザー受信 WebSocket フレーム（`framereceived`）で確認する。
- 親ペインの実 PTY 内で `sodactl pane split --current --direction right` を実行して子ペイン（`child_pane_id`）を生成し、子ペインの実 PTY 内から `/bin/cat <payload> | sodactl agent report-hook --engine claude` で `SessionStart` を報告する。
- `sodactl graph show --json --url <URL>` を条件待機で照会し、`from == child_pane_id`・`to == parent_pane_id`（子→親）の自動親子線（監督線・承認線）が確定保存されていることを確認する。
- 実 Chromium でサイドバー／画面切替からグラフ画面（`グラフ`）を開き、親ペイン・子ペイン双方の `.graph-node[data-node-key]` と自動生成された親子線の `.graph-edges .graph-edge[data-link-id]`（件数 `>= lineageLinks.length`）が可視 DOM に描画されることを条件待機で確認する（`waitForTimeout` のみに依存しない）。

### AC3: 未認証拒否・リロード保持・グラフ閉鎖後の親ペイン実 PTY エコー・健全性
- 未認証 HTTP リクエスト（`POST /api/v1/workspaces`）が HTTP `401` で拒否されることを確認する。
- 実 Chromium でページをリロードした後に再度グラフ画面を開き、親子ノードと SVG エッジが引き続き描画されていることを確認する。
- グラフ画面を閉じて基本端末画面へ戻り、親ペインの `.xterm` からキー入力を行い、ブラウザー受信 WebSocket フレーム（`framereceived`、xterm canvas 描画のため `e2e-observe-browser.md` に基づき採用）と実行証拠ファイルで実 PTY エコーを確認する。全実行中の `pageErrors == 0`・レガシー経路リクエスト `0` 件であることを確認する。

### AC4: スモーク登録
- `.aidev/config.yml` の `smokeCommands` へ `node scripts/smoke_graph_other_lineage.mjs` を追加し、`./scripts/aidev smoke`（16/16 本）全通過を確認する。

### AC5: 進捗台帳同期
- `docs/migration/progress.json` の `T8.18.other-lineage` のみを `status: "accepted"` へ更新（ベースライン `note`・`legacyStatus`・`weight` および `T8.18.other-forks`/`T8.18.graph-remote` は不変更、`evidence`・`progressNote` 更新）、`docs/migration/progress.md` 再生成、親台帳 `.aidev/works/20261115-native-sodashitsu/tasks.md` の `T8.18` 行更新、`python3 scripts/migration-progress.py --check --previous /tmp/progress-prev.json` 通過を確認する。

## 受け入れ基準との対応
- AC1: `sodashitsu-server` `lineage` 8 試験＋Web グラフ Vitest 3 ファイル全通過。
- AC2: `scripts/smoke_graph_other_lineage.mjs` による `sodactl pane split --current --direction right`→子ペイン前景 `claude` `SessionStart`→`from = child, to = parent` 自動親子線の `sodactl graph show --json`・実 Chromium グラフ画面可視 DOM（親子ノード・SVG エッジ）確認。
- AC3: `scripts/smoke_graph_other_lineage.mjs` による未認証 HTTP `401`、リロード後のグラフ親子構成保持、グラフ閉鎖後の親ペイン実 PTY エコー（`framereceived`＋実行証拠）、`pageErrors == 0`・レガシー 0 件確認。
- AC4: `.aidev/config.yml` 登録と `./scripts/aidev smoke`（16/16 本）全通過。
- AC5: `docs/migration/progress.{json,md}`・親台帳同期および `migration-progress.py --check --previous` 通過。
