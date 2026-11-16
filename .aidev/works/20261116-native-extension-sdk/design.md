# 仕様: Rust拡張の現在SDK

## 概要 / 方針
新crate `sodashitsu-extension-sdk` が現在NDJSONのconsumer/producerと固定stdio ownerを提供する。public SDKの通常callとevent、実Rust例を製品hostへ結線する。Node SDKは後続の独立work。backendの新service/管理権限/旧wire adapterを足さない。

## 依拠する既存の事実
research F1–F9/A1–A7が出所。特にrequest.rs parse_request、reply.rs success/failure、ports.rs Features/NoServices/OwnedEvent、flow OUT_QUEUE_BYTES、protocol json Limits/parse、process stop/stdio、fixture server_peerをrootが直読。Tokio1.54.1 stdin/AsyncFdの一次docsとinstalled sourceはresearch外部一次資料節。現codeにSDK crateはなく、同期/非同期の既存SDKを引き継がない。

## 対象 / file見積
workspace/lock、protocol JSON input上限/defaultと試験、新SDK（lib/wire+framer/client+actor/events/stdioの約5–6modules）、unit/実pipe/実Rust例、製品serverとのSDK integration、smoke/docs。約18–22product filesを見込み、Rustだけの不可分のleafとして段階task commit。Nodeを同時実装しない。IO/permit/相関/型を跨ぐためarchitectureを実施。

## 現在wireとcodec
- 共有JSONは最大明示入力8MiB、default入力4MiBを分離（D4）。出力8MiB/既存default深さ48・nodes65536は維持。現在のhost request/default/小さいconfig/HTTP上限は変えない。
- SDK受信1行8MiB−1、送信1行4MiB（newline別）、深さ48/node65536。受信は8KiB以下のchunkで増やし、上限超過時はさらに蓄積しない。LFで区切りCRLFはCRを外す。空のJSON whitespace行は無視できる。UTF8 fatal/BOM・duplicate/非有限/不正scalar・構造超過はfault。EOFの未完行は成功にせずtruncated fault。通常EOFは独立の終了理由。
- helloは現在のexact top-level10fieldsとv=1、canonical nonnil UUID runId、user{id,scope}/project{id,scope,root}、allow/onUnresponsive、methods/eventsの既存識別子・件数を検証。root/display/limitsは型とbounded JSON、現在の必要項目を確認し、派生serviceのdataを勝手に型変換しない。helloは最初に1回だけ、2回目や異なるversionはfault。
- current resultはtype/id/okとsuccessのoptional result、またはfailureのerror{code,message}だけ。SDKが発行したUUID string IDとの一致を要求。success result欠落をNone、明示nullをSome(Null)として区別する。business errorのcode/messageは型/全frame上限内で保持するが、Debug/Displayへ本文を出さない（明示accessorで読む）。
- eventはhelloに広告されたtypeのbounded JSON object。ext.panesはtype/panes（array）、ext.droppedはtype/count（u64）、ext.errorはtype/code/messageを確認する。display.action/closed等のservice eventは現在のtype/pane UUID等を検査しpayloadをValueとして保持。genericな広告eventのpayloadはbounded Valueとして渡し、未広告typeやresult/helloの不正shapeを成功eventへ読み替えない。ext.errorは有効な診断eventであり正常replyを偽造しない。
- requestはmethodとparams（Noneまたはobject）、生成UUID string id。methodは既存header文法、paramsはnative Value/limitsで検証し、一つのwriterだけがline+LFを書き出す。callerが相関IDを指定/再利用する入口や自動再送はない。現methodはfeatures/panesのみで、それ以外はhostのstructured unsupported等をそのまま返す。

## Public API / エラー
- `Session::connect(reader,writer,Options)` async — owned Send+Unpin+'static AsyncRead/AsyncWrite。handshake完了後だけSessionを返す。Optionsのhandshake期限default5秒、1ms〜120秒。`Session::stdio(Options)` はGNU Linuxの現在pipe helper（他OSは明示Unsupported）。同processのstdio helperは成功後に二度作らない。
- `session.hello()` はimmutable metadata。`session.client()` でclone可能なClientを取得。`client.call(method,params,CallOptions)` async は `Result<Option<Value>,CallError>`。default期限10秒、1ms〜120秒。接続終了、既知未送信Busy/Invalid/TimedOutBeforeSend、開始後のOutcomeUnknown、明示host BusinessErrorを区別する。Future dropは内部のQueued取消にだけ使い、そのdropしたFutureへ公開のCancelled結果を返すAPIは作らない。開始後のdropを未実行の証明にしない。
- `session.next_event()` async は単独consumerとして `Result<Option<Event>,SdkError>` を返す。正常EOF/明示closeではqueue内の有効eventを排出してからOk(None)。protocol/IO/overflow faultでも既にqueueにある有効eventを順に返し、排出後に終了Errorを1回、その後はOk(None)。EOF/close/faultは空queueで待つconsumerもNotifyで起こす。Session自体をdrop/消費closeした場合は残queueもdropする。内部queueは32件/8MiB encoded相当。queueにある古いext.panes snapshotは同種の新しいsnapshotへ置換する。ほかのrequired eventのoverflowは明示ObservationLimitでsession終了し、黙って捨てない。取り出したValueをcallerが保持する分はSDK queue budgetとは別。
- `session.closed()` は実IO cleanup後の終了report待ち。`session.close()` async は5秒で待つ明示SDK終了、期限超過はShutdownIncompleteとして独立cleanupを継続。reportはtransport_closedと終了理由/未解決数を示す。未解決数はOption<usize>で、通常のPending件数取得後はSome(n)、取得不能なcoordinator異常ではNoneとし、finish Futureが未poll/途中dropでも取得済み値を保持する。reportはserver処理が取消されたという意味にしない。Session dropはcloseを要求するだけで、clone Clientはその後新規call不可。
- Debug/Displayは固定種別/数値だけでparams/raw/host message/秘密を出さない。service error本文/event/helloのdataは明示accessorだけ。stdoutはNDJSON、作者のlogはstderr。

## 固定owner / queue / permit
正常時はcoordinator、reader、writerの固定3task。coordinatorがIO JoinHandlesとcancel、pending map、deadline、event queue、ready/closed通知を所有。cleanup guardはpanic/dropでもIOを取消してJoinHandlesを独立drainへ渡し、実終了前にClosed/completeを発行しない（異常cleanup最大1task追加）。runtime自体の強制終了はSDKが生存を保証する対象外。
- request slot8。callのencode/queue受理前にslotをtry取得し、上限なら既知未送信Busy。送信encoded bytes総8MiB（active write/queueとLFを含む）もtry取得し、try_send容量8。受理したCommandはencoded bytes/byte permit/request slot/gateを所有してcoordinator channelへ移る。coordinatorがCommandを受け取った時点でslotをPending entryへ移し、writer jobへはbytes/byte permit/gate/IDだけを渡す。writerはrequest slotを所有しない。
- readerは1 owner、受信channel2件と論理byte8MiBでbounded。partial frameの最大8MiBと、一つのdecode中のValueは別の有限な一時領域。completed replyをoneshotへ渡す場合も、そのframeのbyte permitとrequest slotをenvelopeへ移し、callerの受取/dropまで保持。未poll完了Futureを溜めて上限を抜けない。
- eventへ移すValueはevent queueの8MiB/32件を同期検査し、reader permitを解放する。coalescingで古いpaneを先に外してから新しいpaneを入れ、旧eventのpermit待ちでread/deadlineがdeadlockしない。callerへ渡したValueはcaller所有。
- writerはjob受取時にQueued→Writingをatomic CASしてから最初のwriteへ入る。queue中に取消/期限CASが勝てば何も送らずjob/byteを回収。Writing後はcaller取消でwrite_allを破棄せず、line完了/transport faultまでownerが保持。SDK全体close時にpartial writeを中断したら以後session再開/fragment再送はしない。
- caller Futureのdropは共有gate+Notifyでactorを起こす（無制限cancel channelを作らない）。coordinatorはQueued→CancelledのCASが成立した状態（caller dropのCASを含む）だけPendingを外してそのslotを回収する（Commandがまだ未処理なら、受取/close時のCommand破棄がslotを解放）。writer側は取消済jobを捨てた時に自分のbyte permitだけを解放し、slotの解放はしない。Writing/Sentならcoordinatorはreceiverを外してID/slotを保持。timeoutもqueuedの未送信と開始後Unknownを区別する。sentの期限切れはreply/EOFまでslotを保持し、new IDへ転用しない。
- 各requestのdeadlineは最大8個、最も早いdeadlineまでSleep。idle周期tickを置かない。writeが詰まってもreader/期限は進む。正常reply/late replyは対応entryだけを取り出す。未知/duplicate response IDはfaultで、別entryを完了させない。

## EOF / shutdown / Linux stdio
通常EOFでも送信開始済みpendingはOutcomeUnknown、queuedの未開始はClosedBeforeSend。senderが閉じても仕事の成功/未実行を推測しない。coordinatorは受付を閉じ、pendingを分類して解決、IO cancel→read/write実joinとIO job/内部channel回収→Closed reportの順。Closed reportはIO transportの実終了を表し、Session所有のevent queueやcaller Futureへ渡したresponse envelopeまで破棄されたという意味にはしない。event queueはEOF/fault後もSession側へ残し、next_eventで排出する。Session drop/消費close時だけ残eventを破棄する。未poll responseのslot/byte permitはそのenvelopeがpoll/dropされるまでcaller Future側に残るが、終了したSessionは新規callを受け付けない。callerが既にdropした結果にもIO ownerの回収を適用。
GNU Linux helperはstdin/stdoutのAsFdをsafe try_clone_to_ownedし、nix fcntlで元flagsを保存してO_NONBLOCK、AsyncFdへ登録する。constructorの途中失敗とclose/dropでflagsを復元。SDKが所有するcloneとprocess globalな元FDの寿命を分け、unsafe raw FD移譲やtokio::io::stdinのblocking threadを使わない。元stdioのEOFはprocessが終了して初めてhostへ伝わる場合があり、SDK transport reportと混同しない。actual pipe/FD/flags/逆圧と終了のテストで確認する。非Linux stdio helperを成功のふりで代替せず、native親T11へ残す。

## 実例 / 検証 / 恒久smoke
Rust例は現在のnative programとして登録し、hello/実run情報、features/panesとext.approveの拒否、pane eventを処理する。stdout直書きではなくSDKを通し、stderrへ固定のready/verified等だけを出す。登録/有効・project承認/新digest/停止/restartは既存製品API/実peerで検証し、fake screenを作らない。
codec試験は現在host reply producerとSDKを接続し、>4MiB reply/8MiB境界、Some(null)/欠落、未知ID、UTF8分割/途中EOF/不正を確認。runtimeはduplex/実pipeでpartial write・取消race・slow writer中のread/期限、late reply/queued取消、full queue/未poll結果、event coalescing/overflow、constructor/shutdown/panic cleanupを検証。hostのdefault4MiBを維持する負対照も行う。重要taskcheck/cross/fresh final、修正は保護1点のactual build負対照→exact復元→正対照。
`scripts/smoke --sdk`を追加し既存18本を維持。committed外部独立targetでSDK入口と関連host/製品起動を検証し、正式testのscope/skipを明記。全体Rust/staticはshared codec変更の関連範囲で一度行い、同じ成果物で理由なく二重実行しない。Node runtimeは既存実Node peerの関連回帰で維持し、Node SDK/他OS/正式PSS/CPU/latencyは完了にしない。

## AC対応
- AC1: 現在wire/hello/result/eventとPublic API、欠落/nullの区別。
- AC2: 方向別limit、固定owner/slot/byte/event、未知ID非混線と逆圧。
- AC3: queued/writing gate、caller取消/期限/tombstone/late reply/EOF/shutdown実drain。
- AC4: SDK製Rust実例の製品登録/実往復/event/停止/restart。
- AC5: shared native codec/strict shape、固定Debug/Display、旧wire無し。
- AC6: 実現在grant/承認管理、NoServicesの広告/unsupportedと無特権。
- AC7: scoped/static/実pipe/実peer・committed外部smoke/fresh finalと未検証明記。
- AC8: 作者向け手順・例、通常Node維持とNode SDK/package/servicesをnative親に残す。
