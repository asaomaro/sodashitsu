# 決定記録

## D1: 既存transportの所有窓を独立修正
PTY workでrootが確認した同型の起動後登録Err窓を親T4の安全性修正として扱う。既存NDJSON/service/承認をまとめて書き換えず、Linux private transportへ閉じる。full/autonomous・root直列実装・独立点検のみ委譲。利用者承認済み移行範囲内の修正で新規方針確認は不要。

## D2: 既存境界内でstd Childとprivate pipe登録
std Child直後に所有を作り、Tokio from_std登録をその内側へ置く。IO taskの型/公開API/依存方向は変えず、既採用の3値Guard/事前SIGCHLD原則を既存Linux moduleへ適用する。新component/複雑な公開モデルは無くdesignで分解可能なためarchitectureは省略する。3秒全体期限/timed_outと200ms drain/io_drainedの既存区別を維持し、PTYの別契約へ同一化しない。

## D3: 確認はtest/reviewで消化
T3はtest/review工程で消化し、coding承認時の未チェックを許容する。T1安全/状態はtaskcheck、T2 test/docのみはAGENTSに従いcross/finalへまとめる。subtask層は増やさず各task local commit。

## D4: raw属性と失敗履歴
新workのJSON/positive/lib-test rawは末尾空行や改行を保全するため.gitattributesへwork限定規則を追加する。T1アンカー外の支持fileのためunplanned_lookups=1。初回所有失効unitのstd Child.waitによるstdin閉鎖は外部waitpidモデルへ直し、失敗rawを消さずr2を最終成功として参照する。

## D5: local deliver
最終独立review0、cross0、外部14smoke成功で着地。remote未設定、trackerなし。親T4/全移行は未完了。利用者承認済みのtask別local履歴を維持し、push/PRを行わず次T6へ継続する。
