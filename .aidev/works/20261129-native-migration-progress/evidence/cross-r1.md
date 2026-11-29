# CROSS R1

CHECK: findings
FINDINGS: 1

## Evidence
- [cross-data-render] `python3 scripts/migration-progress.py --check` 成功。台帳から受入重み54.22/67（80.9%）、完全45/67（67.2%）、完全45・部分20・未受入2を再現し、生成区間と一致（scripts/migration-progress.py:214,221-230、docs/migration/progress.md:4-8）。表示の丸めと空行を含む現行rendererに一致する。
- [cross-links-policy] 親台帳、AGENTS、方針、smoke設定は同一入力・報告・検査を指し、工数比や基準変更を実績増分として扱わない（.aidev/works/20261115-native-sodashitsu/tasks.md:110-114、AGENTS.md:12、docs/migration/policy.md:27-30、.aidev/config.yml:3）。報告は以前の記録を保持し更新手順と版変更の独立照合を記載（docs/migration/progress.md:361-374）。
- [cross-version-split] 旧台帳T12.02の accepted 親1/2と remaining 1/2（docs/migration/progress.json:3242,3254）を両fixtureと直接比較。equivalent-splitは同じaccepted範囲を1/4+1/4、残り1/2として得点を保存。wrong-splitは同じ範囲を1/2+1/4=3/4とし残りを1/4へ減らすため、行合計1でも親の重みを保存せず細分化として不成立。manual-split-audit.jsonの判断と一致。両fixtureの変更理由は正例の記述なので誤例の実データを確認する必要がある。スクリプトは版差を比較不能として返し、自動承認しない（scripts/migration-progress.py:130-140,172-179,241-245）。これはdesign.mdの手動照合契約に整合（.aidev/works/20261129-native-migration-progress/design.md:27-28）。

## FINDINGS
- [nit] [cross-render-punctuation] [conv:-] `note` は既に句点で終わるものが多いが、rendererが追加の句点を必ず挿入するため、報告に「。。根拠」が多数現れる（scripts/migration-progress.py:193,202、docs/migration/progress.md:190）。句読点を重複させず生成すると読みやすい。
