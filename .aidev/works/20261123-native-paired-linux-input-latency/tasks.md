# タスク · Linux端末の打鍵から表示までを比較する

## 実装方針

短い識別文字を返す合成ペインを追加し、両版の同じ起動経路へ組み込む。時刻の測定と固定条件の判定を接続する。一つのworkで打鍵から表示への操作を検証し、T1〜T3を独立点検する。

## 作業順序と依存関係

下の依存関係に従う。正式な性能試行は一つずつ採る。

## リスク / 留意点

- 誤って別のペインに届いたり、前回の識別文字を読んだ場合は失敗とする。外側の描画の生データと端末セルを確かめる。
- 成果物、CPU、電源、認証、寸法、対象の実行を同じ前提で扱う。第三者の状態や操作を使わない。
- 失敗とまだ採れない標本を残し、合格するまで採り直すことを防ぐ。

## タスク

- [x] T1: 合成の打鍵応答と識別文字付き外側PTYの時刻観測を追加する。
      対象: `scripts/smoke_terminal_tab.py::INNER`、`tools/perf/pty_load.py::watch_output` / research A3, A4
      依存: なし
      AC: AC1, AC3
- [x] T2: 両版の実アダプターへ接続し、選択runの入力・描画、同じ寸法、別ペインへの入力なしを確かめる。
      対象: `tools/perf/linux_tab_idle.py::observed_tab`、`tools/perf/linux_node_idle.py::observed_node_tab` / research A1, A2, A3
      依存: T1
      AC: AC1, AC3
- [ ] T3: 固定成果物での交互実行、全標本・失敗の永続記録、正式p95と比較をつなぐ。
      対象: `tools/perf/linux_paired_idle.py::run`、`tools/perf/protocol.py::validate` / research A5
      依存: T1, T2
      AC: AC2, AC3
- [ ] T4: 全ペイン数で固定の両版を正式採取し、生値、予算、条件を記録する。
      対象: `tools/perf/linux_paired_idle.py::run`、`docs/migration/performance.md` / research A5
      依存: T3
      AC: AC1, AC2, AC3
