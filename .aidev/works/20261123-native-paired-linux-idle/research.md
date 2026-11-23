# 調査 · 同条件でLinuxのSodashitsuのアイドル資源を比較する

- 親の `requirements.md` のAC14と `fixtures/perf/conditions.json` で合計PSSとCPUの単位、1・9・32ペイン、132×43、履歴5000、60秒待機、180秒×3試行が固定されている。
- `tools/perf/linux_node_idle.py::observed_node_tab` は固定TypeScriptの通常サーバーと操作用TUI、寸法を保持する認証済みのWSを使う。TTYの実寸、同じ実行の出力、Node実体、node-ptyを照合する。固定成果物は既存の `node_reference_artifact.py` で再照合できる。
- `tools/perf/linux_tab_idle.py::observed_tab` は同じ実PTYのシェル、寸法と履歴を確認する。校正では読み取り専用TUIを使い、寸法確認用の管理接続を採取前に閉じるため、比較用には操作用TUIと採取中の補助接続を用意する。
- `tools/perf/sample_linux.py::collect` はPID再利用防止と1秒単位の絶対時刻に沿ったPSS/CPU採取、`tools/perf/protocol.py::validate` はメタデータと全試行を検査する。この二つを共有する。
- 現在のWSL2は Linux 6.6.87.2、AMD Ryzen AI 9 HX 370、24論理CPU。Windowsの `powercfg /getactivescheme` はバランスのGUIDを返した。固定したCPUリストと実行前後の電源モードを記録する。
