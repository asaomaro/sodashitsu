# 構造設計: persistの所有と確定

## アーキテクチャ概要
caller側はcancel/resultだけ、blocking側はContextと全OS資源を持つ。result TはSend+'static、Context/handleは!Send/!Sync、handleはContextのborrow lifetimeを持ちresult/別thread/globalへ逃がさない。domainは借用Contextのcallback内でread/parse/plan/prepare/commitを行い、data/outcomeだけを持ち帰る。

```mermaid
flowchart LR
  store[domain store] --> gate[WriterGate / OperationPool]
  gate --> worker[blocking worker 最大2]
  worker --> ctx[thread-bound Context]
  ctx --> read[BoundedFile / ParentDir]
  ctx --> temp[PreparedWrite]
  ctx --> lease[LockLease]
  temp --> rename[commit権 / renameat]
  lease --> rename
  worker --> done[result / PendingWrite]
  store --> cancel[Cancellation]
  cancel --> ctx
```

## モジュール / 依存
- error.rs（std）: fixed Kind/Stage/TargetEffect/cleanup flag。入力やstd::io::Error本文を抱えない。
- operation.rs（runtime）: pool semaphore/worker resource guard/WriterGate、phase CAS、watch/condvar、Operation/Outcome/PendingWrite/Cancellation。IO/domainを知らない。
- file.rs（io + Linux内部）: absolute path/metadata/ReadPolicy/BoundedFile/ParentDir、dirfd/identity。Contextのliveとoperation所有を確認する。
- atomic.rs（io）: private temp生成/所有/write/rename/cleanup、operation commit権を使う。T3ではlease無しsingle-ownerを実装し、T4で対応leaseを結線する。
- lock.rs（io）: target用create-new lock/mark/flock/stale/release。atomicとの接続はparent identity/target一致、current lease確認。
- test-support/example/smoke: 一時dirでusable stateまで起動。projectの承認/JSON判定は含めない。

operation→error、file→operation/error、lock→file/operation/error、atomic→file/operation/error（T4でlockの借用検査追加）。逆向き依存/domain dependencyを作らない。nix safe owned wrapperを使い独自unsafeは導入しない。

## インターフェース / データモデル
公開APIはdesignを正典とする。各IO guardは内部にoperation trackerを持ち、違うContextやDone状態では新IOを始めない。trackerはcommit権を外へ公開しない。parent cloneは同worker内のRc共有のみ。

Shared operation stateはArc、phase/target effect/cleanup flag、std condvarとTokio watchを持つ。Contextはworker内でだけ生成し、CancellationはArc stateへのcancel/settledだけを提供する。Contextのprivate commit関数はAtomicしか使わない。watchにはphaseだけを載せ、入力や大きなresultを複製しない。resultはoneshotで一度だけ送る。

poolはstart時にtry_acquireする。slot/WriterGate guardはclosureへ移し、呼出側futureと独立に所有する。worker closureが開始前に破棄された場合にもresource guard DropがDone/slot/busyを処理する。通常/失敗/panicでは、IO guard→WriterGate→slot/Done→result通知の順に閉じる。generic Tがhandleを持ち帰れないため、resourceのdropをworker外へ遅らせない。

## 状態 / 処理シーケンス

```mermaid
stateDiagram-v2
  [*] --> Preparing
  Preparing --> Done: read-only成功 / commit前の通常error
  Preparing --> Cancelled: explicit cancel CAS
  Preparing --> TimedOut: deadline CAS
  Preparing --> Committing: Atomic commit CAS
  Cancelled --> Done: worker cleanup
  TimedOut --> Done: worker cleanup
  Committing --> Done: rename結果 / cleanup
  Committing --> Committing: 待機期限 InProgress
  Done --> [*]
```

ensure_liveはPreparingで期限を確認し、Cancelled/TimedOutでは固定error、Doneではfinished error。Committingでは取消へ戻さない。明示cancelとdeadlineは別状態にして競合時に理由を書き換えない。condvar通知はwaitとの取りこぼしを避ける同期を取り、await中にmutexを保持しない。

Async waitはresult/cancel watch/deadlineを監視。Preparingで取消成立なら即Cancelled/TimedOutにmonitorを添え、workerはslot/busyを保持して後でcleanup。CommittingならPendingWriteへresult receiverを移す。result送信前にcleanup/slot解放を終え、Finishedの直後の次操作が古いbusyを見ないようにする。

Atomicはparent/temp/fileのidentityを保ち、rename直前にcurrent parent/temp/leaseを確認する。commit権が取消より先ならTargetEffectをUnknownへ上げてrename、成功後Replacedへ。以降のerror/panic/cleanup失敗でもそのeffectをNoneへ戻さない。準備中のtemp作成/親作成とtarget effectは区別する。commit権は1操作に1回だけ。

## lock / cleanupの所有
LockLeaseはFile+exclusive advisory flockとmark/identityを保持する。stale削除側もnonblocking flockを一時取得し、age/metadata/content/path identityを二重確認する。release/Dropは現在も自分のmark/identityのときだけunlinkする。相手が差し替えた新しいfileを再帰deleteするAPIは作らない。

PreparedWriteは自分のtemp directory/fileだけを識別し、失敗後もidentity一致のentryだけをcleanupする。targetはcleanup対象に入らない。準備/commit中のDropでcleanupが失敗した場合はoperation trackerへ記録し、成功を誤表示しない。OS close/fsync/networkなど実証していない保証は追加しない。

## 設計判断 / 制約
- defaultはstdのerror型、runtime/ioはoptional。新規Node/processは不要。
- sourceと同じfsync無しatomic replacement。durability強化は後続の要件/検証を経て扱う。
- !Send handleは単なる作法より強いcompile-time境界。ContextもCloneしない。
- poolを全storeへ共有する責任はhost。複数pool/外部コード/非協調processを含むOS全体の上限とは言わない。
- Flockは新Rust peer間を強化するが旧Nodeは非参加。初回計画停止、local Linuxの試験範囲、古いpeer/network FSの未検証を移行台帳へ戻す。
- 同UIDの悪意ある置換/nonce replay、root、FS内で始まったsyscallの強制取消、runtime shutdownの有限性を保証しない。

## tasksへの申し送り
operation/guard→file/metadata→atomic（single owner）→lock+atomic接続→release smoke/docs→全体test/reviewの直列。T1–T4は安全/状態なので独立taskcheck後local commit。fixture/docsはcross/finalにまとめる。負対照はcommit/cancelのguardだけを戻して実失敗し、byte一致復元後に合格を記録する。完了したらconfig-approvalのT4へ戻り、public API/制約/試験結果を渡す。
