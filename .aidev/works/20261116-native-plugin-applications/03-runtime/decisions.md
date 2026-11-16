# 決定記録

## D1: 凍結runtime sliceを七実装taskと正式確認へ分解
- 決定: pure API値→actual context/catalog/grants→owned journal/deadline→Hub構成admission/保存report→typed call/result→router/lifecycle→認証HTTPの順。最小限のconsumer追従はproducer taskでも行い、T6/T7が全結線を完成する。未提供method/eventを広告しない。全7taskは状態/権限/protocolの重要taskcheck、local commit。T8はtest/reviewで消化してcoding/check件数へ含めない。
- 理由: current Doc/版とactual Registry/context/Grant/Journalは同じ実ownerで照合する必要があり、既存displayやordinary topologyへ任意成功を足すだけでは成立しない。01/02 producerを直接consumeし、shadow永続台帳/legacy reader/JS quirksを追加しない。
- 影響: 子の実NDJSON peer/API単独結線と、親のactualSDK/CLI/servedVue全結合は分ける。旧repo/稼働server/stateへ書かずprivate fixtureだけ。途中push/PR無し。

## D2: UI構成とsemantic対象のstrict pure値を分ける
- 決定: ConfigRequestはoperation UUID/期待SourceRevision(1..2^53-1)/7種類の変更を保持する。create/add/moveだけに現在selection(key/run/digest)を要求し、remove/close/projectは現在対象を保持する。現在宣言/実grant/期待版の最終照合はruntime ownerの仕事。SourceRevisionやparsed Selectionをadmission tokenにしない。
- 対象: semantic Selectorはkind(workspace/tab/pane)/canonical UUID prefix(4..36)/required nullable instance_id。full nil/uppercase/不正ハイフンを拒否し、曖昧さと現在scope解決はT2以降。Callerがowner key/runをcall targetへ注入しない。
- 値: CallRequestはcall UUID/Selector/公開名/64KiB params、外側70KiB/depth9/nodes4128。構成16KiB/depth8/nodes512。JsonText/PublicOperationはauthor resultとinput schemaをJSON文字列として保持し、外側JSONのNumberに変えずu64を保つ。JSONschemaを実行/評価しない。progress/effectの実意味はT3 journalが定義する。
- 検証: 9新unit＋2新compilefail、既存込み35unique pass。6single-policy negativesで指定FAILED/実rebuild/exact SHA復元→再35pass、clippy全target -Dwarnings/workspacealltarget/fmt成功。追加探索0。

## D3: T2は実admitted宣言・現在domainと実session/connectionからcatalogを作る
- 背景: 登録候補やcaller指定keyをactive runへ合成せず、current Sourceと実Authorityを一貫して読む必要がある。
- 決定: 最大32のimmutable RunContextとchecked generationをApp Brokerが所有する。candidate probe後にRegistry→Source(expected Arc/revision)→Model(generation)を共通guardで再照合し、現在main/view bindingだけを投影する。requires_project/targets/placement不適合や宣言/実run欠落はinactiveを返し、UUIDを再生成しない。encoded catalog512KiBは実JSON出力byteを数えてbusy、切り詰めない。CallerGrantはactual AuthService/Secret/Clients、catalogは同sessionのactual ConnectionGrantも要求する。
- 理由 / 代替案: 生存候補の一覧と保存snapshotを独立に合成する方式では更新競合を検出できない。runtimeはopaque admitted keyをconsumeするだけ。実keyの上限確認のみresearch A3外のtrust::instance_keyまで1回追加探索し、現在生成keyが2KiB契約内と確認した。key生成式をBrokerへ再実装しない。
- 影響: production ScreenPorts/Host/Sharedと仕様どおりPOST /api/v1/apps/catalogへ最小結線。T7で残りのstrict HTTPを完成する。pure/model fixtureのtest-only Source.publish_fixtureはHub無しsingle-owner fixture専用で、本体mutation経路ではない。HTTP検証はactual native Server/admitted Controller/AuthService/ClientLeaseを使い、SDK/実browser WSの全結合は親へ残す。初期Scope Serialize/fixture visibility/query期待400→既存403/reload Busy/admitted宣言更新待ちの失敗rawを残し修正。134unique server lib pass（新10含む）、7保護の指定FAILEDとexact SHA復元、clippy -Dwarnings/workspace all-target/fmt pass。app methods/eventsはT5/T6の実提供まで広告しない。

## D4: T3はaccepted台帳とdeadlineを一つのownerに置く
- 背景: HTTP observerやdialogの取消で受付済intent/期限/resultを消さず、実deliveryと保存の遅延settlementを区別する必要がある。
- 決定: immutable typed intentと実CallerGrant/session verifierをbounded32record台帳へ固定し、同session同intentはknown readのみ、別intent/sessionはconflict。結果のdomain/session参照を拒否する。1run未終端8・同session call20/s、受付30秒、終端5分。保持中の32record（構成とcall共通）を超えた受付はbusyとし、未終端/保持期限前の結果をevictしない。queued未配送の期限/停止はnone/rejected、実enqueue済はenqueued/uncertain。保存開始済は期限後uncertain/unknownの未終端としてactual owner settlementまで残し、遅い実保存結果で更新する。
- 理由 / 代替案: caller scopeのfuture/dropで受付を所有する方式や、タイムアウトを未実行と決めつける方式を避ける。one weak-owner taskが最寄りのdeadline/retention/rate expiryまでだけ待機し、idleはNotifyだけ。通常Host cleanupがworkerをjoinし、未settled保存はShutdownIncompleteを返す。完了結果はraw JSON文字列でu64を保持する。
- 影響: T4/T5/T7のproducer/transport/HTTPがconsumeする未接続APIには理由付きnot(test) dead_code expectationを一時的に付け、実提供時に除去する。未提供method/eventの広告は追加しない。Journal/Completionのunit入力は実AuthService/Controller fixtureを使うが、保存の実effectはT4、作者結果の実配送guardはT5の検証対象。新8を含む142unique server lib pass、10single-policy negatives指定FAILED/exact SHA復元、clippy lib -Dwarnings/check workspacealltarget/fmt pass。workspacecheckの既存extension_runtime unused Duration warningはT2と同じで、当task由来ではない。追加探索0。

## D5: T4はWeak admission tokenを実Hub workerで選択確定しactual保存reportを台帳へ渡す
- 背景: UI受付時の宣言/権限だけでは、queued中の失効や保存後cleanup errorを正しく扱えない。
- 決定: Brokerは実Hubのbounded permitを確保してからknown intentを予約し、actual Secret/CallerGrant・ConnectionGrant・strict request・Weak<Broker>だけのAppJobを送る。known同intentはqueue満杯時もread-onlyで返す。worker選択時にexpected revision/current immutable key+run+digest、実pane/workspace/project、宣言requires_project/target/placement、Registry→Source→Model→Journalとactual same-session ConnectionGrantを再確認する。pure AppEdit/close EditのChangeを実apply_changeへ渡し、caller observerとは独立に保存完了まで所有する。remove/close/projectはlive author無しでも現在対象とgrant/revisionで許す。
- 理由 / 代替案: domain Change/Publicationのactual reportを破棄してResultだけを返すと、replacement後errorをeffect noneと誤記する。apply_change_reportはactual TargetEffect/cleanup/publicationとResultを保持する。実replacement+cleanup errorはSourceへ公開されたapplied/uncertain/cleanup_incompleteとして記録し、失敗を未変更としない。Job受付後の普通のauthor停止はbindingをinactiveにして保存を完了できる。PTY作成はterminalだけの既存分岐を維持する。
- 影響: config POST change/known operationを実providerへ最小結線（T7が全strict HTTPの検証とbody予算を完成）。AppHandle/Permitは実32slot Hubの所有で別background mutation queueやdummy secretを増やさない。T3 deadline workerのjoinをHost.wait_stoppedへ移し、managerの既存panes→extensions順によりactual Hub IO完了後にjoinする。test-only selection gate/actual prepared-write gateとraw journal observationはprivate fixture専用。本体にmigration/compat reader無し。新10を含む152unique server lib pass、10single-policy negatives指定FAILED/exact SHA復元、clippy lib -Dwarnings/check workspacealltarget/fmt pass。初期test module path/placement band_top→current band-topとclippy if styleのraw失敗を残し修正した。追加探索0。

## D6: T4独立点検のtopology迂回をactual Hubの全通常変更入口で塞ぐ
- 背景: T4 R1 must 1。通常Edit/Removeはsessionだけでapp削除/移動やview削除/reanchorをでき、新しい構成admissionのgrant/revision/known IDを迂回した。
- 決定: 通常Editはpure plan後・PTY/保存IO前に、borrowed app/view識別・所属scope(workspace/tab/pane、cwd/project、binding全metadata)の集合を比較し、変わればConflict。workspace Removeも対象にapp/viewがあればIO前にConflict。focus/label/geometry/通常terminal追加など保護集合を変えない操作は従来の通常機能。guarded AppJobだけがapply_change_reportへ直接渡せる。
- 理由 / 代替案: HTTPだけの拒否では内部/別transport入口が迂回できるためactual Hubが保護する。guarded close_pane/close_tabはappに加えてviewを持つterminal/anchorも扱い、正当な削除/reanchorの道を残す。app/viewがあるworkspaceを閉じる場合はguarded app/view tab/paneを閉じてから通常workspace削除を使う。family外の自由D&D/所属変更を新規に提供しない。
- 影響: 新しい実session-only HTTP regressionでapp close_pane/close_tab、view anchor close、workspace DELETEの非破壊409とguarded closeの成功を確認。二保護を一つずつ修正前相当へ戻し、指定FAILED/実rebuild/exact SHA復元を記録。全体実行は150pass/旧fixture3failのrawを残した（旧fixtureがsession-only経路で閉じていたため）。その3fixtureをactual CallerGrant/ClientLease/ConnectionGrant/revisionの構成admissionへ更新し、対象4pass（うち1再実行）を確認。結果のunique unionは153passで全体の理由なき再実行はしない。clippy lib -Dwarnings/workspacecheck/fmt成功。T4の負対照は計12、追加探索0。05はview付きanchor/appを閉じるUIをguarded endpointへ接続する。

## D7: T5のsemantic intentへ明示keyとinstance指定を固定し、実登録版/最終配送を接続する
- 背景: 親CLI契約のKEY/--instanceに対しT1のCallRequest/Selectorがkeyとinstance kindを欠いていた。このままでは異なるkeyへの同ID intentを区別できない。
- 決定: current CallRequestへ必須extension_keyを追加し、SelectorKind::Instanceも現在binding UUIDとして解決する。旧shape alias/defaultは作らず全fixtureを現在入力へ更新する。keyは対象参照でありpermissionではなく、current domain/private admitted contextから実targetを作る。全kindのprefixはkey/binding絞り込み前に現在の実entity一覧から一意性を検査する。
- 理由 / 代替案: request外のkeyを無視して同ID判定する方式を避ける。Journal Intent::Callはimmutable Arc<CallRequest>で固定し、Full最終guardで64KiB paramsを毎回複製しない。作者app.registerはactual key/version/changedを返し、旧登録版の未送信を失効・送信済を終端まで固定する。作者返答は固定current binding/runと実enqueuedを確認し、現在登録版への置換だけでは送信済旧版を拒否しない。
- 影響: T5実装中。ScreenPortsは実register/result/typed final send/unsentを接続した段階でだけmethod/eventを広告し、既存display routeを維持する。semantic HTTPは最小consumerを置き、T7がbody予算等を完成する。子はliteral NDJSON peerで実結線、SDK/CLI/Vue全結合は親へ残す。追加探索: T1 pure入力の補完箇所と、research A10外のhost/bin/fixture.rsでliteral peerの実wire往復を確認した2件（外部一次source照合ではない）。

## D8: T5の実peer/API往復とtrusted最終provider契約を分けて検証する
- 背景: queue受付を実stdin enqueueと取り違えず、作者の登録変更/早い返答/別run返答/結果u64を検証する必要がある。
- 決定: 実Server/Controller/実auth/session/actual bindingとprivate literal NDJSON peerで、registerのactual key/version/changed、HTTP semantic list/call/known read、screen無しの実往復、同intent再配送無し、作者失敗enqueued、登録置換後の送信済旧版結果を検証する。Full/一回send/早い結果/閉鎖/登録版/未公開操作/Session失効/reanchor/別の実runは、actual Authority/Source/Model/Journalを使うtrusted provider契約試験として区別する。provider契約のclosureを実process送信の証拠には数えない。
- 理由 / 代替案: T3と同じ台帳だけをpending/resultの真実にし、実send closureのAccepted時だけrunning/enqueuedを記録する。登録置換はqueuedだけを終端、sentは固定target/旧版を保持。現在bindingを失った結果や別run/二回目は拒否する。generic displayイベントへ無検査に流さない。モデル/期限の通知とController queue postは所有境界を保ち、calleeのJSON schemaをserverで実行しない。
- 影響: 162全server lib pass＋追加foreign-run scoped1passのunique union163、pure apps36pass。12selected single-policy negativesは実rebuild/指定FAILED/exact SHA復元済。補助のforeign-author局所negativeは別のbinding owner guardでも拒否されてgreenだったため、検出成立/negative passには含めずrawとexact復元記録を残す。foreign実runにも同じ有効main宣言を与え、所有だけが異なるpositiveを再確認した。初期clippy if styleとtest-only unused warningsのrawを残し修正。clippylib -Dwarnings/workspacealltarget/fmt成功（既存extension_runtime unused Durationは以前と同じ）。T6のtarget/lifecycle全面回収とT7の最大body/strict HTTP全面確認は未完了、SDK/CLI/servedVueは04/05/親で受入する。

## D9: T6はweak Source ownerとactual face-to-instance参照で失効を回収する
- 背景: 最終配送guardだけでは既送信callのtarget閉鎖結果が期限まで残り、単純な前回Sourceとの差分だけではwatchのcoalesceで短命なviewを見逃す。
- 決定: one weak Source/lifecycle/Notify ownerがactual pending targetとcurrent private context/Authority/Source stamp/Model generationを照合し、閉鎖/reanchor/project/宣言/scope失効のqueuedをnone/rejected、sentをenqueued/uncertainで終端にする。純粋な失効更新だけを行い、accepted config IOを奪わない。成功時idle timer無し、競合時だけ1ms再確認。Broker dropでwake、通常shutdownでworkerとJournalをjoinし、Host join errorでもapp ownerのjoinを飛ばさない。
- 理由 / 代替案: display.setのactual Source+Authority+Display Model guard内でface ID→current instance UUIDの参照だけを記録する。body/宣言のコピーや別truthを増やさない。既存Display owner sweepがcurrent association/availableを照合して既存State.removedへ渡し、モデル/index/frame/本文を同じ正規回収経路で閉じる。referenceはactual face数に有界で、削除時に消す。無関係の通常faceは閉じない。Source watchの中間版を取りこぼしてもset時の参照が残るため回収できる。
- 影響: 新6を含む169unique全server lib pass、8selected single-policy negativesの実rebuild/指定FAILED/exact SHA復元、clippylib -Dwarnings/workspacealltarget/fmt成功。actual native peerのsent call、queued provider契約、real ViewLease/frameとbody、project条件、弱参照/idle/正常stopを検証。weak ownerは実sweep到達counterで待機を確認してからdropし、他のSource/Authが生存してもjoinできることを確認する（20ms idle sampleは正式CPU測定ではない）。T3 Journal unitはruntime Source失効ownerと混ぜず、実CallerGrant＋独立Journal ownerに分離して自身の期限/容量を検証する。in_paneへcurrent Doc引数を足した際のdelivery consumer漏れcompile rawを残し修正した。追加探索0。T7/full HTTPとSDK/CLI/Vue全結合は未完了。

## D10: T7は六つのexact POST入口でactual権限を本文収集前に確認する
- 背景: producer taskの最小routerはgeneric8KiB body枠に留まり、構成16KiB/semantic70KiBの契約上限を通せなかった。HTTPの既存error mappingではObservationLimitは413なので、20/s admission rateを同じErrorで返すと誤ったstatusになった。
- 決定: apps catalog/change/known operationはactual same-session ConnectionGrant、semantic list/call/known operationはactual CallerGrantだけをpreflightし、collection後handlerでも再確認する。exact path/methodで構成16KiB、call70KiB、list6KiB、catalog/known1KiBだけを許可し、無関係の入口は拡げない。bounded native JSON/strict fields/full UUID/typed current入力を共通helperへ整理し、duplicate/alias/owner注入/不正shape/depth/nodesを拒否する。known IDはread-only、同ID別intent/sessionをconflict、結果domain/sessionを分ける。
- 理由 / 代替案: 未認証の大本文を集めてから拒否する方式を避ける。raw TCPの未完了本文でも本文timeoutを待たず401/400が返ることを実serverで確認した。20/sのadmission背圧は既存Busy→429/Retry-Afterへ統一し、input予算超過の413とは分ける。rateのHTTP mapping試験は実CallerGrant/actual targetによるJournal受付をtransport前に明示rejectして準備した契約試験で、20件の実IPC/HTTP throughput測定とは呼ばない。
- 影響: 新6を含む175unique全server lib＋pure apps36pass、10selected single-policy negatives実rebuild/指定FAILED/exact SHA復元、clippylib -Dwarnings/workspacealltarget/fmt成功。64KiB paramsと70KiB/16KiB exact raw body、1byte超過、実cookie2session/connection失効/結果privacy/domain、Host/Origin/query/content-type/method、No-screen semanticを検証。追加探索0。T8でcross/fresh final/committed外部scoped smokeとAPI手順を受入し04へ進む。SDK/CLI/servedVue結合、残provider/desktop/正式資源/他OSは親/上位の未完了である。

## D11: T7 R1のURI正規性とhandler選択の不一致を固定ルートで解消する
- 背景: R1 must 1。raw URI exact policyと動的Path<String>のpercent decodingが違うため、%63all等がcall handlerへ入るのにpreflight/70KiB枠を受けない経路があった。
- 決定: semantic list/call/operationを三つの固定POSTルートにし、handlerは内部enumでだけ選ぶ。二つのapp API namespace配下の非正規/未知POSTは本文収集前に404とし、符号化/未知の経路を既知操作のaliasへ変換しない。現在の六exact入口の認証と上限を維持する。
- 理由 / 代替案: raw URIと別のdecodeで権限/上限を決める方式を避ける。実未完了TCP本文と、認証済み短本文/70KiB本文でencoded call/list/operation/changeが早期404かつ非配送になることを確認。修正部分だけをR1相当（二file）へ戻し実rebuild/指定FAILED、両source bytes/SHA exact復元→再positive。短本文の実dispatch確認を回帰ケースへ足し同じ負対照を再実行したが、検証数は重複加算しない。
- 影響: 176全server lib pass＋同じencoded regression scoped再確認（重複）、pure36を再利用。clippylib/check/fmt成功、T7 valid selected negativesは11。R2はこの修正差分だけを独立再点検する。追加探索0。

## D12: 単独runtime受入から04へ進む
- 背景: T1〜T7と正式単独test/reviewが完了。親のSDK/CLI/Vue結合は未完了。
- 決定: 212unique、66有効負対照、全7taskcheck/cross/fresh final指摘0（T4/T7修正R2含む）とcommitted外部release3入口GOを子範囲の受入とする。T8を確認taskとして完了し04へ自動前進。
- 理由 / 代替案: 子のliteral作者peerを完成Rust/Node SDKやGUIの代用にしない。親で恒久新app入口と全22+結合を実行するため、本子はexact復元したscoped設定で起動確認した。
- 影響: docs/app-runtime.mdとwalkthrough/test-resultへ手順・scopeを記録。上位T7/全移行は未完了、途中push無し。
