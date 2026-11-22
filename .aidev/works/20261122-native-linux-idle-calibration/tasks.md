# タスク · Linux Rust版の複数端末アイドル計測

試験と測定の追加で、製品の状態やプロトコルを変更しない。測定範囲と記録は横断点検と最終独立レビューで確認する。

- [x] T1 · 実PTYの固定寸法と計測する二つの役割を確認する。
      対象: `tools/perf/linux_tab_idle.py` の用意・外側端末・復元。
      依存: なし
      AC: AC1, AC2
      通常APIで設定し、物理PTYと投影を照合し、全描画後に同じバイナリのPIDを確かめる。

- [ ] T2 · 隔離して実行し、既存collectorの数値と検証結果を記録する。
      対象: `tools/perf/linux_tab_idle.py` のCLI、採取、統計。
      依存: T1
      AC: AC1, AC2, AC3
      既存collectorでCPU/PSSを記録し、失敗、時刻、OS、実行ファイルのSHA-256を残す。

- [ ] T3 · 固定ビルドを実際に計測し、数値と限界を記録する。
      対象: `docs/migration/performance.md`、校正値と生データ。
      依存: T1, T2
      AC: AC1, AC2, AC3
      1・9・32を短い確認と各3回で測定し、正式な比較と区別して記録する。
