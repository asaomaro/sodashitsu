# タスク · 1ペインの端末出力CPU

サーバーキャッシュとTUIの判別を別の差分にし、互いに依存せず実装する。プロトコル、キャッシュと入力の境界に関わるT1・T2は独立点検を掛ける。

- [ ] T1: ローカルグリッドが生成した行スタンプの表だけを高速な表に替える。
      対象: `crates/terminal/src/render.rs::RenderCache` / [A2](research.md#a2--残りの処理)
      依存: なし
      AC: AC1, AC2
- [ ] T2: タブ接続が読み取った投影種別を受け渡し、同じ本文を同じ厳密さで読む。
      対象: `crates/tui/src/connection/tab.rs::receive` と `crates/tui/src/projection.rs::Projection` / [A2](research.md#a2--残りの処理)
      依存: なし
      AC: AC1, AC2
- [ ] T3: 実TTYと固定の直結比較を再現し、予算判定を残す。
      対象: `tools/perf/linux_paired_idle.py::run` / [A1](research.md#a1--固定測定)
      依存: T1, T2
      AC: AC1, AC2
