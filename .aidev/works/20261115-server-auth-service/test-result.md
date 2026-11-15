# 検証記録: server auth

## T2
新server crateはdefault空/auth opt-in。原典AuthFile36case、cookie scenario60操作+境界38、timestamp10（canonical対応/明示拒否）、Node crypto6vector、input budget/secret Debug/CSPRNGを検証。2実blocking jobのticketを捨てても両job完了までpermitを保持し、3job目はBusy。unit1+integration5=6passed、0failed/ignored。最初のclippyは固定chunks_exact lintを指摘、as_chunksへ等価補正後clippy/default/scoped6tests成功（recheck logs）。

## 未検証の穴
actor/storage/rotation lifecycleはT3。HTTP/WS/Origin/OTP/実state IOは後続。canonical以外のtimestamp/JSON/予算差は安全に拒否し親T6全受入は今回で閉じない。
