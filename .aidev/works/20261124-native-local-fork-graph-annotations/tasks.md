# タスク · ローカルグラフの分岐注記

- [x] T1。グラフ文書の注記と有界な保存、単純な公開形式を加える。独立点検対象。
      AC: AC1, AC2, AC3
      対象: crates/domain/src/graph_links.rs、関連単体試験
- [ ] T2。完全な開始入力からペイン管理キューに一度通知し、現行の両実行を照合して確定保存する。独立点検対象。
      AC: AC1, AC2, AC3
      依存: T1
      対象: crates/server/src/runtime/panes、ws/agent_fork.rs
- [ ] T3。確定注記を通常管理WebSocketで読み、既存の改訂通知と保存保留・実行交代を検証する。独立点検対象。
      AC: AC1, AC2, AC3
      依存: T2
      対象: crates/server/src/runtime/ws.rs、ws/graph.rs、panes/hub.rs、関連試験
- [ ] T4。固定配布・実Git・実PTY・二接続・通常再起動と旧版の対照を観測し、利用手順と独立最終レビューを記録する。
      AC: AC1, AC2, AC3, AC4
      依存: T3
      対象: scripts、docs/server-runtime.md
