# 調査 · 同条件でLinuxの端末出力負荷を測る

- A1。親AC14と `fixtures/perf/conditions.json` は1MiBと64KiB/秒、3試行、出力の処理完了、1・9・32ペインの同条件を要求する。`tools/perf/protocol.py::validate` は開始から終了までの16秒、drain順序、1秒間隔を検査する。
- A2。`tools/perf/linux_tab_idle.py::observed_tab` と `tools/perf/linux_node_idle.py::observed_node_tab` は通常操作を実PTYで起動し、寸法の追加接続と復元を所有する。両者で `scripts/smoke_terminal_tab.py::INNER` を起点にしているため、第一ペインだけ同じ再生ワーカーを追加できる。既定設定の測定経路は共用したままにする。
- A3。`tools/perf/sample_linux.py::snapshot` はサーバーとTUIのPSSとCPUカウンターを特定のPIDから取る。観測した描画完了まで採取するには、このカウンターを使って絶対期限で追加スロットを採ればいい。
- A4。`tools/perf/linux_paired_idle.py` は交互順序、固定Node成果物とRust実行物、環境と生試行の永続記録を実装している。差分は負荷の試行、manifestと予算、試行中の有効設定に限定できる。
