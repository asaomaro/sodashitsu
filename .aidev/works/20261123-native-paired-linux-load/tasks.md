# タスク · 同条件でLinuxの端末出力負荷を測る

## 実装方針

再生・描画観測、両版での起動、採取と比較を個別に実装し、最後に実PTYで通す。この仕事を単独で検証できる範囲に保つ。再生の時間、実際の出力完了、および集計に影響するT1〜T3を個別に独立点検する。

## 作業順序と依存関係

下の依存関係に従う。アイドル試行とは同時に正式採取を行わない。

## リスク / 留意点

- 内側TTYの書き込みが終わっても、TUIへの表示が未完了の場合がある。外側TTYで最終出力を観測し、同じ窓内のCPUを測る。
- 版ごとの寸法・起動・プロセス群を変更しない。固定条件から外れた試行は生値と失敗を残す。
- 採取器の開始時刻、入出力の観測時刻を同じ単調時計に置く。過長な試行や早期終了でCPUの分母を歪めない。

## タスク

- [x] T1: 実PTYへの固定ペースのコーパス再生と外側TTYの末尾観測を実装する。
      対象: `tools/perf/protocol.py::ansi_corpus`、`scripts/smoke_terminal_tab.py::INNER` / research A1, A2
      依存: なし
      AC: AC1, AC3
- [x] T2: 固定NodeとRustの隔離PTYアダプターで同じ合成データを送り、寸法と管理接続を揃える。
      対象: `tools/perf/linux_node_idle.py::observed_node_tab`、`tools/perf/linux_tab_idle.py::observed_tab` / research A2
      依存: T1
      AC: AC1, AC3
- [ ] T3: 描画完了までの測定を交互実行と記録検査につなぎ、PSSと時刻加重CPUを予算と比較する。
      対象: `tools/perf/sample_linux.py::collect`、`tools/perf/linux_paired_idle.py::run`、`tools/perf/protocol.py::validate` / research A1, A3, A4
      依存: T1, T2
      AC: AC1, AC2, AC3
- [ ] T4: 固定した両版の全ペアを隔離実行し、時間、条件、予算と生値を記録する。
      対象: `tools/perf/linux_paired_idle.py::run`、`docs/migration/performance.md` / research A4
      依存: T3
      AC: AC1, AC2, AC3
