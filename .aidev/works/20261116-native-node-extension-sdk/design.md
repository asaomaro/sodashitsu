# 仕様: Node.js拡張SDK

## 概要 / 設計方針
`packages/extension-sdk/`へpure ESMの現在SDKと型宣言を置く。Node>=24、GNU Linuxのpipe stdioを受入対象とし、24.22.2/26.13.1の両方で検証する。組込みstream/crypto/timer/JSONを使い、runtime dependency/ビルド時変換/Rust bridgeを足さない。現在host/Rust SDKの通常codeは変更しない。約16–21product filesの独立leaf。

## 依拠する既存の事実
research F1–F7/A1–A7が出所。request.rs/reply.rs/ports.rs/flow/lines/protocol JSON、Rust SDKと実server/currentgrant testsをrootが直読した。Nodeのstream/globals/net/bootstrap原典、ECMAScript JSON章、Node24/26の実probeはresearch外部一次資料節。特にstdout.destroyのclose通知はOS FD closeではなく、pauseだけでは今回のopen-stdin probeが終了せずunrefを含むpublic解除が必要だった。新Node SDKは現repoに存在しない（web/package.jsonとfixtures/processの探索が根拠）。

## 対象 / モジュール
package.json/private exports/type metadata、src/json.mjs（bounded JSON検査/値表現）、wire.mjs（現在envelope/framer）、session.mjs（要求/event/期限/単独writer・reader）、stdio.mjs（process共通stdioの占有/解除）、index.mjs/index.d.ts、unit/実例。native host reply producerを使う試験用codec peer1file、server結合1file、smoke/docs/親進捗を追加する。配布package/registry publish・service providerは後続。

## 値 / wire / codec
- 読取JSON行8MiB−1、送信JSON行4MiB（LF別）、深さ48/node65536。8KiB以下のchunkでframing、LF/CRLF、空白space/tab/CRだけの行を無視。上限超過後は蓄積をやめ、UTF8 fatal/BOM保持後の拒否/不正surrogate/部分EOFは明示fault。EOFの非空tailを成功recordにしない。
- JSON.parse前に構文token/decoded key重複/深さ/node/標準scalarを有界に検査する。標準grammarの検証であり旧JS value正規化ではない。実parseはNode組込みJSON.parse、primitive reviverのsourceで大整数を識別する。整数tokenでi64最小〜u64最大の範囲かつ安全整数外はBigInt、小さい整数/有限floatはNumber。負のゼロはNumberの符号を保持する。範囲外の整数tokenはhost同様に有限Numberとして表現できる場合だけ扱い、BigIntを範囲外まで無制限生成しない。
- 公開JSON値はnull/boolean/標準Unicode string/finite Number/i64〜u64範囲BigInt/密なarray/plain data object。BigIntを10進token、負のゼロを-0.0でencodeする。送信の欠落paramsはundefined、明示nullはobjectでないのでInvalidInput。result欠落はundefined、明示nullはnull。
- encodeは有界walkerと標準primitive tokenを使う。循環、undefined/function/symbol、非有限数、hole、custom prototype、accessor/getter/toJSON関数、JSON.rawJSONの持込みを拒否して任意callbackを呼ばない。own data keyを通常のJSON keyとして運び、特殊keyの書換えやkey順byte一致を受入条件にしない。入力stringの長さ/出力予算を先に検査し、escape/UTF8 byteを有限に積む。
- helloは現在top-level10fields/v1/canonical nonnil UUID/userまたはproject/allow/onUnresponsive/methods/events/display/limitsを検証し初回1回だけ。rootは非空String、display/limitsは現在必要項目の型と有界JSON。methods<=64/events<=8のASCII識別子、features/panes必須。metadataをdeep freezeしreadonlyとして公開する。
- resultは現在exact id/ok/optional resultまたはerror{code,message}。SDK生成のUUIDのみを対応させる。未広告event/未知・重複responseID/2度目helloはProtocol。ext.panes/dropped/errorとdisplay.action/closedは現在shapeを検査し、その他の広告eventはbounded object payloadとして渡す。診断eventを要求の成功へ変換しない。

## Public API / 型
`@sodashitsu/extension-sdk`はローカルpackage。`connect(input,output,{helloTimeoutMs=5000})`と`stdio(options)`がPromise<Session>を返す。Session実装classはfactory内部、作者向け型はexportし、正常なSessionを直接constructorへ渡す入口は作らない。genericはowned byte Readable/Writable（objectMode/encodingなし、cancel/destroyとclose通知を行う通常Node stream）を受ける。custom stream内部のbuffer/任意コードはSDK encoded budgetの外であり、入力buffer長にも8MiB+8KiBの観測上限を置く。

- `session.hello`: readonly current metadata。
- `session.call(method,params=undefined,{signal?,timeoutMs=10000}={})`: Promise<JSONValue|undefined>。methodはhost headerと同じ上限、paramsは省略またはplain JSON object。1ms〜120000msの整数期限。機能確認はhello.methods/events、未提供methodも現在hostのunsupportedを受けられる。
- `session.nextEvent()`: Promise<Event|undefined>、single consumer。typeと明示payloadを返す。保留中の2重nextEventはBusy。正常EOFは既存queue排出後undefined、faultは排出後Error1回→undefined。explicit closeは残queueを破棄する。
- `session.closed()`: 共有Promise<CloseReport>、実SDK資源終端後だけ解決。
- `session.close()`: idempotentな終了要求。1つの共有観測Promiseで最大5秒待ち、超過はShutdownIncomplete、cleanupは継続。反復closeでtimer/cleanupを増殖せず、タイムアウト後の実終端はclosed()から観測できる。GC/finalizerに暗黙closeを依存せず、作者が明示closeする。
- CloseReport: readonly `{mode:'streams-closed'|'stdio-released',reason:TerminationReason,unresolved:number|null}`。TerminationReasonはEof/ExplicitClose/Protocol/ObservationLimit/Truncated/Transport/Internal/TimedOutBeforeSend（最後はhello待ち期限）の固定tag。最初のclosingで、分類・取消前のPending map件数（Queued/Writing/Sentと送信後timeout/Abortのtombstoneを含む）を一度snapshotする。既にreplyを渡しmapから除いたPromise値やIO資源数は含めない。終了開始時のSDK観測対象数であり、host未実行数や終了後の未完了数ではない。件数取得後の既知値を保持し、取得不能を0にしない。modeはSDKのIO owner終端の意味であり、stdioのOS FD closeやhost仕事取消とは違う。
- SdkError: 固定kind（InvalidInput/Busy/Unsupported/Protocol/ObservationLimit/Truncated/CancelledBeforeSend/TimedOutBeforeSend/ClosedBeforeSend/OutcomeUnknown/Transport/ShutdownIncomplete/Business/Internal/AlreadyClaimed）。message/stack/inspect/JSONへhost本文/params/Abort reason/任意IO errorを転写しない。Businessのcode/messageだけ明示service accessorで読む。Sessionの自動inspectも固定種別と数値だけ。

## 要求 / writer / 期限の所有
SDK内の未完要求は8件、write中/queue合計encoded8MiB（LF込み）、送信queue8件。Node Promiseはresolveした時点で値を呼び出し元へ渡したものとし、未消費PromiseにRustと同じslot保持を約束しない。SDKはその結果/Promiseをprivate mapに保持しない。

1. 受付はReady/引数/取消/予算を確認し、crypto.randomUUIDで新IDを作り、Pending mapへ入れてからwriterへ渡す。自動再送/ID再利用は無し。
2. stateはQueued→Writing→Sent。writer pumpは最大1つのscheduled immediateと1つのactive write、行の順序を保つ。最初のwrite呼出前にWritingへ移す。writeがfalseならdrain待ち、chunkの実callbackと必要なdrainを追跡し、active bytesを早期解放しない。callback前のreplyもPendingへ正しく対応させ、後の内部write完了で再挿入しない。
3. 送信前のAbortはCancelledBeforeSend、期限はTimedOutBeforeSendとしてqueue/map/bytes/listenerを回収する。Writing以後の取消/期限はOutcomeUnknownでcallerだけ解決し、ID/slotをlate reply/EOFまでtombstoneとして保持。callerがPromiseを無視しただけでは取消を検知しない。要求のAbortでsession全体をdestroyしない。
4. Abort listenerはonce+終端時のremove、reasonを診断へ転写しない。期限は最大8件の最短だけへ1timer、idle周期poll無し。書出しが詰まってもread/期限は別callbackで進む。通常replyは対応entryのみ削除/slot回収、未知・重複IDはsession fault。
5. readerはreadable/read(min(readableLength,8192))で利用可能なbytesだけを取り、空bufferではread(0)でpullしreadable/endへ待つ。短いhelloを8192bytes揃うまで待たせず、8chunkごとにscheduled immediateへ譲り、既にbufferにあるblank floodでもtimer/writeを飢餓にしない。reader即時処理は最大1、古いcallbackはclosing/generationを見て新データを追加しない。input listener/保留immediateはcleanupが所有する。

## eventと終了
event queueは32件/encoded8MiB。ext.panesは古い未読snapshotを先に除き最新へ置換、他のoverflowはObservationLimitで終了。callback内で受けたValueをqueueへ移す時に入力temporaryを解放し、古いpaneがreader予算を塞がない。callerが受け取った値はcaller所有。fault/EOFで有効queueはSessionへ残し、実IO終端後にterminalを通知して排出→Error1回/undefined。explicit closeはqueueを破棄し、次event待機も終端で起こす。

closingを開始すると新規callを拒否し、既知件数をsnapshotして要求を未送信/Unknownへ分類、Pending map/Abort listener/期限/送信待ちqueueを回収する。event queueはEOF/fault時は保持して排出し、explicit close時だけ破棄する。writerが保持するactive buffer/callbackはその終端まで独立に保持する。未完cleanupはtimeoutで捨てず、SDK内の1つのcleanup Promise/ownerが継続する。最初の終了原因を固定種別で残し、IO回収はhostの処理完了/取消成功を意味しない。

- generic owned streams: listenerを先に登録し、closingでinput/outputを各一度destroy（同一Duplexは一度）して実close通知とactive write callbackの終端を待つ。streamが既にclose済みの場合も状態と通知を照合する。壊れたcustom実装がcloseを通知しない場合はcompleteを偽らずShutdownIncompleteで継続。process共通stdioをgeneric所有へ渡さない条件を明記する。
- stdio: GNU LinuxのFIFO/socketのfd0/1、public Socket APIを持つprocess.stdin/stdoutだけを占有する。claimはconstructor中/cleanup未完了にも保持し、成功後は永久に再作成不可、失敗は実解除後だけ再試行可能。inputをpauseしSDK listener/immediateを外し、next turnとpublic unrefでSDKの読取占有を解除。stdoutはend/destroyでFD closeを装わず、active write callback/drain終端まで所有してから解除する。元のstdio FDはprocess寿命へ残るためreportはstdio-released。他OSや非対応stdioはUnsupportedとし、private _handle/強制process.exit/新native bridgeを使わない。

## 実例 / 検証 / 残scope
Node実例は同packageをimportし、現在hello/features/panes/unsupported/pane通知を処理しstderrへ固定markerと明示dataを出す。作者用JSON/型で利用できる例を記す。実serverの現在user/project登録と実WS grantで承認・有効/失効・新digest/root限定・通常restart、Rust observerとの併存を確認する。

codec unitはactual native reply producer/parse_requestとNodeを往復させ、u64/i64/f64/Unicode/None-nullと>4MiB/8MiB境界を確認する（試験専用native example、新製品依存ではない）。Node24/26でscoped unit/型検査、partial/遅いwrite/逆圧/Abort/late reply/tombstone/queue/期限/fault/EOF/実cleanup、stdio開放を検証。scripts/smokeへ--node-sdkを恒久追加し既存19本を保持。committed外部worktree/別target、cross/fresh final、修正のactual build負対照→exact復元→再点検。UI source不変なら既存frontend unitを理由なく二重実行しない。配布package/services/残UI/OS実機/正式性能は親へ未完了のまま残す。

## AC対応 / 入力の出所
- AC1: host request/reply/hello（research F1/F2/A1）とnative Value/probe（F4/外部資料）→Node codec/API/型とactualproducer往復。
- AC2: host限界F3/F4とNode stream原典/probe→上記byte/slot/event/単独writer、caller Promise所有の明示。
- AC3: Rust所有の参照F5とNode Abort/stream/bootstrap原典・実pipe→Queued/Writing、tombstone、timer/listener/cleanup/stdio解除。
- AC4: 実例入力はcurrent server登録/NoServicesとRust observer（F7/A5）、実server testへ接続。
- AC5: current標準JSON（F1/F4）、ECMA duplicate/source・TextDecoder probeからstrict検査/固定diagnostics/旧wire無しを検証。
- AC6: producerはcurrent登録/制御HTTPと同session WS grant（F7/A5）、Node実peerのscope/承認・失効/unsupportedを検証。
- AC7: F6の利用可能Node24/26とA7の現在19smoke→新20入口/別target/test-result/fresh finalと未検証明記。
- AC8: 新package/実例/型/docsの出力先は上記対象範囲、親T7のNode/package/services分担はrequirementsの対象外と前RustSDK work D2に従う。
