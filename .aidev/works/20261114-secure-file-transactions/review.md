# レビュー

## タスク点検ログ
- T1 round1 [must]: commit前の期限確認とCASが離れ、preemption/lock待ち後の期限超過を見逃す。claim_commitの同じ排他区間でdeadlineを再確認してTimedOutへ遷移。private transitionテストの負対照で修正だけ外して失敗、byte一致復旧後8unit+1compile-fail成功。証拠: negative-commit-deadline.txt/t1-tests.txt。 [conv:regression-negative-control]
- T2 round1 [should]: canonicalize→open→stat等の後続syscall前にlive再確認が不足。open helpersとfrom_file/ParentDirのstat直前へ追加。開始済openの後でcancelしたテストがstat直前の修正だけrevertすると失敗、byte一致復旧後10unit+4realfile+2compilefail成功。証拠: negative-file-cancel.txt/t2-tests.txt。 [conv:regression-negative-control]

## 最終独立レビュー round1
- reviewer: /root/persist_final_review（実装担当と別context）
- scope: f3defea..03b2f87と当該workのtest-result/evidence。要件/価値/正確性/保守性/規約、タスク横断と公開契約を確認。外部一次照合はrootが担当、reviewerは実施せず。
- CHECK: ok / FINDINGS: 0（must0/should0/nit0）。要件のAC1–AC5に対応する実装・証跡を確認。製品全体の完成と区別する。
- root: coverage strict AC5/5/gaps0。条件付きLinux/local/協調peer、other OS/実chown/network FS/old Node混在/durabilityの限界はtest-result/public docsへ記録済み。
