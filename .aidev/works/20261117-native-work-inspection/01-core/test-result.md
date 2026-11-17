# Core検証（進行中）

## T1: strict DTOとmetadata
- `cargo test -p sodashitsu-work-inspection --lib`: 13 unique tests pass（t1-positive.log）。fmt check pass（t1-fmt.log）。fixture文字列だけ、実HOME/config/資格情報/プロセスを読まない。
- 重要guardのlogical negative 9件。t1-negative.logの8件はprimitive型/duplicate YAML/node budget/skill bytes/ancestor bound/actual hash/unknown field/duplicate-safe JSON parser、t1-uuid-negative.logはreview修正の異なる実体ID衝突。全てactual compiled、対応named FAILED、source exact bytes/SHA復元。変更中は別編集/build/review無し。負対照のfiltered testsはuniqueへ加算しない。
- 初期compile/test仮定の失敗はt1-initial.log/t1-tag-assumption.log/t1-frontmatter-assumption.logに保持し、負対照へ加算しない。T2/T3、actual認証/HTTP/served Vue、全体smokeは未実施。
