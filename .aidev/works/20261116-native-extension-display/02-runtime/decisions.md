# 決定記録

## D1: 親のruntime境界を継承し、正式確認はtest/reviewで消化する
- 背景: 01-coreの現在値/Model/weak link/guard/event producerは独立review済み。親の02境界はactual source/Broker/Preferences/HTTP-WSまでで、rendererは03が実体を提供する。
- 決定: T1〜T6を直列で実装・独立点検・各local commit、T7はtest/reviewで消化してcoding承認時は未チェックでよい。実service/保存/transportを結線し、存在しないassetや常時trueのgrantを作らない。
- 影響: 子の単独契約を実served frame/Vue/SDKの結合受入へ広げず、親へ穴を明示する。途中push/PRはせず、子review後も次のrendererへ自動前進する。

## D2: 停止中の受理済み保存はdocument完了まで保持する
- 背景: 実IOを止めた既存終了testが、保存後に既に停止したControllerへ同期公開してPersistenceとなる退行を捕捉した。
- 決定: Source.publishは実ClientsのStopping状態に限って、閉じたscopeへの公開失敗後も保存済みdocumentの完了を反映する。Running/Faultでは拒否し、ControllerLink自体の停止後拒否を緩めない。
- 影響: Stateだけが保存後publishを呼び、全grantが閉じる通常終了時のaccepted intentを失わない。旧保存/初回移行のfallbackではない。実IO/leaseの既存testと一箇所負対照で確認する。

## D3: Hostの旧内部watch専用fixtureを除き、正規Busyを試験で区別する
- 背景: watchへ未通知で新documentを入れ、Reloadでscope公開する旧試験は、Sourceを唯一のpublisherとする現在構造では作れない。また既存registration fixtureが初期maintenance競合のBusyを必ず成功と誤認していた。
- 決定: 旧watch専用試験をactual run scopeがwatch処理前に同期失効する契約へ置換する。登録試験ではterminal Busy/effect noneを確認した場合だけ別known IDの新しい試験操作を作り、queued readのBusyはread-only再確認する。製品にはretryを追加しない。
- 影響: 無関係fixtureの負荷はtest-threads4へ制限し、実試験内の並行性/実grant/IO/Node-Rust実子は保持する。同IDやuncertainを再送して成功に見せない。

## D4: T1追加探索は別moduleのHost fixtureとmaintenance admissionの2回
- 背景: Host::ownのfixtureはextensions/tests配下にも存在した。Busyの判別にはrootがControllerのmaintain_once/maintenance_pass/operations admissionを直読した。
- 決定: 現行Sourceの引数へ全fixtureを直接更新し、既存の正常なBusyをfixtureで明示する。
- 影響: coding unplanned_lookups=2（本子の現在累計）。scope/上流の割れ目は変えない。

## D5: T2は実CRUD、sendの公開はT3の実recipient queue受付と同時に行う
- 背景: T2時点では実view/recipient queueがまだ存在せず、send成功をstubで返してはならない。T3が実queue/readiness/件数を所有することは親の凍結境界と同じ。
- 決定: T2では実Modelへつながるset/list/close/featuresだけを広告し、未実装sendは広告しない。T3で現在allowに従うsend methodと実recipient queueへの受付を一緒に追加する。登録allowとscript policyを分ける最終契約は変えない。
- 影響: 子の中の実装順を明確化するだけで、親02のscope/APIや01のproducer契約を変更しない。renderer数0は本当に購読がない現在状態を示し、固定assetやJS実行済みの成功を装わない。

## D6: 公開中fenceでRegistryとdocumentの過渡期を拒否する
- 背景: pumpはRegistry guardを持ってproviderへ入るため、providerからAuthorityを再lockできない。current documentだけを読むと、Registry更新後/document write前の短い間に、user scopeの操作が古いdocumentを使い得る。
- 決定: Sourceは唯一の同期publisherがRegistryへ入る前からdocument write後までpublishingを立て、with_currentは同じArcでも公開中なら拒否する。RAIIで全return経路を解除する。実Registry guardを別threadで保持し、実公開を止めた状態で旧documentを使うcallbackが拒否されることを確認する。
- 影響: Registry→document→Modelの順を維持し、providerがRegistryを再lockせず整合したSourceを使える。workerは正常なSource Conflictを1ms後の再観測へ回し、障害と誤認しない。これは現在の生存期間のfenceで、旧reader/互換処理ではない。

## D7: Modelだけを本文/metadataの真実とし、Brokerは有限Target indexを持つ
- 背景: pure Modelの公開listはextension owner/pane単位。画面とcleanupには現在targetの有限な一覧が必要だが、本文やmetadataを別保存して真実を二重化してはならない。
- 決定: BrokerはID→検査済みTargetのindexだけをModelと同じlockで更新し、metadataはModel.observeから取得する。closed処理は一致するversionだけindexから外す。内容は複製せず、一時snapshotは同lock内で即解放する。
- 影響: current64面のindexをTTL/pane/owner/policy回収と同時に取り除く。任意nameのmapを追加しない。index回収の保護を外す負対照で余分なtargetが残ることを実際に検出した。

## D8: T2追加探索はrequest API・過渡期fence・実peerの広告の3回
- 背景: requestは想定したdirectoryではなくrequest.rsの公開APIだった。provider側の再lock禁止とsourceの過渡期の照合、および既存Rust/Node server fixtureがNoServicesだけを前提としていたため追加読解が必要になった。
- 決定: rootが現物を直読し、正しい公開Requestを使い、Source fenceを補い、server fixtureだけを現在の実CRUD広告へ更新した。standalone controller NoServices fixtureは変更しない。
- 影響: 本子coding unplanned_lookups現在累計5（T1=2/T2=3）。追加依存はruntime featureだけでauth-only minimalを保つ。

## D9: 実接続leaseの有限queueと最後の同期受付をT3のproducerとする
- 背景: queue成功数と実JS実行は異なる。metadataは複数ownerを含むため、各ownerを別々に検査してから送るだけでは停止との隙間が残る。
- 決定: physical WSの開始時にactual ConnectionGrantのViewLeaseを一つ所有し、購読置換/解除でActionRateを作り直さない。native wireはpane_idsと5bool capabilities、frameはsubscription/pane_id/id/version/state、ACKはsubscription/message_idをstrictに読む。metadata eventはdisplays_changed、data eventはdisplay_messageとしdata_jsonへ正確なnative JSON文字列を入れる。16枠/256KiBは送信済みactiveも数え、metadata latest128KiBとは公平な一窓で交互に送る。送信済み無効データは本文を解放してACKまでcreditを持つ。
- 理由 / 代替案: Model以外へ本文を二重保存せず、最後の同期transport受付でAuthority→現在Source→Model→actual grant/readyを検査する。metadata用に同一実Registryの最大64bindingを一つのguardで照合する限定APIと、同じguard内でscope pane IDを参照するAPIを追加する。prepared tokenは作者データを持たず、metadata fenceのdocumentもWeakとする。検査後にawaitして無条件送信する方法は採用しない。
- 影響: T3は送信producer/leaseを実装し、HTTPとWS consumerは予定どおりT5/T6で接続する。その間だけ未使用producerを明示したlint expectationを置き、consumer接続時に除く。display.sendはscript-html許可のrunだけ広告し、実prepared recipient queueの受付件数だけを返す。T3 service試験のpolicy直接設定をdisk Preferences受入と呼ばない。

## D10: T3の追加読解はnative authとAuthorityの実定義の2回
- 背景: 実grantを作るfixtureのauth Commandはstate.rsにあり、Authorityの定義は想定した専用fileではなくmodel.rsだった。
- 決定: rootが現物を読み、実auth login/Clients.registerと単一Registry guardに直接接続する。固定session/真値の権限fixtureは追加しない。
- 影響: coding unplanned_lookups現在累計7（T1=2/T2=3/T3=2）。親のscope/子の凍結境界は維持する。

## D11: Preferencesの結果は単独workerと実IO settlementが所有する
- 背景: persist Operationのcaller取消/期限はstarted syscallの終了ではない。既存storage::replaceはeffect/cleanupをruntime Errorへ丸めるため設定変更の記録には不足する。
- 決定: 起動時にstrict現在preferencesをshared poolでstable readし、missingだけ一つのmemory UUID/falseを生成する。BrokerのModelと同じlockに現在document/disk fingerprintを置き、専用queue8/単独workerがactual grantと期待versionを検査する。StateFilesには同Contextで既存server lease/private parentを検査する限定接点だけ追加する。IO workerはStateFilesと実結果の保管先を所有し、期限後もsettledを待って実effect/cleanupを取得する。atomic commit後のpolicy公開/面回収もcaller futureから独立させる。
- 理由 / 代替案: workerの所有をTicket/HTTP待機に委ねず、結果保管先で取消によるoneshot結果消失を防ぐ。missing/no-opでfileを初期化せず、unknown/invalid/unsafeの修復や旧readerは作らない。
- 影響: T4はPreferences producerと起動/終了の実結線。known operation ID/session/intentを持つHTTP journalは予定どおりT5のconsumerで接続する。設定read/change consumer未接続中は限定producerのlint expectationを用い、T5で除く。

## D12: 適用後のcleanup失敗は実effectを保持し、正常終了とは扱わない
- 背景: 実PreparedWriteの一時directoryに試験所有のforeign entryを残すと、renameは成功してもcleanupが失敗する。適用済み設定を旧値へ戻したり、成功扱いで通常運転/終了を続けたりしてはならない。
- 決定: persistのsettlement effect/cleanupとworkerの実結果を合わせ、Replacedならcaller/期限に関係なく新document/policyを同Model lockへ公開する。post-readのdisk fingerprintが確定できない場合は次のCASを許可せず、cleanup未完/Unknown effectと同様にClientsをFaultへする。foreign entryは勝手に消さず、shutdownは正常完了を返さない。workerの予期しない中断もguardでFaultへする。
- 理由 / 代替案: metadata/state真実を実IOの効果へ合わせる。期限後commitの途中ではUncertainを公開し、実終了後にFinishedへ更新する。Ticket/観測futureの取消からIO取消を行わない。
- 影響: 実private file/actual grant/source/queue/操作取消/5秒超commit/cleanup失敗/実leaseの12試験と8保護の一箇所負対照で確認。負対照が失敗する経路でも実拡張/PTY fixtureを先に停止してから観測値をassertするよう試験を調整し、全8負対照を改めて実行した。単独確認の通過回数を正式unique件数へ二重加算しない。

## D13: T4 R1のblocking worker panicを実境界で修正する
- 背景: 独立taskcheck R1がmust1件を検出。actorのGuardだけではpersist poolが捕捉したblocking worker panicをFaultへ伝えられず、Finished(_)でWorkerPanic/WorkerLostを捨てていた。
- 決定: FinishedとCommitInProgress両方のboundary errorを保持し、報告をPersistenceへ、WorkerPanic/WorkerLostは実ClientsのFaultへする。実IOのpanicを起こす回帰testは修正前にRunning/Faultの不一致で指定FAILEDを確認し、生出力を保存した。effect/cleanupと適用済みpolicyの所有は変えない。
- 理由 / 代替案: actorの予期しない中断と、blocking IO境界の中断を両方扱う。単なる固定エラー試験で置き換えない。
- 影響: 追加1試験により本子Settings直接試験は13。今回fix後に9保護の負対照/現在scoped positiveを再buildし、T4 R2へ修正差分も含む規則全体を再点検する（上限2ラウンド）。初回110 uniqueは履歴とし、最終unique数へ加算しない。

## D14: 期限後の異常はIOのunwind guardで保管し、T4点検上限後はcrossへ渡す
- 背景: T4 R2がmust1件を検出。Operation::TimedOutは結果receiverを返さないため、5秒超のBeforeRead後panicはboundary errorだけでは取得できない。新しい実deadline→panic試験は修正前にRunning/Fault不一致で指定FAILEDした。
- 決定: IO closure自身がActualGuardを持ち、unwind時にはWorkerPanicを共有保管先へ残す。settled後はその結果からもboundary failureを読み、結果が欠落したままならWorkerLostとしてFaultへする。Started IOの結果欠落を通常継続へ丸めない。deadline後の正常なcommitは保管された成功/実effectをそのまま公開する。
- 理由 / 代替案: caller channelと独立した結果所有をpanicにも貫く。poll/推測成功や固定timeout成功を追加しない。T4 taskcheckの2ラウンド上限は消化済みなので、同taskの点検を別IDで再開せず、修正を直接検証してcross/正式fresh reviewへ渡す。
- 影響: Settings直接試験14。before-fix生出力2件、最終保護10箇所の負対照と全scoped positiveを現在コードへ再buildする。T4指摘2件の独立な最終判断は予定のcross/正式reviewで確認する。

D14件数注記: 「10箇所」は10負対照ケースの意。独立保護は9箇所で、同じFault判定を即時panic/期限後panicの2経路で検証する。

## D15: HTTP本文は登録renderer、actionだけpreparedを要求し、mailbox通知をguard外へ分ける
- 背景: frame.readyは本文取得/channel準備後なので、本文にもreadyを要求すると初回取得が成立しない。collapse中の明示dismissやrender失敗reportもprepared前に必要。既存ControllerLink.owned_eventはmailboxへ入れると同時にnotifyするため、現在guard内の実action受付とguard外通知を両立する限定接点が要る。
- 決定: T5の本文/dismiss/reportは実同session grant・current登録capability/pane/owner/version/policyを要求し、actionだけprepared frame/action capabilityとphysical rateを追加する。host mailboxに実queue受付と明示wakeを分ける限定producerを追加し、current guard内で一度受付、guard外で通知する。T5対象へcontroller/{runtime.rs,pump.rs}のこのseamを含める。Script bytesの戻し読みに旧grantや固定screenは使わない。
- 理由 / 代替案: prepared後だけ本文を読む循環や、guard後に無条件enqueueする競合を作らない。既存HTTP connection ownerの実20秒deadlineが遅いresponse readerを切断するため、bodyへ別の偽Drop timerは追加しない。content保持は全体4/接続2のpermitをactual body消費/Dropまで持つ。
- 影響: T5 tasksのprepared限定表現をactionだけへ明確化する（親designの取得→ready順と同じ）。Settings Ticketに実終端Instantを追加し、journal終端5分を観測時刻で延長しない。HTTP/journalへの現在producer接続であり、旧互換やscopeの拡大ではない。追加探索はmailboxの実定義pump.rsへの1回、本子累計8。

## D16: T5は実HTTPと現在grantのconsumer契約を確認し、実WS購読はT6へ残す
- 背景: Body取得はready前、actionはready後という現在順序と、実Dropまでの読取枠、同sessionの既知ID、終端時刻をconsumerで確認する必要がある。既存20秒TCP/response ownerが実HTTPの期限を持つ。
- 決定: private stateの実Server/NativeAuthority/認証loginとClients.registerの実leaseを使い、本文4/接続2/16KiB chunk、raw UTF8/固定header、版/Source/policy/lease/subscription失効、HTTP strict DTO、action16KiB例外のbody収集前grant、既知ID/完全intent/別session拒否、queue未受付effect none、journal32/pending非evict/実終端5分を検証する。物理action rate拒否は現在runtime BusyとしてHTTP429へ返す。全路線の許可を一つの現在target helperへまとめ、T3の単独checkも同helperを使う。
- 理由 / 代替案: 通常stateへ作者本文/dataを載せず、結果からも完全intent/dataをechoしない。Settings Ticketはworkerが完了Instantを所有し、読取による保存期間延長を防ぐ。通知は実mailboxへguard内で受付後、guard外で一度行う。
- 影響: 12実service/HTTP試験＋journal4＋host deferred-notify1を追加。HTTP試験のlogical client leaseは実Clients/認証の接点であり、WSプロトコルやserved Vue/frameの受入を代弁しない。T6/03/04/親へ実結合を残す。負対照11保護は全て実rebuild/指定FAILED/exact bytes-SHA復元を保存。driverの曖昧なindent一致だけを修正して最後の2ケースを追実行し、途中の9ケースは同じsource SHAで保持した。

## D17: T5 fixtureの依存APIと認証値の型を実物へ合わせる
- 背景: reqwestのrustls-no-providerはfixtureで明示providerが必要で、Secretは64文字の任意文字列でなく32byteのcanonical値だった。製品のTLS設定や認証判定を緩める理由にはならない。
- 決定: rootが現物/既存build設定を照合し、fixtureだけring providerを明示し、journalのverifier単独試験にはSecret::from_bytesを使う。HTTPは実loginと同session grantを引き続き使う。
- 影響: 追加探索2回。coding unplanned_lookups現在累計10（T1=2/T2=3/T3=2/T5=3）。fixtureの初回失敗や0件filterは通過数に含めず、最終scoped runだけをuniqueで数える。

## D18: T6は実Socketの同期受付を最後のcutoffにし、PTY窓を分離して維持する
- 背景: T3のOutbound tokenを取り出した後にawaitしてから無条件送信しては、停止/版/policy変更を飛び越える。frame64件の初期登録は既存汎用RPC20/sだけでは不足する。
- 決定: actual WS leaseでdisplay_subscribe/frame/ackを処理し、Sink poll_readyをguard外でawaitした後、ViewLease.deliverの現在Authority→Source→Model/grant guard内でstart_sendを一度行い、flushは外へ出す。ACK期限は実start_send受付時にも3秒へ更新し、準備中backpressure期限と区別する。metadata/dataは同一display一窓、既存PTY global1/公平選択/resizeは別のまま維持する。stale delivery失敗は即時再試行loopにせず、実更新/入力/watchを待つ。
- 理由 / 代替案: transport受付済みbytesの遡及消去を装わず、同じtokenを再送しない。新Display ACKはid0/最大240秒、frame登録は256秒のphysical rateを持ち、64初期frameを扱う。subscribeは既存汎用20秒、最大8KiB。全WS入力をnative JSONのduplicate/depth/node予算で読んでから現在Requestへ変換する。Pane入力/ACKの既存rateと意味は変えない。
- 影響: T6で未使用producerのlint expectationを除き、実Socketの購読/metadata/data_json/旧subscription/ACK/3秒1013/認証・Drop回収を検証する。current renderer/Vue/full SDK受入は03/04/親へ残す。次のcross/正式reviewではT4上限後fixも含む横断所有を独立点検する。

## D19: 実WSの単独契約と既存PTYの独立窓を検証する
- 背景: T6はSocketの実consumerを持つ。初期Host readyとrun context公開には小さな時間差があり、fixtureが同期unwrapすると製品動作でない起動raceを誤検知した。
- 決定: fixtureは実readyと実contextを有限なread-only待機で分け、実WS welcomeのphysical ConnectionGrantを使う。ACK/旧購読/版変更/旧closed/未ACK1013/認証失効/active body/64frame登録rate/idle producer wake/PTY窓独立を実Socketで検証する。T4上限後fixはcross/fresh reviewへ予定どおり残す。
- 理由 / 代替案: ACKのsubscription fenceは旧subscription＋新message IDを組み合わせた負の入力でも検査し、windowが誤って解放され早いdataを受けた場合はbuffer分も検出する。prepared上限試験は実装定数を参照せず仕様の64を期待し、同じ誤定数でテストも通ることを避ける。受付時deadlineは有限sleep後の実同期callbackで再基準化されることを確認する。
- 影響: T6新增は実WS9＋pure prepared容量1＋実受付時deadline1。元のPTY/runtime16をfilter無しで実行してPASSを確認。初回0件filterは受入に数えない。HTTP fixtureも既存方針と同じno-proxy/no-retry/no-redirectへ明示し、他経路や暗黙retryを通さない。D18の「240秒/256秒/20秒」の表記はそれぞれ240件/秒・256件/秒・20件/秒の意で、ACK期限は3秒。

## D20: crossで見つかった旧bodyの購読再結合を、受付UUIDのfenceで拒否する
- 背景: cross R1のmust1件。Bodyはgrant/Target/documentだけを持ち、購読を同pane/capabilityへ置換したり解除→再登録したりすると、新subscriptionで旧bodyが再認可された。before-fixの実body試験はunsubscribe=falseで指定FAILEDした。
- 決定: 本文受付の現在Source/Model/grant guard内で実subscription UUIDを固定し、各chunkの同じ最終guard内で一致を検査する。rootが制御する新しいHTTP readは新subscriptionで通常受付する。旧bodyのpermit/Arcは実Dropまで保持し、購読解除だけで枠を返したとは扱わない。
- 理由 / 代替案: 世代をwireの推測値や現在pane集合だけで代用せず、accepted bodyの所有範囲を保持する。HTTP target DTOは現在3項目のままで、alias/旧readerや新しい権限を足さない。
- 影響: 現在Target/同paneでの置換と解除→再登録を両方通す回帰test1件、before-fix FAILED/一箇所負対照/exact復元を保存し、修正後scoped positiveを再buildする。cross R2へ横断規則として再点検し、taskcheck回数はリセットしない。
