# 要件定義: 別機器のグラフを確認・操作する（T8.18.graph-remote）

## 目的
`T8.18`（エージェントのforkと連携グラフ）の残りマイルストーン `T8.18.graph-remote`（「別機器のグラフを確認・操作する」）について、既実装の A 所有 SSH クロス機器グラフ（`Role::GraphAgent`・`GraphRemoteCatalogGet`・`GraphLinksUpdate` の `remote_nodes`/`Endpoint::Remote`・採用版 Vue `GraphCanvas`/`PaneChecklist`/`RekeyPicker`）に対し、リモートノード／リンク存在時に破綻する CLI（`sodactl graph show` / `graph link`）および TUI（`crates/tui/src/view/tab/graph/forms.rs`）のデコード不具合を修正し、実 OpenSSH サーバー A↔B＋実 PTY＋実 Chromium 採用版 Vue で E2E 検証して受入する。

## 対象範囲
- マイルストーン: `T8.18.graph-remote`（`docs/migration/progress.json`、重み `1/11`）
- 対象コード:
  - `crates/sodactl/src/graph_reads/wire.rs` および表示・参照箇所（`Settings.remote_nodes` および `Link.from`/`to` の `Endpoint::Local` / `Endpoint::Remote { machine_id, pane_id }` デコード対応）
  - `crates/tui/src/view/tab/graph/forms.rs`（同上の `Settings.remote_nodes` および `Link.from`/`to` デコード対応）
- 検証:
  - 既存ユニット／ブリッジ試験（`sodashitsu-server` `graph_agent`、`web` `native-graph-remote.test.ts`）＋新規 CLI/TUI デコード単体試験
  - 実 OpenSSH A↔B＋実 PTY＋実 Chromium 採用版 Vue＋実 `sodactl graph show --json` E2E スモーク（`scripts/smoke_graph_remote.py`）
- 非対象:
  - 他の対象エンジンと別機器での分岐（`T8.18.other-forks`）は別 work
  - 選択 SSH 先から B 側のローカルグラフ API（`shared.actor.is_some()`）を直接開くこと（A 所有クロス機器グラフ設計とローカル専用境界を維持）

## 受入基準
- [ ] AC1: CLI（`sodactl`）と TUI のリモートノード／リンク デコード修正と単体試験 —
  1. `crates/sodactl/src/graph_reads/wire.rs` の `Settings` が任意フィールド `remote_nodes` を受理し、`Link.from` / `Link.to` がローカル UUID 文字列とリモート `{machine_id, pane_id}` オブジェクトの両方をデコード・出力できること（`sodactl graph show --json` およびテキスト表示がリモートノード・リモートリンク存在時でもエラーにならず表示できること）。
  2. `crates/tui/src/view/tab/graph/forms.rs` の `Settings` / `Link` が同様に `remote_nodes` とリモート端点を受理し、リモートノード・リンクが混在する A 所有グラフでも TUI ローカルグラフ画面の読込みがデコードエラーで破綻しないこと（ローカル編集フォームは従来通りローカルペインを対象としつつリモートリンクを保持・識別できること）。
- [ ] AC2: 実 OpenSSH A↔B＋実 PTY＋実 Chromium 採用版 Vue での遠隔グラフ E2E 検証 — `scripts/smoke_graph_remote.py` により、① A 所有管理 WS 上で `graph_remote_catalog_get` が B の実ワークスペース／タブ／ペイン構成を返し、B 側 SSH ブリッジチャネル上での直接 `graph_links_get` は拒否（`"authentication_required"`）されること、② A 所有グラフへ B のリモートノードを追加・移動し、A↔B 間のトリガーリンク（`Endpoint::Remote`）を作成・保存・一時停止／再開・削除できること、③ リモートノード・リンクが存在する状態で `sodactl graph show --json` が exit 0 で正常 JSON を返し、さらに実 Chromium 採用版 Vue のグラフ画面を開いてリモート B ノードとリンクが表示され `pageErrors == 0` であること、④ B の SSH 接続を切断→再接続した後も A 所有のグラフ設定（`remote_nodes`・リンク・改訂）が保持され、再接続後にリモートカタログが再取得できること。
- [ ] AC3: 台帳・回帰・独立レビュー — `T8.18.graph-remote` を `accepted` に同期し（`T8.18.other-forks` が残るため `T8.18` の `legacyStatus` は `部分受入` を維持）、`migration-progress.py --check --previous`、`aidev smoke`（17/17）、独立最終レビュー（`FINDINGS: 0`）、`aidev verify --strict` を通す。
