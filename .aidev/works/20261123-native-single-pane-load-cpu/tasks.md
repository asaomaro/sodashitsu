# タスク · 1ペインの端末出力CPU

サーバーキャッシュとTUIの判別を別の差分にし、互いに依存せず実装する。プロトコル、キャッシュと入力の境界に関わるT1・T2は独立点検を掛ける。

- [x] T1: ローカルグリッドが生成した行スタンプの表だけを高速な表に替える。
      対象: `crates/terminal/src/render.rs::RenderCache` / [A2](research.md#a2--残りの処理)
      依存: なし
      AC: AC1, AC2
- [x] T2: タブ接続が読み取った投影種別を受け渡し、同じ本文を同じ厳密さで読む。
      対象: `crates/tui/src/connection/tab.rs::receive` と `crates/tui/src/projection.rs::Projection` / [A2](research.md#a2--残りの処理)
      依存: なし
      AC: AC1, AC2
- [x] T3: 初回追加候補の実TTYと固定の直結比較を再現し、予算判定を残す。
      対象: `tools/perf/linux_paired_idle.py::run` / [A1](research.md#a1--固定測定)
      依存: T1, T2
      AC: AC1, AC2
- [ ] T4: タブ接続のイベント種別と投影対象を一度に借用し、同じ対象を検証する。独立点検対象。
      対象: `crates/tui/src/connection/tab.rs::TabConnection::receive` / [A3](research.md#a3--追加改善後に残る解析とハッシュ)
      依存: T2, T3
      AC: AC1, AC2
- [ ] T5: 通常の行キーの二値を一つのハッシュ入力にし、正確な比較とランダムシードを維持する。独立点検対象。
      対象: `crates/tui/src/projection.rs::RowKey` / [A3](research.md#a3--追加改善後に残る解析とハッシュ)
      依存: T3
      AC: AC1, AC2
- [ ] T6: 追加候補の実TTY・同じ直結負荷の結果を記録し、親の条件を判定する。
      対象: `tools/perf/linux_paired_idle.py::run` / [A1](research.md#a1--固定測定)
      依存: T4, T5
      AC: AC1, AC2
