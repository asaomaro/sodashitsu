# 調査 · Linux端末の一定負荷で常駐メモリの安定性を測る

- A1。親AC14と `fixtures/perf/conditions.json` は30分、64KiB/秒、最初と最後の5分の比1.05を指定する。`tools/perf/protocol.py::validate` は1800秒、負荷名 `ansi-loop-v1`、総量、区間ごとの採取時刻を検査する。
- A2。`tools/perf/pty_load.py::replay` は同じコーパスの4KiB単位の出力と実際の最後の描画を記録する。コーパスを読む量を1MiBに保って必要な量まで反復できる。
- A3。`tools/perf/linux_tab_load.py::take_load_trial` は絶対時刻ごとのプロセス群PSS・CPUと描画終了の証明を記録する。負荷中の各サンプルの時刻があるため、最初と最後の区間を指定できる。
- A4。`tools/perf/linux_paired_idle.py::run` は既存の版ごとの隔離・管理接続を使い、交互実行と固定成果物、全試行の保存を行う。
