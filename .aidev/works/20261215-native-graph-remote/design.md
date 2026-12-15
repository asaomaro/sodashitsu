# 仕様設計: 別機器のグラフを確認・操作する（T8.18.graph-remote）

## 1. `crates/sodactl/src/graph_reads.rs` および `crates/sodactl/src/graph_reads/wire.rs` のデコード修正
- `crates/sodactl/src/graph_reads/wire.rs`:
  - `Endpoint` 列挙型（`Local(Id)` / `Remote { machine_id: Id, pane_id: Id }`、リモート形式は `#[serde(deny_unknown_fields)]` で厳格検証）を追加し、ローカル UUID 文字列とリモート `{machine_id, pane_id}` オブジェクトの双方をロスレスにデコード・シリアライズする。
  - `RemoteNode` 構造体（`#[serde(deny_unknown_fields)] struct RemoteNode { pub(super) key: Endpoint, x: f64, y: f64 }`、有限値・±1_000_000.0・`matches!(key, Endpoint::Remote { .. })`・上限 64・重複なし検証つき）を追加する。
  - `Settings` に `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub(super) remote_nodes: Vec<RemoteNode>` を追加し、`Link.from` / `Link.to` を `Endpoint` へ変更する。
- `crates/sodactl/src/graph_reads.rs`:
  - `Show` 構造体へ `#[serde(default, skip_serializing_if = "Vec::is_empty")] remote_nodes: Vec<RemoteNode>` を追加し、`sodactl graph show --json` の出力へ含める。
  - `Show::new` のリンクフィルタを、ローカル端点は `terminals.contains(&id)`、リモート端点は `settings.remote_nodes` に存在するキーであることを条件に保持するよう更新する（クロス機器リンクを落とさない）。
  - `Show::table` で `Endpoint::Local(id)` は従来通り表示し、`Endpoint::Remote { machine_id, pane_id }` は `<machine_id前8>:<pane_id前8>` として表示する。
  - 単体試験: `remote_nodes` と `Endpoint::Remote` リンクを含む `Settings` JSON がエラーなくデコード・`Show` 構築・再シリアライズされることを検証する。

## 2. `crates/tui/src/view/tab/graph/forms.rs` のデコード修正
- `forms.rs` の pre-deserialization 正規 UUID 検証（L97-105）を拡張し、`link.from`/`link.to` は文字列 UUID または `{machine_id, pane_id}` オブジェクト（両 UUID 正規検証・余剰キー拒否）を受け入れ、さらに任意の `remote_nodes` 配列各要素の `key`（リモート端点・両 UUID 正規検証・重複なし・上限 64・有限座標）を検証する。
- `Settings` に `#[serde(default)] remote_nodes: Vec<RemoteNode>`（`#[serde(deny_unknown_fields)]` 維持）を追加し、`Link.from` / `Link.to` を `Endpoint`（`Local(Uuid)` / `Remote { machine_id: Uuid, pane_id: Uuid }`）へ変更する。
- 既存のローカルリンク表示・編集ロジックでは `Endpoint::Local(id)` は従来通り扱い、`Endpoint::Remote { machine_id, pane_id }` は読み取り専用表示（リモート端点ラベル表示・ローカル専用編集からの安全な隔離）とする。
- 単体試験: `remote_nodes` と `Endpoint::Remote` リンクを含む `Settings` JSON のデコードを検証する。

## 3. E2E 検証設計（`scripts/smoke_graph_remote.py`）
- `scripts/smoke_machine_ssh.py` と同じ実 OpenSSH サーバー A → `/usr/bin/ssh` → `soda bridge` → 実 `soda serve` B 構成を構築し、A と B それぞれに実 PTY ペインを作成する。
- 以下をすべて必須ステップとして検証する:
  1. **境界確認**: B のブリッジ WS チャネル（`/api/v1/machine-channels/<scope>/ws/<conn>`）から `graph_links_get` を呼ぶと拒否（`"authentication_required"`）されること。
  2. **リモートカタログ取得**: A の通常管理 WS から `graph_remote_catalog_get` を呼び、B の実ワークスペース・タブ・ペインが返ること。
  3. **リモートノード＆クロス機器リンク CRUD**: A の通常管理 WS から `graph_links_update` で `op: "add_node"`（B のペイン）、`op: "move_remote_node"`、A→B の `op: "add"`（`from: a_pane`, `to: {"machine_id": b_machine, "pane_id": b_pane}`）、`op: "pause_link"`（一時停止→再開）を実行し、`remote_nodes` と `links` が永続反映されること。
  4. **CLI 非破綻確認**: リモートノード・リンク存在下で `sodactl graph show --json --url <aurl>` が exit 0 で終了し、JSON 内に `remote_nodes` とリモートリンクが含まれること。
  5. **実 Chromium 採用版 Vue 確認**: 採用版 Vue へログインし、グラフ画面を開いてリモート B ノードおよび SVG エッジが描画され、`pageErrors == 0` であること。
  6. **リンク削除・SSH 切断→再接続の永続性**:
     - `peer.close()` 後も A の `graph_links_get` が `remote_nodes`・リンク・改訂を保持していることを確認。
     - 同一 B へ SSH ブリッジを再接続し、再接続後に A の通常管理 WS から `graph_remote_catalog_get` を再取得して B の実ペインが再び返ることを確認。
     - 最後に `op: "remove"`（リンク削除）および `op: "remove_node"`（リモートノード削除）が正常に反映されることを確認。
