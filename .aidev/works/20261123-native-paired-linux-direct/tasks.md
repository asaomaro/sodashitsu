# タスク · 両版のWSL2端末性能を直結で測る

## 実装方針

同じベンチマークに2本の接続とプロセス所有の検証を組み込む。接続への影響があるT1、T2は独立点検し、T3の証跡の全体をクロス点検と最終レビューで確認する。

## 作業順序と依存関係

T1で経路の検査を作り、T2でNodeとRustのアダプターを同じ経路にまとめる。T3で固定成果物の短縮試験、旧生値の保存、更新した正式採取の起動を行う。

## リスク / 留意点

確認用中継がTCPの待ちとフレームの刻みに影響した。実TTYと実runの確認に加え、開始・終了の実接続を照合する。ホストで動くTUIや別作業のソケットをカウントしない。

## タスク

- [x] T1: 同じ実待受ポート、TUI、寸法保持プロセスの直結を両端で検証する。
      対象: `tools/perf/linux_direct_viewer.py::verify_connections` / Research A3
      依存: なし
      AC: AC1, AC2
- [ ] T2: 両実行アダプターを直結と採取前後の検証につなぎ、正式メタデータを識別する。
      対象: `tools/perf/linux_tab_idle.py::observed_tab`、`tools/perf/linux_node_idle.py::observed_node_tab`、`tools/perf/linux_paired_idle.py::FEATURES` / Research A1, A2
      依存: T1
      AC: AC1, AC2
- [ ] T3: 旧採取と原因診断を保存し、修正版で固定成果物の全短縮試験と正式再測定を起動する。
      対象: `tools/perf/linux_paired_idle.py::run`、`docs/migration/performance.md` / Research A2
      依存: T2
      AC: AC1, AC2, AC3
