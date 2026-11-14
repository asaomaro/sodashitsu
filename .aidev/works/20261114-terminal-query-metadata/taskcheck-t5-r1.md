CHECK: findings
FINDINGS: 1
- [should] hidden query state の追加入力比較が、両側とも先に checkpoint を再生するため、live original と restored の差を検出できない。例えば restore が一貫して appearance_enabled を失う場合、followup(&s) と followup(&restored) が共に登録なしへ正規化され、native_full にも含まれない状態の退行が通る。既存projection/応答比較の後で original/split/restored の実Sessionへ直接follow-upを投入し、restoreをもう一度挟まないこと。— 根拠: crates/terminal/tests/compat.rs:116–119、:165–173 [conv:-]
