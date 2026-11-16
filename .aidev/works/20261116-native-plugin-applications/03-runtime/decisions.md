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
