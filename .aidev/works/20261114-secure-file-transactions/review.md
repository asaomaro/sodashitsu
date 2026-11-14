# レビュー

## タスク点検ログ
- T1 round1 [must]: commit前の期限確認とCASが離れ、preemption/lock待ち後の期限超過を見逃す。claim_commitの同じ排他区間でdeadlineを再確認してTimedOutへ遷移。private transitionテストの負対照で修正だけ外して失敗、byte一致復旧後8unit+1compile-fail成功。証拠: negative-commit-deadline.txt/t1-tests.txt。 [conv:regression-negative-control]
- T2 round1 [should]: canonicalize→open→stat等の後続syscall前にlive再確認が不足。open helpersとfrom_file/ParentDirのstat直前へ追加。開始済openの後でcancelしたテストがstat直前の修正だけrevertすると失敗、byte一致復旧後10unit+4realfile+2compilefail成功。証拠: negative-file-cancel.txt/t2-tests.txt。 [conv:regression-negative-control]
