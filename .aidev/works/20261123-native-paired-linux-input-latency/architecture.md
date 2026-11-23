# 構造 · Linux端末の打鍵から表示までを比較する

- 版ごとのアダプターは、通常の操作用TUI、隔離state、元の寸法接続、終了の復元を所有する。共通の合成ペインを使い、選択した第一ペインからだけ応答する。
- 一回の標本は外側TTYの打鍵と、その識別文字を受信した画面で区切る。同じ単調時計を使い、既存のANSI出力の読取りと外側端末の解釈を共有する。画面の解釈は時刻を採った後に行う。
- 比較は固定成果物、ホストと条件の記録、全標本・失敗の保持、条件検査を担当する。同じペイン数の二版のp95を出す。

## 根拠と受入基準

- AC1は `tools/perf/linux_tab_idle.py::observed_tab`、`linux_node_idle.py::observed_node_tab` と `pty_load.py::watch_output` の実PTYを使う。
- AC2とAC3は `tools/perf/protocol.py::validate` の30標本・p95と、`linux_paired_idle.py` の固定環境の記録を使う。
