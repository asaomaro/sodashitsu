# タスク · WSL2の冷起動・温起動比較

- [ ] T1: 実PTYの新規印と通常キー応答、外側TTYの物理受信時計と検証を実装する。独立点検対象。
      対象: `tools/perf/linux_startup_tty.py`、`tools/perf/test_linux_startup_tty.py` / [A4](research.md#a4--実画面に届いた時点の記録)
      依存: なし
      AC: AC2, AC3
- [ ] T2: 新規起動・通常保存状態からの起動を両版の通常入口に接続し、直結・構成・終了を短縮実行で確認する。独立点検対象。
      対象: `tools/perf/linux_startup_fixture.py`、`tools/perf/node_reference_layout.mjs` と既存PTYの試験補助 / [A2](research.md#a2--rust版の実行経路) [A3](research.md#a3--固定node版の実行経路)
      依存: T1
      AC: AC1, AC2, AC3
- [ ] T3: 固定交互スケジュールとマニフェストを実装し、全360試行と予算を採取して根拠を残す。集計は独立点検対象。
      対象: `tools/perf/linux_paired_startup.py`、`tools/perf/test_linux_paired_startup.py`、結果・親作業の記録 / [A1](research.md#a1--固定の予算と既存の採取)
      依存: T1, T2
      AC: AC1, AC2, AC3
