# 構造: server auth

## 概要 / 依存
server crateのauth featureがサービスを所有し、storage/sinkをportとして注入する。同期fast stateと所有するactorを分離し、外部transportからはhandleだけを使う。cryptoは共用pool、時計と乱数の制御はtest-support専用。

```mermaid
flowchart LR
  Caller[future HTTP/WS] --> Handle[AuthService handle / admission]
  Caller --> Fast[synchronous verify / credential version]
  Handle --> Queue[32 total accepted intents]
  Handle -->|reset accepted| Fast
  Queue --> Actor[one owner actor]
  Actor --> State[shared memory / short mutex]
  Fast --> State
  Actor --> Crypto[shared CryptoPool / 2 blocking permits]
  Actor --> Store[AuthStorage port / serialized save]
  Actor --> Sink[one RevocationSink]
  Drop[caller ticket drop] -. does not cancel .-> Actor
```

## コンポーネント
- auth/secret.rs/error.rs: Secretはexplicit exposeのみ、Debug redacted、fixed error分類。AuthDataやcommand/replyも秘密をDebugへ出さない。
- auth/data.rs: AuthData parse/serialize、4MiB/4096 sessions/strictなcanonical UTC millis timestamp helper。一般AuthFile shapeはunknown strip。unsupported timestampはservice initialize失敗で、AuthData parse成功と分ける。
- auth/cookies.rs: CookieName/for_session、JS trimとencode/decodeURIComponent互換、16KiB header budget。HTTP/Originの認可を含めない。
- auth/crypto.rs: CryptoPool、CSPRNG/base64url/hex-prefix/sha256/scrypt(14,8,1)/ct_eq。2permitsをblocking closureが所有し、awaitするcallerが消えてもpermitを残す。純粋crypto testsにも使える最小API。
- auth/ports.rs: AuthStorage boxed Send future、単一RevocationSink。storageとsinkは信頼するbackend境界。storageはErrを返し、panicしない契約。sinkはstate lock外で同期適用し、失敗を捨てるevent queueにしない。
- auth/model.rs/state.rs: loaded/data/memo/live insertion order/pending rotations/failed/closing。全state操作は短いstd Mutex、await中に保持しない。clockはSystemTimeで、test-supportだけManualClock/固定entropyを注入できる。
- auth/operation.rs: oneshotと完了bitを所有するOperation。wait_untilでtimeoutしてもreceiverを保持、取得済みはAlreadyCompleted。受理済requestはoperationと別寿命。
- auth/worker.rs/mod.rs: clone handle/try admission/actor loop/初期化・mutation・保存。actorはsenderを持たない。全sender drop後も受理済queueをdrainする。guardはReceiverも所有し、worker取消/panic/終了時にauthorityをfail-closedにしてからReceiverをdrainする。queued/active resetとLogoutは通知責務をowned revocation leaseへ移し、取消にもdropで通知する。

## Admissionとrotation不変条件
通常commandはinput全体64KiB以下/全体permit32/channel枠を予約してsend。permitは実行終了までrequestと一緒に所有するので実行中+queued<=32。受理前失敗はstate不変更。admissionはstate mutexをreserved send完了まで保持する。worker guardは同mutexでclosingを立ててからlock外でReceiverをdropするため、最終drain後へ予約済みsendが残らない。

resetは予約後state lock内でpending++/known live ID capture/session clearを行い、予約済枠へsendする。phase flagをworkerが受信するまで遅らせない。pending>0ならfast verify/version/login/issueは拒否。workerはinitializeがまだ必要ならloadするが、pending flagでロードした旧資格情報を有効にせず、reset実行時にもloaded sessionをclearして空snapshotを保存する。resetの途中のすべてのErr経路はpendingを減らしfailed latchと失効通知を確定する。通常終了前に落ちたresetはleaseのDropが同じ通知/失敗確定を行い、queued requestごと破棄されても対象IDを失わない。Logoutもlive除去前にleaseを作り、保存失敗でも通常tailで通知、途中取消はDropで通知する。複数reset間で一時的に有効にしない。

```mermaid
sequenceDiagram
  participant C as caller
  participant H as handle/state
  participant A as actor
  participant S as storage
  C->>H: submit reset / reserve capacity
  H->>H: pending++ / clear live authority
  H->>A: owned reset with revoked IDs
  Note over H: verify/version denied while pending
  A->>S: previous accepted save completes first
  A->>A: fresh token / empty sessions
  A->>S: save new snapshot
  A->>H: notify revoked / finish pending
  A-->>C: reply if ticket still exists
```

actorの現在のlogin/issueはcrypto後とsave後にもversionを見る。途中にreset admissionが入ったら古い版のIDを返さない。現在のsaveが既に古いsnapshotを保持していても、resetの新snapshotが必ず後に保存される。epoch0/touch/prune/duplicates/live orderはdesignとoracleに従う。

## 有界性と停止
AuthData4MiB、sessions4096、accepted32×input64KiB以下。snapshotはqueueへ持たせずactor内に同時1つ。live IDは追加で合計1MiBに制限し、追跡できない新IDをverify成功にしない（失効通知対象を欠損させない）。通常4096×32文字はこの範囲内。reset payloadへ移したlive列はclearされ、pending中は増えない。

Shutdownは予約成功時にclosingを設定し新admission/verifyを拒否、先行intent後にtouch保存してloop終了。worker guardは異常停止でもclosing/failedとmemory失効を適用する。sink panicは捕捉しfail-closed、service失敗をtransportへ伝えるstatusを公開し、後続serverはそのとき接続も閉じる責務を負う。callbackのtrusted側が任意に秘密をログへ出すことまでlibraryは防げない。

storageが永久停止した場合、OperationのtimeoutはPendingを意味し、save futureを捨てて次snapshotへ進まない。memory/worker数の上限を保ったままservice pendingを診断できる。実IOの完了/取消/結果不明は後続persist adapterが既存OperationPoolの契約で確定する。runtime終了前に受理済仕事のCompletionを待つ。

## 構造判断 / tasks申し送り
HTTPと一緒に作る案では認証失効の所有検査が埋もれるため、このauth subsystemを独立受入する。通常methodごとのasync lock列よりactorの受理済intent所有を採る。resetだけ例外に即時admission失効を置く理由をテストで固定する。

T1原典/corpus拡充とsource監査、T2data/secret/crypto/cookieの基礎（重要taskcheck）、T3actor/fast state/ports/operationと並行試験（重要taskcheck）、T4release/docs/台帳/全体checks、T5外部16smoke/fresh final/local着地。rootが全実装/一次照合、点検だけ独立context。task別local commit、途中push無し。
