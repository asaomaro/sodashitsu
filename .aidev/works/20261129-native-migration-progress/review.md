# レビュー記録

## タスク点検ログ

- T1 R1: CHECK ok / FINDINGS 0。67分類・223段階の重みと受入範囲を独立点検。
- T2 R1: must1。過去入力が現在の追加行IDを要求し版間比較できない。現行/過去を分離し、68/67の回帰、旧条件負対照、cmp復元と同正例成功を確認。
- T2 R2: CHECK ok / FINDINGS 0。限定再点検で解消。

- cross R1: nit1。生成文の句点重複を表示2行で修正。
- cross R2: CHECK ok / FINDINGS 0。定義・計算は不変、生成check0と正誤splitの手動照合を確認。

## ラウンド1（最終独立レビュー）


- [should] 台帳の各行に `weight` が記録されている一方、検査と同版比較はこの値を参照しないため、行の `weight` を `2/1` に変更しても受理され、表示・計算は1のままとなる。台帳の記載と算定結果が食い違い、重みの無断変更を検出するAC3も満たせない。行重みを必須の `1/1` として検証するか、暗黙の固定値なら入力から除去する。 — 根拠 docs/migration/progress.json:24、scripts/migration-progress.py:66、scripts/migration-progress.py:135、.aidev/works/20261129-native-migration-progress/requirements.md:42 [conv:-]

対応: 行のweightを必須1/1として検査する2行を追加。guard除去だけの負対照でchanged row weight was acceptedの実assert失敗、実cmp復元と同じ固定スクリプトの正例成功を確認。19件も再実行して成功。

## ラウンド2（修正の限定独立レビュー）

CHECK ok / FINDINGS 0。行weight必須1/1と設計・負対照/復元正例・修正コミット外部起動を確認。最終独立reviewの通算must0 / should1 / nit0、未解決0。taskcheck/crossの指摘は別集計。 [報告](evidence/fresh-final-r2.md)

人間のPRレビューは未実施。利用者指示に従いPRなしでmainへ統合する。
