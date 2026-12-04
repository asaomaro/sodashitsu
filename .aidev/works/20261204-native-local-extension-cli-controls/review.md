# 点検記録

## requirements doccheck R1
- [should] AC3に結果不明の明示観測が不足。完了/拒否/不明のphase/codeと終了コードをAC3へ追加。[conv:-]

## design doccheck R1
- [should] 包装とescape後の出力上限/失敗が未定義。body4MiB・出力6*(4MiB+256)、output_failed/1と部分書込みの限界を明記。[conv:-]

## タスク点検ログ T1 R1
- [should] REFと一覧id/keyの受理範囲の不一致。root一次照合で既存identifierを一覧へ適用し、keyにない先頭--制限を除去。literal key試験追加。非ASCII/長大id対応は現行登録にないため追加しない。[conv:-]

## coding cross R1
CHECK: ok
FINDINGS: 0
T1/T2間のCLI引数、出力/終了、恒久smokeと固定3本、手順/検証方針を読解。実行を重複依頼していない。
