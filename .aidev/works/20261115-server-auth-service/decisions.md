# 判断記録

## D1: 親T6の認証サービスへ継続
利用者方針変更は不要。最終的なHTTP/WS read-only serverの認証境界を先に移し、実資格情報と稼働環境には触れない。原典挙動と注入storage/実cryptoの契約をrootで確定する。

## D2: 所有するactorと即時rotation admission
並行なsnapshot/save列を各methodへ散らさずactorで直列化する。同期verifyをstorage待ちへ巻き込まず、reset失効だけadmissionで即時適用する。caller取消がaccepted intentを破棄しない。新規認証の権限を追加しないため利用者判断は不要。

## D3: 日時/予算と失敗の差
非標準Date.parse互換は黙って近似せず、Node生成canonical ISO以外をload失敗として明示する。失敗で認証を空に作り直さない。reset失敗時も失効通知・failed latchを保つことで弱めない。全体T6の製品受入ではこの制約を未完了事項として追跡する。

## D4: live ID byte上限
architectureでraw live ID合計1MiBを固定する。4096 sessionsという件数だけでは大きな既存IDの再確認でmemory上限が粗いため、追跡できない新IDを認証成功にしない。実発行32文字は4096件でも128KiBで、通常値を拒否しない。
