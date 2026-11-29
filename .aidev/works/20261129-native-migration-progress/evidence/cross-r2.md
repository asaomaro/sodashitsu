CHECK: ok
FINDINGS: 0

R1の句点重複に限定して再点検。受入済みと未完了の両出力がnote末尾の句点を除いたうえで1つ付ける（scripts/migration-progress.py:193,202）。生成報告の該当例は句点1つになっている（docs/migration/progress.md:190,314）。rootによる再生成後の final-check.log は生成区間一致を含む --check の OK、final-check.exit は 0 を記録。再実行はしていない。
