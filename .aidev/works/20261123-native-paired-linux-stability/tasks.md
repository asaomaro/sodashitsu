# タスク · Linux端末の一定負荷で常駐メモリの安定性を測る

## 実装方針

再生部品を固定量の反復へ広げ、既存の描画完了までの測定と比較を使う。長時間の区間を比較窓に分割する。変更は継続測定としてまとめ、T1とT2を独立点検する。

## 作業順序と依存関係

下の依存関係に従う。ほかの正式採取と同時に走らせない。

## リスク / 留意点

- 負荷途中の休止や書き込み不足を一定負荷として数えない。予定時刻、総量、PTYの描画終点を照合する。
- 描画到達後のアイドルを終期の比較窓に含めない。生値、版、条件、失敗を保存する。

## タスク

- [x] T1: 固定コーパスをメモリに増やさず繰り返し、末尾の実描画まで時刻を取る。
      対象: `tools/perf/pty_load.py::replay`、`tools/perf/linux_tab_load.py::load_input` / research A1, A2
      依存: なし
      AC: AC1, AC3
- [x] T2: 30分間の試行、実再生中の最初と最後の採取窓、予算、正式記録の検査を接続する。
      対象: `tools/perf/linux_tab_load.py::take_load_trial`、`tools/perf/linux_paired_idle.py::run`、`tools/perf/protocol.py::validate` / research A1, A3, A4
      依存: T1
      AC: AC1, AC2, AC3
- [x] T3: 固定の両版で全試行を採り、安定性と生値を報告する。
      対象: `tools/perf/linux_paired_idle.py::run`、`docs/migration/performance.md` / research A4
      依存: T2
      AC: AC1, AC2, AC3
