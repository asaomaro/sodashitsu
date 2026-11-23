# タスク · WSL2初回スナップショット

- [ ] T1: 両版の正確な対象と初回完了、内容の照合、解除と再購読を実装する。独立点検対象。
      対象: `tools/perf/linux_tab_snapshot.py`、既存の採取と直結判定 / [A2](research.md#a2--現行のネイティブ購読) [A3](research.md#a3--node固定版の購読)
      依存: なし
      AC: AC1, AC3
- [ ] T2: 固定の交互採取、試行の記録と検定に接続し、下見で実PTYと境界を確認する。独立点検対象。
      対象: `tools/perf/linux_paired_idle.py`、`tools/perf/linux_rpc_wire.py` / [A1](research.md#a1--固定の条件と既存の採取)
      依存: T1
      AC: AC1, AC2, AC3
- [ ] T3: WSL2で固定180試行と接続・画面の確認を行い、未完了も全件保存する。
      対象: 採取ジャーナルと親の性能結果 / [A1](research.md#a1--固定の条件と既存の採取)
      依存: T1, T2
      AC: AC1, AC2, AC3
