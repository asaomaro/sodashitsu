# タスク · ローカル連携グラフの線

- [x] T1。線種、改訂、ファイル形、個数・文字列・自己参照と重複の検証、原子的な候補作成、現在端点での投影を実装する。独立点検対象。
      対象: `crates/domain/src/{graph_links.rs,lib.rs}` とdomainの個別試験 / [A1](research.md#a1--固定typescriptの設定ロジック) [A2](research.md#a2--現行rustの構成と管理権限)
      依存: なし
      AC: AC1, AC2, AC3
- [x] T2。通常WSと現在のHubに線設定の読取り・更新をつなぎ、現行ファイルと一回の永続化、権限の失効、保留の結果を結線する。対立変更、永続化失敗、保存後の切断、保存中の端末ACK・入力と内部actorを扱う結合試験を同じ変更に含める。独立点検対象。
      対象: `crates/server/src/runtime/{panes/{mod.rs,hub.rs,operator_jobs.rs},storage.rs,ws.rs,ws/graph.rs,ws/graph/tests.rs}`、`runtime/bridge/service_tests/graph_links.rs` と登録 / [A2](research.md#a2--現行rustの構成と管理権限) [A3](research.md#a3--実測への入口)
      依存: T1
      AC: AC1, AC2, AC3, AC4
- [x] T3。固定releaseと実PTY、2接続を使って作成から閉鎖・再起動まで観測し、コマンドと生の試験結果を残す。試験差分は横断点検に含める。
      対象: `scripts/smoke_agent_graph_links.py`、作業の検証記録、`docs/server-runtime.md` の管理WS / [A3](research.md#a3--実測への入口)
      依存: T2
      AC: AC1, AC2, AC3, AC4
