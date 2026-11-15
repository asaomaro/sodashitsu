# 判断記録

## D1: 親T6の認証サービスへ継続
利用者方針変更は不要。最終的なHTTP/WS read-only serverの認証境界を先に移し、実資格情報と稼働環境には触れない。原典挙動と注入storage/実cryptoの契約をrootで確定する。

## D2: 所有するactorと即時rotation admission
並行なsnapshot/save列を各methodへ散らさずactorで直列化する。同期verifyをstorage待ちへ巻き込まず、reset失効だけadmissionで即時適用する。caller取消がaccepted intentを破棄しない。新規認証の権限を追加しないため利用者判断は不要。

## D3: 日時/予算と失敗の差
非標準Date.parse互換は黙って近似せず、Node生成canonical ISO以外をload失敗として明示する。失敗で認証を空に作り直さない。reset失敗時も失効通知・failed latchを保つことで弱めない。全体T6の製品受入ではこの制約を未完了事項として追跡する。

## D4: live ID byte上限
architectureでraw live ID合計1MiBを固定する。4096 sessionsという件数だけでは大きな既存IDの再確認でmemory上限が粗いため、追跡できない新IDを認証成功にしない。実発行32文字は4096件でも128KiBで、通常値を拒否しない。

## D5: actor guardのbirth
rootが新actorの取消境界を点検し、async fn内部でguardを作るとfirst poll前のDropで失効しないことを発見。通常fnがguardを先に作ってowned async Futureへ移す形に修正した。guard配置だけを戻す負対照で純memory fixtureのunpolled Drop assertionがruntime失敗（exit101）、source exact bytes/hash復旧/positive成功を確認。runtime終了後のloaded authority失効も別実試験で確認。

## D6: snapshot所有
mutationと同じstate critical section内でAuthData snapshotを捕捉し、その所有値をsaveへ渡す。reset admissionがData.sessionsを即時clearしても、既に受理した保存内容を後から読み直して置き換えない。saveは直列化し、stdout/actual資格情報は出さない。

## D7: pending/active失効通知の所有
T3独立点検must1により、単一worker Guardだけでなく、queued/active resetとliveから除去済みLogoutが通知責務を個別に所有する必要が判明。失効対象をowned leaseへ移し、normal完了で通知してdisarm、drop時も通知する。Rootは同じ不変条件の全経路（初回poll前/queued/active/store error/runtime終了）を列挙して試験する。

## D8: admissionとReceiver最終drainのfence
rootがexact Tokio1.54.1のmpsc Permit::sendとRx::dropを直読し、予約済みsendはReceiver最終drain後にもpushし得ることを確認した。worker guardにReceiverを所有させ、同じstate mutexでclosingを確定してからlock外でReceiverをdropする。admissionはそのmutexをreserved sendまで保持する。これにより受理成功のRequestは必ず最終drainに含まれ、drain後の送信はstate検査で拒否する。Receiver drainによるrevocation leaseのdropはstate lock外なので再入deadlockしない。
