# 検証 · Linux Rust版の複数端末アイドル計測

隔離したマウント、ネットワーク、PID名前空間で、Rust配布ビルドのサーバーと `soda tui --tab` を一時状態から起動した。各実PTYの132列43行と投影の同じ寸法、履歴の上限5000を検証した。外側の実PTYで全ペインが描画され、通常の管理WSで各ペインの投影を確認してACKが返った後に採取した。採取群のserverとtuiは `/proc/PID/exe` で同一配布ビルドを照合し、採取前後のプロセス開始時刻でPIDの再利用を検出する。終了時に外側の端末設定と画面が回復することを確認した。

## 計測条件

- 固定ソースは `0fda21911a40a530715d98d5ce0e893751647e42`。配布ビルドのSHA-256は `a65b468f85d6c47dd5e4319be5757fe664f97e33e12ae95874fd549ee6a1eded`。
- 採取コードはクリーンな別作業ツリーの `0d19f8d2`（初回は `39147447`）。Pythonの既存Linux collectorを用いた。ホストはWSL2のLinux 6.6.87.2、x86-64、割り当ては24論理CPU。
- 各実PTYで合成プログラムが入力を待機する状態を使った。履歴上限5000で、あらかじめ保存した履歴はない。Node拡張、Python音声合成、ネイティブ窓・WebViewを起動せず、補助プロセスやPTY内プログラムを計測群に含めない。
- 合計PSSは二つのPIDを順に読む。CPUは1論理コアを100%とし、各採取区間の時間で重み付けした平均。ほかの処理が動く共有WSLホストでの観測で、採取間隔の許容差は500ミリ秒。

## 実測

修正版で5秒待機後に1秒間隔で20回、各ペイン数を3試行ずつ採取した。9試行・180サンプルすべてが成功し、採取失敗と許容差を超えた採取時刻ずれは0件。PSSの統計は各ペイン数の60サンプルから算出した。

| ペイン数 | PSS中央値（MiB） | PSS最小–最大（MiB） | 平均CPU |
|---:|---:|---:|---:|
| 1 | 25.52 | 25.49–25.55 | 0.050% |
| 9 | 45.53 | 45.51–45.54 | 0.050% |
| 32 | 101.73 | 101.68–102.01 | 0.067% |

先に各ペイン数を1秒待機・2サンプルで1回ずつ確認した。各記録について順番、件数、collectorと固定条件のハッシュ、採取したPIDと役割、単位、プロセス開始時刻、配布用バイナリのSHA-256を照合した。 [最終校正の生データ](evidence/rust-linux-idle-calibration-r2.json) [初回校正の生データ](evidence/rust-linux-idle-calibration.json) [短時間試行の生データ](evidence/rust-linux-idle-quick.json)

この数値が表すのは、WSL2で履歴を埋めず待機するRustサーバーと読み取り専用タブ表示の合計。共有ホストの影響や他OSの差、Node版に対する削減率、操作遅延、負荷時・長時間の挙動はここでは測定していない。正式試験は別途、両側の機能・条件を揃えて実行する。 [比較条件](../../../docs/migration/performance.md)

## 外部起動確認

クリーンな別作業ツリーの固定候補 `5c2e9b5c` で `aidev smoke` の5コマンドが合格した。固定条件とコーパスの再生成一致、性能プロトコル18件、Linux collector 5件、配布用バイナリの短時間実PTY測定3条件、作業ツリー差分の検査を含む。

```text
smoke: 20261122-native-linux-idle-calibration
$ python3 tools/perf/protocol.py generate fixtures/perf --check
performance protocol/corpus: regeneration matches
$ python3 tools/perf/test_protocol.py
..................
----------------------------------------------------------------------
Ran 18 tests in 0.148s

OK
$ python3 tools/perf/test_sample_linux.py
.....
----------------------------------------------------------------------
Ran 5 tests in 0.002s

OK
$ python3 tools/perf/linux_tab_idle.py --quick --binary "$SODA_CALIBRATION_BINARY" --commit "$SODA_CALIBRATION_COMMIT" --out "$SODA_CALIBRATION_QUICK"
round 1, 1 pane(s): sampled
round 1, 9 pane(s): sampled
round 1, 32 pane(s): sampled
$ git diff --check HEAD
smoke: pass (exit 0, 5 本)
```

## 最終レビューの失敗対照

旧候補 `5c2e9b5c` に同じ回帰試験を当てると、間隔だけの逸脱、予定時刻だけの逸脱、紛らわしいPTY寸法で3件失敗した。バイナリ置換後は同一性を記録する欄がなく、採取後の消失では生データを書かず例外になった。

```text
KeyError: 'artifactIntegrityFailure'
FileNotFoundError
AssertionError: True is not false
AssertionError: None != 'sampling schedule exceeded tolerance'
AssertionError: None != 'sampling schedule exceeded tolerance'
FAILED (failures=3, errors=2)
```

修正版 `0d19f8d2` では共有の4テストが合格した。各予定時刻の許容範囲に収まる100ms間隔、許容間隔でも予定から600msずれるケース、バイナリの置換・消失、PTYの `1132x43` は異常として観測された。異常発生時の生データを残し、成功統計を出さないことを確認した。

修正版のクリーンな別ツリーで性能プロトコル18件、collector 5件、上の回帰4件、配布バイナリの短時間実PTY3条件、固定データの再生成と差分検査を実行した。外部の6コマンドが合格した。

```text
smoke: 20261122-native-linux-idle-calibration
$ python3 tools/perf/protocol.py generate fixtures/perf --check
performance protocol/corpus: regeneration matches
$ python3 tools/perf/test_protocol.py
..................
----------------------------------------------------------------------
Ran 18 tests in 0.143s

OK
$ python3 tools/perf/test_sample_linux.py
.....
----------------------------------------------------------------------
Ran 5 tests in 0.001s

OK
$ python3 tools/perf/test_linux_tab_idle.py
....
----------------------------------------------------------------------
Ran 4 tests in 0.004s

OK
$ python3 tools/perf/linux_tab_idle.py --quick --binary "$SODA_CALIBRATION_BINARY" --commit "$SODA_CALIBRATION_COMMIT" --out "$SODA_CALIBRATION_QUICK"
round 1, 1 pane(s): sampled
round 1, 9 pane(s): sampled
round 1, 32 pane(s): sampled
$ git diff --check HEAD
smoke: pass (exit 0, 6 本)
```
