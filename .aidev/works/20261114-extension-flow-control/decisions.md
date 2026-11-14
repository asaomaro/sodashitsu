# 決定記録
- D1: 全体W2aの未完了部分をflow-controlとして切る。前workでcontroller全体完了とはしない。
- D2: 最新利用者指示がskillのwork終端停止/PR運用より優先する。taskごとlocal commit、途中push/squash/rebaseなし、deliver後も次workへ継続する。
- D3: queue置換時の上限超過は互換化せず、既存の安全上限を優先して明示破棄する。原典挙動との差を記録する。
- D4: 基点78b1c43から線形のfeature/rust-migration-implementationで継続。T1/T2/T3ごとcommit、deliver記録は最後に追加commit。T4はtest/review工程で消化。複数workのlocal着地を理由に停止しない。
