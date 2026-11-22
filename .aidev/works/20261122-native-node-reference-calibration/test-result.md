# 検証 · 固定Node版の比較用ビルドとアイドル校正

## 実行した構成

- Gitの固定ソース `176b20258b2082fa92b70abebc07e08e3023caef` を一時領域に展開し、凍結ロックで通常ビルドした。Node 26.13.1（ABI 147）、pnpm 9.15.9、TypeScript 5.9.3、node-pty 1.2.0-beta.15。ビルドと測定に使うファイルをハッシュで照合し、測定前後の識別を記録する。 [再現手順](build.md) [ハッシュ](evidence/node-reference-build.json)
- Linuxのマウント・ネットワーク・PIDを分離し、各試行は新しい状態・HOME・ループバックから起動した。通常の `soda serve` と通常のTUIを使う。二つのPIDの実行ファイルは指定したNode.jsと一致し、serverに読み込まれたnode-ptyもファイルパスを照合した。外側PTYで終了時の端末属性と、serverの継続を確認した。
- TUIで案内から進み、開いた設定を閉じて、同じ実画面に各ペインの本文が見えることを確認した。各実PTYは132列43行で、履歴の上限は5000。履歴を埋める入力は行っていない。サイズ所有者の制御接続を1本保持している。この接続のプロセスをPSS/CPUの計測対象から外したが、serverが接続を保持するコストは含まれる。
- PSSはserverとTUIの合計、CPUは1論理コア100%で時間加重平均。WSL2のLinux 6.6.87.2、x86-64、割り当て24論理CPU。同じホストのほかの処理やNodeの通常の待機タスクは除去していない。

## 実測

固定ツリー `8d5f2240` の採取コードで、5秒待機後に各1秒間隔の20サンプルを1・9・32ペインで各3回採取した。採取失敗・許容差超過は0件、9試行・180サンプル。PSSの各行は60サンプルから集計した。

| ペイン数 | PSS中央値（MiB） | PSS最小–最大（MiB） | 平均CPU |
|---:|---:|---:|---:|
| 1 | 191.66 | 189.74–200.57 | 1.616% |
| 9 | 208.47 | 206.21–218.86 | 2.466% |
| 32 | 248.62 | 245.83–250.84 | 4.331% |

生の各PID、開始時刻、固定条件のSHA-256、採取間隔と予定時刻、不良値の有無、ビルド出所と実行時の識別、統計を照合した。短時間の経路確認は各ペイン数を1回、1秒待機後に2サンプルを採った。 [校正の生データ](evidence/node-linux-idle-calibration.json) [経路確認の生データ](evidence/node-linux-idle-quick.json)

## Rust側との条件差

Rust側の別の試行も同じWSL2ホスト、同じ1・9・32ペイン、132列43行、履歴上限5000、採取群二つ。Rustの一つの管理接続は読み取り専用で、Node側は通常の操作可能なTUIと寸法を保持する制御接続を使う。Nodeサーバーの通常起動で始まるGitポーリング、エージェント監視、グラフ維持、予約スケジューラーを有効にしたまま測定した。合成ワークスペースにリポジトリ、エージェント、予約を追加していない。短い校正値としてそれぞれ記録し、60秒の待機・180秒の採取と負荷・遅延・安定性の正式試験へ、条件差を引き継ぐ。 [Rust側の校正](../20261122-native-linux-idle-calibration/test-result.md) [正式条件](../../../fixtures/perf/conditions.json)

## 固定候補の外部起動確認

別のクリーン作業ツリーで固定候補 `71ef34e5` の8コマンドを実行した。改変したNodeのSHA-256をビルド記録に渡す対照試験は終了コード1で拒否され、計測ファイルは生成されなかった。

```text
reference artifact does not match the supplied build record
```

```text
smoke: 20261122-native-node-reference-calibration
$ python3 tools/perf/protocol.py generate fixtures/perf --check
performance protocol/corpus: regeneration matches
$ python3 tools/perf/test_protocol.py
..................
----------------------------------------------------------------------
Ran 18 tests in 0.142s

OK
$ python3 tools/perf/test_sample_linux.py
.....
----------------------------------------------------------------------
Ran 5 tests in 0.002s

OK
$ python3 tools/perf/test_linux_tab_idle.py
.....
----------------------------------------------------------------------
Ran 5 tests in 0.034s

OK
$ python3 tools/perf/node_reference_artifact.py --node "$SODA_REFERENCE_BINARY" --archive "$SODA_REFERENCE_ARCHIVE" --source "$SODA_REFERENCE_SOURCE" --out "$SODA_REFERENCE_IDENTIFIED" && cmp "$SODA_REFERENCE_EXPECTED" "$SODA_REFERENCE_IDENTIFIED"
$ python3 tools/perf/linux_node_idle.py --quick --binary "$SODA_REFERENCE_BINARY" --archive "$SODA_REFERENCE_ARCHIVE" --source "$SODA_REFERENCE_SOURCE" --provenance "$SODA_REFERENCE_EXPECTED" --out "$SODA_REFERENCE_QUICK"
round 1, 1 pane(s): sampled
round 1, 9 pane(s): sampled
round 1, 32 pane(s): sampled
$ python3 tools/perf/linux_tab_idle.py --quick --binary "$SODA_CALIBRATION_BINARY" --commit "$SODA_CALIBRATION_COMMIT" --out "$SODA_CALIBRATION_QUICK"
round 1, 1 pane(s): sampled
round 1, 9 pane(s): sampled
round 1, 32 pane(s): sampled
$ git diff --check HEAD
smoke: pass (exit 0, 8 本)
```

## 最終レビューの失敗対照

旧候補 `71ef34e5` で補助プロセスへの書込みとpipe閉鎖を故障させると、閉鎖時の例外が元の失敗を上書きした。ビルド後にパッケージ情報を正常なJSONの `null` に変更すると、生データを保存せず終了した。

```text
TypeError: 'NoneType' object is not subscriptable
BrokenPipeError: flush failed
BrokenPipeError: close failed
FAILED (failures=1, errors=1)
```

固定修正版 `35f3d9cb` は2件の回帰テストで補助・serverの回収と採取値の保存を確認し、両版の実PTYと既存の性能テストを含む外部起動9コマンドが合格した。

```text
smoke: 20261122-native-node-reference-calibration
$ python3 tools/perf/protocol.py generate fixtures/perf --check
performance protocol/corpus: regeneration matches
$ python3 tools/perf/test_protocol.py
..................
----------------------------------------------------------------------
Ran 18 tests in 0.112s

OK
$ python3 tools/perf/test_sample_linux.py
.....
----------------------------------------------------------------------
Ran 5 tests in 0.002s

OK
$ python3 tools/perf/test_linux_tab_idle.py
.....
----------------------------------------------------------------------
Ran 5 tests in 0.004s

OK
$ python3 tools/perf/test_node_reference_calibration.py
..
----------------------------------------------------------------------
Ran 2 tests in 0.015s

OK
$ python3 tools/perf/node_reference_artifact.py --node "$SODA_REFERENCE_BINARY" --archive "$SODA_REFERENCE_ARCHIVE" --source "$SODA_REFERENCE_SOURCE" --out "$SODA_REFERENCE_IDENTIFIED" && cmp "$SODA_REFERENCE_EXPECTED" "$SODA_REFERENCE_IDENTIFIED"
$ python3 tools/perf/linux_node_idle.py --quick --binary "$SODA_REFERENCE_BINARY" --archive "$SODA_REFERENCE_ARCHIVE" --source "$SODA_REFERENCE_SOURCE" --provenance "$SODA_REFERENCE_EXPECTED" --out "$SODA_REFERENCE_QUICK"
round 1, 1 pane(s): sampled
round 1, 9 pane(s): sampled
round 1, 32 pane(s): sampled
$ python3 tools/perf/linux_tab_idle.py --quick --binary "$SODA_CALIBRATION_BINARY" --commit "$SODA_CALIBRATION_COMMIT" --out "$SODA_CALIBRATION_QUICK"
round 1, 1 pane(s): sampled
round 1, 9 pane(s): sampled
round 1, 32 pane(s): sampled
$ git diff --check HEAD
smoke: pass (exit 0, 9 本)
```
