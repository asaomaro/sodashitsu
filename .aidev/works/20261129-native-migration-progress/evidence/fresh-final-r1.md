CHECK: findings
FINDINGS: 1
- [should] 台帳の各行に `weight` が記録されている一方、検査と同版比較はこの値を参照しないため、行の `weight` を `2/1` に変更しても受理され、表示・計算は1のままとなる。台帳の記載と算定結果が食い違い、重みの無断変更を検出するAC3も満たせない。行重みを必須の `1/1` として検証するか、暗黙の固定値なら入力から除去する。 — 根拠 docs/migration/progress.json:24、scripts/migration-progress.py:66、scripts/migration-progress.py:135、.aidev/works/20261129-native-migration-progress/requirements.md:42 [conv:-]
