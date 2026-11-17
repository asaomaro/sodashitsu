# 決定記録

## D1: T2の新Core依存と段階配線
Brokerが新Core crateを使うためroot/server Cargoのruntime optional dependencyもT2対象へ追加。初回の想定literal anchorはserver manifestのoptional記法と異なりassertで止まったため、実manifestを読みruntime featureにだけ結線した。追加探索1として記録する。auth-only依存を重くしない。

private files moduleは実HTTP/startupに配線するT4までdead_code lint expectationを明示し、T1のworkspace_version単体expectを削除する。runtime consumerが無い段階に機能を告知せず、実装/単独検証を先行する。T4はnonoptional Shared配線に必要なstartup/shutdownも含め、T5は実binary/恒久smoke/関連回帰を確認する。全体scopeやparentの責務を削減せず、最後にexpectを残さない。初回移行や互換処理ではない。

## D2: 既存Source test fixtureを再利用する
- 背景: T2初回compileで既存publish_fixtureと追加helperが衝突した。
- 決定: 新しい同名helperを削除して既存test-only経路を再利用する。publication barrierだけtest-only追加する。
- 理由 / 代替案: production Source publisherを増やさず、実SourceとControllerLinkのpublicationを使う。
- 影響: initial.logのcompile failureは保持。既存helper見落としをunplanned lookup追加1として記録し、T2累計2。仮想時計テストの明示advanceは仕様変更ではなくfixture修正。

## D3: Clientsからsession失効の集約通知を渡す
- 背景: T2独立点検R1で、logout後の返却拒否だけでは実行中IOへ取消intentが届かないことを指摘された。
- 決定: 既存ClientsのRevocationSinkからwatch<()>で集約通知し、Files ownerがactive callerのactual authを検査する。
- 理由 / 代替案: 架空WS leaseやsession別の無制限listener台帳を作らず、低頻度pollingも不要。通知にsession識別子を含めない。
- 影響: lifecycle.rsをT2対象に追加。shared接点追加探索1でT2 unplanned lookup計3。既存WSキャンセル/Clients status意味は維持し、関連回帰を追加実行。新規取消規則全体をR2で再点検する。

## D4: 保存待ちは同じqueue枠を保持し、readonlyのactive枠を使わない
- 背景: T3でwrite lane1を加えると、二つ目のwriteをactive IOとして待たせる実装はreadonlyを塞ぐ。
- 決定: channelとowner pendingを共通の8許可で制限し、dispatchまでqueue permitを保持する。pendingから実行可能なreadonly/最初のwriteだけ選び、actual OperationPool2を共用する。
- 理由 / 代替案: 上限の無い内部queueやwrite待ち用active workerを増やさず、architectureのqueue8/active2/write1を維持する。queue期限は最も近いdeadlineのtimer、idle polling無し。
- 影響: T2 overload testの観測点はchannel空きから共通queue許可に更新。save_beforeはprivate service内のdeadline注入helperでpublic saveは常に固定10秒を渡す。testで短い期限を使い、実10秒の性能測定を主張しない。HTTP/Shared/transport接続はT4、T3はprivate owner自身のshutdownまで。

## D5: 有限file errorを再生成し、files routeだけ大JSONを受ける
- 背景: 既存HTTP middlewareは全errorを共通codeへ再生成し、Bytes extractorの既定2MiBもあり、fileのfixed codeと512KiB textの最大escaped JSONをそのまま通せない。
- 決定: handler/preflightはfinite Failure型をresponse extensionに載せ、middlewareでそのenumから固定errorを再生成する。arbitrary response bodyを信用して通さない。filesの6routeだけDefaultBodyLimitをLARGE_BYTESへ設定し、既存admitの認証前段とsmall/save別body上限を維持する。
- 理由 / 代替案: generic error保護を外したり全routeの本文上限を広げず、typed producerの固定codeと実際のbody限界を直接接続する。共通の401/403/413 envelopeは既存authentication_required/origin_or_host_rejected/input_limitを維持する。
- 影響: new Shared.workspace_filesは非optional、起動時にactual Source/Auth/StateFiles/RealClockへ接続し、transport drainがjoinする。ManagerGuardをClients作成直後に置き、追加fallible startupの途中もstop intentを所有する。T4で暫定dead_code expectationを除去。served Vue/CLIの入口は後続03/上位へ残す。

## D6: T5の実装差分は恒久検証と文書に集約する
- 背景: D1のとおり起動終了のproduct配線をT4へ含め、独立点検・actual shutdown testまで完了した。
- 決定: T5は恒久--files入口/実binary smoke/設定/利用文書・関連回帰を実装し、product規則を重複変更しない。doc/test-onlyなのでAGENTSに従ってtaskcheckを追加せず全task後crossへ集約する。
- 理由 / 代替案: 架空のproduct差分を作ったり同じ点検をT4/T5で二重計上せず、実検証と全体点検へ責務を置く。
- 影響: T5 taskの起動終了product予定はT4受理済みの証拠を参照する。scripts/smokeは単一fileであり、事前に推測したscripts/smoke/tasks.pyは存在しなかったため実入口を読み直した。追加探索1で02-runtime累計unplanned_lookups=4。元repo/実stateは不変更。

## D7: 現行constructorで作れなくなった過剰paneの試験入力をwireで作る
- 背景: 関連回帰panes.rsが65paneのSessionDocument::new時点でLimitExceededとなり、Server::startの非上書き検査へ到達しなかった。domain validateと同testは本familyのproduct差分に含まれず、以前のdomain上限強化にfixtureが追従していなかった。
- 決定: 有効な64paneのnative documentを作った後、JSONに新しいUUIDを持つ1workspaceを追加して不正wire入力を構成する。64paneの有効ケース/65pane拒否/現行ファイル非上書き・auth未作成の本来の検証を維持する。
- 理由 / 代替案: productの上限を緩めたりtyped constructorの失敗を成功扱いせず、拒否すべき入力だけをfixtureとして作る。旧形式/互換処理ではない。
- 影響: T5 test-only差分へpanes.rsを追加しcrossへ点検する。追加探索1で02-runtime累計unplanned_lookups=5。失敗raw server-integration.logを保持、constructor失敗は機能negativeへ加算しない。恒久process smokeの初回App effectはreplacedと誤ったため現行app journalのappliedへ修正（process-initial.log保持）。
