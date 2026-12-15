# 検証記録: 別機器のグラフを確認・操作する（T8.18.graph-remote）

- 対象 HEAD（T1+T2 実装時点）: `908d1118c48ac6bdece382b00b35e339c32f4745`
- 対象バイナリ:
  - `target/release/sodactl` SHA-256: `4399e5048941e467aa4128107daeb1b041b1c1771161ea64e4a4d39ac8998ce9`
  - `target/release/soda` SHA-256: `0d6be1e76f26c9a46ed16b0dd842c4d8516b10b16e4dad14b2a5ba1b9743aa6a`

## 1. 静的検査・単体試験・Vitest・ビルド（T1）
- `rustfmt --edition 2024 --check crates/sodactl/src/graph_reads.rs crates/sodactl/src/graph_reads/wire.rs crates/tui/src/view/tab/graph/forms.rs` → exit 0
- `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodactl --bin sodactl graph` → exit 0（12 passed, `settings_decodes_remote_nodes_and_remote_link_endpoints` 含む）
- `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-tui --lib graph` → exit 0（`settings_decodes_remote_nodes_and_remote_endpoints_canonically` 含む）
- `cd web && npx vitest run candidate/native-graph-remote.test.ts` → exit 0
- `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodactl --bin sodactl -p sodashitsu-server --bin soda` → exit 0

## 2. 実 OpenSSH A↔B＋実 Chromium 採用版 Vue＋実 `sodactl` E2E スモーク（T2）
- `python3 -m py_compile scripts/smoke_graph_remote.py` → exit 0
- `env -u DISPLAY -u WAYLAND_DISPLAY timeout -k 5 180 /usr/bin/python3 scripts/smoke_graph_remote.py` → exit 0（20s、R1 MUST-1/NIT-1/NIT-2 修正後再実行）
  - 出力: `{"ok": true, "b_bridge_graph_rejected": true, "remote_catalog_and_crud_ok": true, "sodactl_graph_show_remote_ok": true, "vue_remote_graph": {"localNodeVisible": true, "remoteNodeVisible": true, "hasRemoteLabel": true, "crossEdgeCount": 1, "nodeCount": 2, "pageErrors": []}, "disconnect_persist_reconnect_cleanup_ok": true}`
  - 検証内容:
    1. B 側 SSH ブリッジ WS チャネル上での直接 `graph_links_get` 拒否（`"authentication_required"`）
    2. A 所有管理 WS での `graph_settings_watch`＋`graph_remote_catalog_get` による B の実ペイン取得
    3. `graph_links_update` による `add_node`・`move_remote_node`（座標 `x == 420.0, y == 180.0` 検証含む）・A→B クロス機器 `add` トリガーリンク・`pause_link`（一時停止→再開）
    4. リモートノード・リンク存在下での `sodactl graph show --json` およびテキスト表示（`<machine_id[:8]>:<pane_id[:8]>`）成功
    5. 実 Chromium 採用版 Vue の `[data-graph-view]` 内でローカルノード（`local:<a_pane>`）・リモート B ノード（`<b_machine_id>:<b_pane>`、マシンラベル一致）・クロス機器エッジ（`.graph-edge[data-link-id="<link_id>"]` 1 本）・`nodeCount == 2`・`pageErrors == []` を検証
    6. 物理 SSH トランスポート切断（`b_machine_id` が存在し `available is False`）時の A 所有 `remote_nodes`/リンク保持 → `sodactl machine reconnect` による新規 OpenSSH セッション再確立＆カタログ再取得 → `op: "remove"`＋`op: "remove_node"` クリーンアップ

## 3. 進捗台帳整合・標準スモーク（T3）
- `git show 2555862a:docs/migration/progress.json > /tmp/prev-t818gr.json && python3 scripts/migration-progress.py --check --previous /tmp/prev-t818gr.json` → exit 0（`OK: 受入重み 62.83/67 (93.8%）、完全受入 50/67 (74.6%)。行内訳: 完全 50、部分 17、未受入 0。段階: 受入済み 197/225 件`）
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke` → exit 0（17/17 PASS、4m36s）
