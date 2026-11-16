# 構造設計: Rust SDKの固定owner

## アーキテクチャ概要
現在hostと新SDKの間に旧wire adapterを置かない。generic JSONの方向別上限、SDK wire/framer、async call/event所有、Linux stdioを分ける。Node SDKは別work。

```mermaid
flowchart LR
 User[Session / Client / Events] -->|Command: slot+bytes+gate| Coordinator[coordinator / Pending map8]
 Coordinator -->|job: bytes+gate only| Writer[writer / partial write owner]
 Writer --> Host[現在host stdio]
 Host --> Reader[reader / bounded framer+decode]
 Reader -->|encoded byte permit| Coordinator
 Coordinator -->|Response envelope: slot+input permit| Caller[caller Future]
 Coordinator -->|bounded data / pane coalesce| Events[Session event queue]
 Coordinator --> Drain[IO guard / cancel+join]
 Drain --> Closed[Closed report: actual IO end]
```

## コンポーネント / モジュール
- `crates/protocol/src/json.rs`: 最大明示入力8MiBとdefault4MiBを分離し、現在のnative parser/encoderを共通利用。既存host requestの通常上限は維持（research F5/F6/A1）。
- `crates/extension-sdk/src/lib.rs`: public Options/CallOptions/Session/Client/Event/CloseReport/Errorの入口、固定Debug/Displayとimmutable hello。SDK自体にCLI/認証/保存/host管理権限を持たせない。
- `codec.rs`: bounded chunk framerとcurrent hello/result/diagnostic/event/requestの検証。raw bytes/ValueとSome(null)/Noneの区別。read上限8MiB−1とwrite4MiB、depth48/node65536。stream/processを直接所有しない。
- `runtime.rs`（必要ならclient/eventsへ分割、合計約3modulesまで）: 固定coordinator/read/write、Command→Pending→Responseのslot、byte permits/atomic gate、deadline、event queue、Ready/Closed watchとcleanup guard。UIやOS固有handleを知らない。
- `stdio.rs`: Linux OwnedFd/nonblocking/AsyncFd adapterとstdio singleton/flags復元。Rustのunsafe raw ownership移譲を使わず、generic transportと同じruntimeへ渡す。非Linuxは明示Unsupported。TokioのIO/timeを有効にしたruntimeを利用条件として明記（author exampleはenable_all相当）。
- unit/実pipe/実例・server SDK peer test: codec producer/consumer、cancel/partial IO/期限/budget、OS FD/flagsと製品登録/承認をそれぞれ実行。実例は通常のnative programで、test-support fixtureだけの架空SDKにしない。

## Public型 / data ownership
Sessionが接続寿命とevent受取を所有し、client()は並行call用のclone。Session dropはclosing要求、消費closeは実IO終了待ちと残event破棄。Client cloneはSession終了後に新call不可。helloはArcのimmutable metadata。next_eventは単独consumer `Result<Option<Event>>`、閉じた後は有効queueを排出し、normalはNone、faultはError1回→None。終了時は待機consumerを起こす。
Callは生成UUIDとOptions期限を持ち、現在のrequestに対応する `Result<Option<Value>,CallError>`。Noneはresult欠落、Some(Null)は明示null。BusinessErrorのcode/messageは明示accessorだけ。Debug/Display/terminal reasonへraw/params/任意IOエラー本文を入れない。

| 資源 | 一意のowner / 移動 | 解放条件 |
|---|---|---|
| request slot（8） | Client受理前→Command→Pending→必要ならResponse envelope | 未処理Command破棄、Queued取消のPending除去、late reply/EOF、callerのresponse poll/drop |
| encoded write bytes（総8MiB、LF含む） | Command→writer job | writerのdiscard/実write終了/fault cleanup。slotとは別 |
| decoded input bytes（総8MiB） | reader packet→coordinator→responseの場合envelope | event queueへ移す時はreader permit解放。responseはcaller poll/dropまで |
| event32件/8MiB | Sessionの専用queue | next_event pop、同種pane置換、Session drop/消費close |
| IO handles/JoinHandles | reader/writer実task +coordinatorのcleanup guard | cancel後の実join。Closedはこの後だけ |

受信chunk/frame/一つのdecode Valueは別の有限な一時領域。全体はencoded dataの論理予算で、Rust allocator/heap/PSSの同一値を保証しない。callerが取り出したValueを保持する分はcaller所有。未poll完了Futureにはresponse envelopeがslot/byte permitを保持するため、SDK内の未消費結果を無制限に溜められない。

## call状態 / 処理シーケンス
1. ClientはReady確認→request slotをtry取得→bounded encode→byte permitをtry取得→Command channel8へtry_send。どこかで拒否なら既知未送信、保持資源をそのownerがdrop。未pollのcall Futureは要求を送らない。
2. coordinatorはCommandのgateを検査し、PendingへslotとID/deadline/oneshot senderを入れてからwriterへjobを渡す。jobにslotを入れない。未処理の取消済Commandはwriterへ渡さず、そのCommandのslot/byteを解放する。
3. writerは最初のIO前にQueued→Writing CAS。Cancelledならjobを捨てbyteだけ回収。Writingに入った後はcaller dropではwrite_allを中断しない。SDK全体close/faultだけはpartial writeを終端し、そのsessionを再開しない。reader/deadlineはwriterと独立に進む。
4. caller dropはQueued→Cancelled CASを試みNotifyする。coordinatorがCancelled entryを外しslotを解放。CASがWriting/Sentに負けた場合はpending senderだけを外し、late reply/EOFまでID/slotを保持。公開のCancelledBeforeSend結果APIはない。
5. deadline/closedによるknown-before-send判定もQueued→Cancelled CASが勝った場合だけ。Writing/SentならOutcomeUnknownとしてsenderを一度解決し、deadlineを外すがPending/slotはlate replyまたはsession終了まで残す。gateのloadだけで未送信を主張しない。
6. replyは該当IDのPendingだけを除去し、Value/BusinessErrorをsenderへ渡す場合にslot/input permitもresponse envelopeへ移す。期限切れ/drop済みならreplyを捨ててそのslot/inputを回収。未知/重複IDはprotocol fault。writer内部完了通知はreplyと別で、replyが先に届いた後の内部通知は無害に処理する。
7. deadlineは最大8個、最も早い時刻までSleepし、idle pollを置かない。Notifyでcaller dropをcoalesceして全Pendingを再確認する。mutexをawait越しに保持しない。

## event / cleanupシーケンス
coordinatorがbounded EventQueueへ同期移動。ext.panesはqueue内の古い同種を先に除去してbytesを差し引き、最新stateだけを入れる。ほかのrequired eventのoverflowはObservationLimitでclosing。event queueの古いdataがreader permitを保持して次のpaneが永久待ちする形にしない。
通常EOF/close/faultでは新受付を閉じ、queuedはCAS取消でknown-before-send、開始済みはUnknownで解決し、IO cancel→実read/write join→IO channel/byte回収→Closed report。event queueとcaller Futureにあるresponse envelopeはそれぞれのownerへ残す。Closedはtransportの実終了であり、保持data/すべてのheapやhost仕事の消滅を意味しない（D8）。
cleanup guardはcoordinatorの異常drop/panicでもcancelを送り、所有JoinHandlesを最大1つの独立drain taskへ移す。まだjoinしていないのにcompleteを出さない。closeの5秒期限超過はShutdownIncomplete、drain所有は継続。runtime自体の強制破棄後の存続をSDKが保証するとはしない。

## Linux stdio / 起動境界
safe AsFd.try_clone_to_owned→元flags保存→O_NONBLOCK→AsyncFdの順。途中失敗は既に作った登録/clone/flagsをRAIIで戻す。登録中にFDを別のものへ差し替えず、排他stdio ownerを成功後に再作成しない。owned cloneとprocess global元FD0/1を区別し、元FDのEOFはprocess寿命まで来ない場合がある。actual pipeでread/write/逆圧/flags/FD cleanupを検証。非Linux stdio helperはexplicit unsupported、generic transportと他OSのnative実装/実機受入は別。

## tasksへの申し送り
T1 sharedJSON/wire+framer、T2 runtime/call/event/cleanup、T3 Linux stdio、T4 実Rust例/製品peer/文書/恒久smokeの順を想定。T1–T3は重要taskcheck、T4でproductの所有/権限を直す場合も重要点検。約18–22filesなのでRustの不可分leafとしてtaskごとのcommit、Nodeを混ぜずsubtask化しない。全cross→正式scoped/外部smoke→fresh final、修正のactual build負対照・strict復元・再点検。design R2のdata/IO修正が独立再点検未実施だったことをreviewへ明示し、この構造のownership表/終了順で照合する。

## review R1による終了レポートの具体化
CloseReport.unresolvedはOption<usize>。coordinatorがPending件数を取得して通常finishを作る時にSome(n)をguardへ同期移動し、返却Futureが未poll/途中dropでも独立drainへ残す。件数を得る前のcoordinator異常はNoneで、不明を0件と断定しない。IO終了/data所有/最大1drainの規則は維持。
