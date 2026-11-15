# 決定記録

## D1: stdout/stderrの独立seamを先行する

- 背景: JSON/config等は多くの型consumerが結合するが、lines/logsは現行process/retentionと明確な境界がある。
- 決定: 標準UTF8/NDJSONとbyte容量へ直接置換し、全型consumerを同時更新する。
- 理由 / 代替案: 二十file程度で検証・local着地でき、旧format adapterを増やさず進められる。
- 影響: full/autonomous。Node実行と通常の安全所有は維持し、JSON等残りの撤去は次leafで継続する。

## D2: T3は後続工程で消化

- 背景: committed外部smokeとfresh finalはcoding後の工程。
- 決定: coding時点はT1/T2だけチェックしてtasks_done=2、T3をtest/review/deliverで消化する。
- 理由 / 代替案: 未実施の検証を完了扱いにしない。
- 影響: test-result/reviewの実施証跡を残し、leaf着地で止まらず継続する。
