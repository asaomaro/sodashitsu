# 構造設計: 拡張hostの所有と失効

## 全体構造 / 依存
```mermaid
flowchart TD
 API[Controller handle / try one operation] --> REC[Finite reads / reconcile]
 STOP[stop_now / snapshot publish] --> CORE[Short mutex Core / epoch / authority]
 REC --> CORE
 CORE --> SPAWN[Final check + synchronous spawn + register]
 SPAWN --> RUN[Run runtime / fixed pump + monitor]
 RUN --> WORK[Two request workers / packet owned]
 WORK --> PORT[Trusted async service Ports]
 PORT --> AUTH[Authority guarded mutation]
 AUTH --> CORE
 WORK --> REPLY[Completed reply / outbox]
 REPLY --> PROC[Existing process transport]
 RUN --> LOG[Bounded log / exit / closing]
 MAINT[One weak maintenance task] --> REC
```
controller feature依存はstore+process+json-values+getrandom。domain/server/service adapterはPortsへ後続結線し、protocol/config/storeへ上位依存を戻さない。source/fixtureはroot比較、上流doccheck/実装taskcheck/final reviewは内部契約だけ。

## モジュール / 公開境界
- mod.rs: Options/Controller/管理operation try permit/maintenanceとpublic reexports。全体組立て。default std-onlyへ影響させない。
- model.rs: Core/Desired/Status/RunId(UUIDv4)/ExitReason/Backoff/SessionSnapshot/Authority/RunRecord、bounded view/log cacheとscope関数。authority CoreはRegistry fenceのstd mutex、管理台帳は別State mutex。D9のState→Registry順だけnestする。clockはUTC epoch millisecondsとmonotonic経過を分離する。
- reconcile.rs: IO pool2のoperation結果分類、root2並列/5秒、設定/state/approvalとprune、completed desired差分、唯一startOneの再確認順。store wrapperから生のread failureを空設定へ混ぜない。
- runtime.rs: final locked admission+syncspawn、registry revoke/closing/stop and completion、launch preparation、single weak maintenance driverの期限計算。public transport async entrypointは互換維持し、内部sync入口をcontrollerだけへ渡す。
- pump.rs: fixed stdout/monitor、処理pool2/packet permit、request decoder/reply/error、mailbox global8MiB、Outboxとtransport、stderr LogBuffer、batch/yield。完成payloadのenqueueにもAuthority確認。
- ports.rs: boxed async HandlerResult/BusinessError、trusted service capability/owned-resource ports、bounded wire/hello/panes/event helper。結果JSONは既存証明付き型、native schema解釈はPortsがraw paramsで行う。
- actions.rs: screen権限→desired/stale検査→単一write追跡slot→store→確定結果→失効/reconcile。Pending settlement監視は同じ予約枠で1件だけ。

## 共有state / lock順
1. 管理APIはSemaphore1をtry acquireし、失敗はBusy。queueを作らない。async操作中もこのpermitのみ保持、Core mutexを保持しない。
2. authority CoreとState lockは短く取得して入力をclone/snapshotし外してからIO/await/一般Portsを呼ぶ。nestはState→Registryのみ。再適用時にepochを比較。Stopはpermitを取らずRegistryを直接失効し、Registryを解放した後でStateを片付ける。
3. Authorityのwith_run/with_paneはCore lock内でrunId/epoch/active/scopeを検査して同期closureを実行する。closureは再入禁止/短時間/await不可。非同期adapterはawait後のmutationでも必ずguardを使う。
4. LogBuffer mutex/mailbox mutexはCore lock外で取得し、逆順にもCore取得を持ち込まない。stop時はCore内でrevoked flagとStopHandleだけ更新、close callbackはlock外。pumpはmailbox/logを解放してからauthority/Coreへ。
5. Pending write slot予約はCore内、worker resultはCore外で待つ。追跡中は全新規起動を拒否。slot occupiedなら次writeを開始しない。

## 所有 / Drop / 実子32枠
Controller user handleと内部Sharedを分け、maintenanceはWeakだけを保持する。user handleの最後のDropはstop_now、worker/pumpがSharedを保持してもuser lifetimeを延長扱いしない。
RunRecordはcurrent authority/runId/digest/epoch/stop/completionを持つ。pump/monitorの固定tasksがProcess Arcとreceiver/LogBufferを所有する。stopRunは先にCoreからcurrentを除去しrevoked→closingへ、所有資源closeを一度呼び、process stopを開始する。closing含め32なので急速restartでも実子が増え続けない。leader reaped/timeoutなし/group signal errorなしのcompletionでslot解放。IO drainedはEOFまでのデータ保持の印で、abort/join済みとの判定を混同しない（D13）。late result/exit/timerはcurrent識別子不一致を検査し破棄、lastExit同runIdの終了code/signalだけ追記可。

request workerはpacket（byte permitを含む）とrun別decoderを所有し、借用RawJsonをclosure内だけで扱う。poolは待機queueなし、runが保持する未処理packetは1個。poolBusyならpumpが短いtimerとrevocationをselectして再試行し、別spawnを作らない。Operation timeout/dropでもworker終了までpool slotとpacket permitが残る。workerが復帰しなくても2枠から増殖しない。Handler futureはruntime Handle経由で駆動し、authority revoke/2秒deadlineでdropする。catch panicではrunのdecoderへhandler_failed1回相当を反映し、通常のbusiness errorは反映しない。

## 保持資源の上限 / 追加拒否
- management1、pending write1、IO worker2、request worker2、process active+closing32、fixed tasks各run2+既存transport tasks、maintenance1。
- workspaces1024/panes8192/wire4MiB、desired最大16+32*16、project root32。scope tableはworkspace上限に従う。
- process/stdout/stdin/line読取りは既存枠を継承。run Outbox512/8MiB、mailbox各run32件/全体8MiB。panes更新はdirty flagから必要時生成、古いsnapshotを複製しない。
- current stderr各run200×4096 UTF16、終了済みlog全体32件/8MiB LRU。view一覧に本文を載せない。evictionはdroppedへ加算。
- JSON scratch/output/workはjson-values既定。処理2workerなので増殖しないが、allocator overheadを含む全RSS保証ではない。
原典より保守的な実子/handler期限/snapshot/retained log/mailbox枠は追加拒否としてdocsへ書く。system call/信頼portの同期blockを強制abortできる保証はしない。同期spawnやguard closureに要する時間はfence取得前のstopを遅らせ得る。3秒は同期失効後のmanager待機部分の上限。

## シーケンス / 失敗
reconcileはepoch Eでread→失効承認の停止→desired差分→順次startOne。startOneはconfig/approval/state→blockingprepare→再read→Core(E/current/digest/枠/root/writebusy)→syncspawn+register。stopは任意await中にEを進め、後から返るread/prepareは捨てる。spawnとstopは同じmutexで直列化され、stopが先なら起動せず、spawnが先なら登録済み子を停止する。

failed spawnもrunId付きlastExit/spawn_failed/backoffへ。正常code0かつsignalなしはexited、その他はcrashed等の理由、D2の追加処理制限はnot_readingまたは処理資源拒否として固定診断を出す。finish/revokeは一度だけ。approval pollで失効したprojectはconfig timeoutでも停止し、disabled timeoutは現run維持/新規見送り。保存Pendingではslot保持/隔離停止/確定読込み待ち。

## 差分分割 / 検証への申し送り
T1 state/authority/lifecycle→T2 reads/reconcile→T3 atomic spawn/stop→T4 pump/ports→T5 actions/maintenance→T6 release fixture/docs→T7 test/review。重要T1–T5は個別taskcheck、T6 fixture/docsはcross/final、T7は自前差分なし。約25製品fileの一つのcontroller結合として単一work/段階commitとし、service/package本体を混ぜない。原典oracle184ケース、実store/子・停止gate・Pending・queue制限と外部全smokeを検証する。
