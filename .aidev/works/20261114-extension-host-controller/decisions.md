# 決定記録

## D1: 有限の直列操作と独立した同期失効
- 背景: research F1/F3/F8。stopが設定/handler待ちやcommand queueの後ろになると停止後spawnを防げない。
- 決定: controller操作はtry-admission1件（busyを返す）、短い同期mutexでepoch/run権限を保持し、stop/snapshot更新はその独立入口で即時失効する。Linux spawnは内部同期入口を作り、最終検査→spawn→run登録を同じcritical sectionで行う。既存public async APIは維持する。
- 理由 / 代替案: 常駐actorの無制限chainやawait中mutex保持を避ける。上位はBusyならまとめて再試行する。user確認が要る製品方針変更ではなく、承認済みの安全/軽量制約の具体化。
- 影響: design/architectureでlock順と所有を固定。外向きFIFOを無制限に溜めない。

## D2: closingを含む実子32枠、有限処理workerと期限
- 背景: 原典active32のほかclosing Setはrapid restartで増え得る。Rustの追加拒否を隠さず軽量な資源予算を守る。
- 決定: 実子はactive+closing32、operation IO pool2とrequest処理pool2。request/ports処理は2秒の期限、超過/Busy/未確定処理は権限失効と停止で増殖を防ぐ。既存input/outbox/transport枠は維持。
- 理由 / 代替案: closingを無限に増やしてactive32だけを主張しない。handlerをasync event loop内で無制限に処理しない。OS syscallやtrusted synchronous portは強制abortできず、終了までworker枠を保持する。
- 影響: 原典より保守的な拒否（短時間の再起動待ち/処理期限）としてdocs/testに明記。性能改善率を推測しない。

## D3: service portsの操作時権限と実装済み機能だけの広告
- 背景: domain/display/tasks等は親T8以降で移植する。controllerだけでservice本体を実装済みと偽装しない。
- 決定: 信頼されたRust Portsへsession/機能/handler/所有資源closeを接続し、Authorityでrunとpaneを副作用直前に同期再検証する。async portはawait後もAuthorityのguardを通す契約。helloにはそのportが提供するmethodsだけ載せる。
- 理由 / 代替案: 旧serverのmockを製品機能として公開せず、後続adapterが安全に結線できる境界にする。
- 影響: 実Node/native fixtureは認可と寿命/往復を実動検証し、service完全移植とは分ける。

## D4: 未確定write追跡の予約と全体の保持枠
- 背景: design doccheck round1 should1はPending slot満杯時の次write受付が未定義と指摘。rootはlastLogとmailboxのrun別保持が全体で増える点も確認した。
- 決定: write開始前に追跡slot1を予約し、Pending/取消/timeoutはsettlement/結果回収まで保持、次writeはBusy、新規起動は全体保留。mailboxは全run共有8MiB、終了logは全体32件/8MiBのLRU、panes待ちはdirty flagとする。
- 理由 / 代替案: 未確定writeのmonitorを捨てず、実行数を掛けたpayload保持を抑える。log evictionは既存droppedへ加算し制約を隠さない。
- 影響: design補足として再点検、architecture/tasksへ反映。原典より保守的な保持/拒否であることをdocsへ引き継ぐ。

## D5: 単一controller結合を段階commitで実装
- 背景: authority/read/spawn/pump/actionsの所有不変条件は共同検証を要するが、製品範囲は約25fileでservice本体を含めない。
- 決定: 不可分の一つのworkを7タスクの直列commitにする。T1–T5はtaskcheck、T6はcross/final、T7は検証工程のみ。
- 理由 / 代替案: 小さな公開境界ごと別workへ増殖させず、実controllerの結線を今回完了する。独立して移植可能なservice/packageは親の次workへ保つ。
- 影響: local task履歴を保持し、全体完了前のpush/PRを行わない。

## D6: 原典抽出harnessの依存漏れをテスト失敗から訂正
- 背景: T1初回比較で原典exit100件が全てrunningを維持し、Rustのexited/backoffと不一致。rootが原典finishRunを再読し、wrapperがpluginOperations.stoppedを供給しておらず原典onExitのcatchで処理が途中終了していたことを確認した。
- 決定: 原典bodyは不変のままfixed pluginOperations.stoppedを供給し、wrapperのnoteを収集して「extension exit handling failed」が無いことをassertする。fixtureを再採取する。
- 理由 / 代替案: 誤ったharness結果へ製品状態遷移を合わせない。原典に異常が無い経路の比較を成立させる。
- 影響: 初回不一致の生出力をt1-initial-fixture-failure.txtへ保存。製品bug修正ではなくoracle依存補正。dates1032ケースも原典Node Dateから追加。

## D7: bounded readの分類とpruneの保存責務
- 背景: T2はread/desired/再確認を実装し、mutating actionsとPending追跡はT5で一緒に完成させる。
- 決定: Pass.effective_desiredはtransientでも既存projectの承認失効を独立適用する。root pruneの候補検出はT2、実際のapproved-only保存/再readはT5の単一write slot経由にする。project file readsも共通pool2に合わせ2つずつ進める。
- 理由 / 代替案: read helperの中に結果追跡の無い保存を作らず、Busy/timeoutを確定rootなしや確定設定としてcacheしない。file数が多いと全体passは各file2秒の複数batchになるが、stop/epoch失効は独立する。
- 影響: T2modelにwatch通知を加え、stop/invalid中read futureを破棄してcommon operationを取消す。persist Kindのvariant位置がアンカーになかったためerror.rsを検索/直読（unplanned lookup1）。

## D8: 確定disabled破損とroot探索失敗を保守的に優先
- 背景: T2 taskcheck round1 must1/should1。effective_desiredはtransient時に確定StateLoad::Failも捨てており、force root失敗はsaw_timeoutにしか反映しなかった。
- 決定: StateLoad::Failが確定したpassは他のreadがtransientでも全disabledを適用する。State自体がtimeout/Busyならこの印を立てず現実行維持。root解決失敗は旧bindingを既存scope用に保持してもtransientにし新規起動を見送る。
- 理由 / 代替案: 原典reconcileのtransient早期returnは組合せState破損を維持するが、Rust側では要件のfailclosedを保守的に優先する。root再検証に失敗した状態で新しいcommandを起動しない。
- 影響: 原典との保守的な追加拒否としてdocsへ記す。2ケースのfix-only revertでそれぞれ失敗し、negative-transient-disabled.txtを保存、cmp復旧後files9/model8tests pass。designの確定StateLoad::Fail/期限切れ新規見送りを具体化。

## D9: authority fenceとlifecycle台帳のlockを分離し順序を固定
- 背景: T1のRegistryはopaque Authority domainとして独立検証済み。全てのstatus/view/logまで同じmutexへ入れるより、権限失効のcritical sectionを小さく保つ方がstop/guard契約を明確にできる。
- 決定: authority/snapshot/root/controlled-child StopHandleとslotはRegistry fence一つ、desired/status/current runの管理台帳は別State mutexにする。nestはState→Registryだけ、stopはRegistryを解放してからState。唯一spawnはState内のdesired再確認後にRegistry内でepoch/root/枠→syncspawn→grant/child登録を不可分にする。
- 理由 / 代替案: registry guard中にstatus/Portsへ逆向き再入しない。Coreを一つの巨大mutexに統合しない。public low-level asyncspawn APIは維持し、内部sync入口だけcontrollerに渡す。
- 影響: T3 taskcheckで新しいlock規則全体を点検する。同期spawn/OS syscall/Authority内trusted closure自体の停止時間は保証できず、3秒はfence取得・失効後のprocess manager待機の上限である。未完了ExitReportではclosing slotを解放しない。

## D10: 停止世代の管理operation結果もStaleにする
- 背景: T3の実prepare gate testで、停止後spawnは防げたがreconcileがstartOneのStaleを捨ててOkを返していた。
- 決定: 最終epochも再確認し、停止した世代のstart futureはStaleを返す。fixだけrevertのnegative-stop-generation.txtで失敗、cmp復旧後に成功。
- 理由 / 代替案: 呼出側に停止済み世代の完了を成功と誤認させない。test gateはassert前に必ず解放し同期workerを残さない。
- 影響: 初回失敗もt3-initial-stop-failure.txtに保存。spawn準備後の再認可でconfigが変わった場合のmarker非作成、最後のuser handle Dropの実子終了も検証する。

## D11: stopで捕捉した世代とcompletionだけを後片付けする
- 背景: T3 taskcheck round1 must1。Registry失効とState取得の間に新startが成立すると、無条件active.clearが新runを一覧から消してしまう。status更新にもlock前epoch確認の窓があった。
- 決定: Registry.stop_cutは失効epochとその時点のcompletionsを同じfence内で捕捉する。State後片付けはauthority.epoch<=cutのrunのみ、status更新もState取得後にRegistryを確認。stop()は新世代のcompletionを後から取り込まない。不正snapshotも失効epochを返す内部入口を使い、古い失敗処理が新世代を止め直さない。
- 理由 / 代替案: stopの2つの実際のphaseの間へ新startを置く決定的unit試験で再現し、新世代の実子/一覧を維持する。fixのepoch filterだけrevertでnegative-stop-cut.txtが失敗、cmp復旧後成功。
- 影響: invalid snapshotはstoppedにして明示startまでadmissionしない。新しいvalid snapshotだけで古い操作権を復活させない。同期fenceとState→Registryの規則は不変、T3 round2で新規則を含め再点検。

## D12: hello/display型の具体的な出力契約を追加照合
- 背景: T4のPorts境界で、未実装serviceを広告しないhelloにも完全なdisplay limitsの形が必要。research F12はextension.tsのextLimitsのみで、DisplayLimits定義のアンカーが不足していた。
- 決定: rootがprotocol/src/display.ts:173/196/281を検索/直読し、displayLimits関数bodyと参照constだけをAST抽出して既存controller oracleへ追加する。NoServicesはmethodsをext.features/ext.panesだけにし、display機能をfalse/空としてprotocolのlimits形を保つ。
- 理由 / 代替案: 空のlimits objectや未実装method広告で既存拡張を誤導しない。実serviceのPorts adapterは後続でその実機能を広告する。
- 影響: unplanned lookupは2（D7のpersist error定義と今回）。T4接続に必要なOutboxの外部drop数合算APIもT4の共有protocol対象へ明記しtaskcheckで点検する。

## D13: pump待機と実子回収の判定をIOの意味に合わせる
- 背景: T4のhandler期限試験で子はreaped済みなのにslotが残った。rootが既存process/io.rs IoTasks.finish:152を直読し、io_drained=falseはEOFまでの読取り成功を表さないだけで、200ms後のabort/joinは別途完了していると確認。linux.rsはglobal deadline超過をtimed_outへ反映する。
- 決定: slot解放/StopReport.completeはleader_reapedかつ!timed_outかつ!group_signal_errorで判定し、io_drainedはデータ末尾を保持できたかの別の証跡としてreportsに残す。bad-line floodでread rate待ちを残した実子に対し、fixだけrevertでnegative-drain-slot-release.txtの失敗、cmp復旧後成功。
- 理由 / 代替案: 意図した受信停止/aborted readerを実子の生存と混同して永久に32枠を消費しない。unsafeなPID再操作はしない。
- 影響: D9のio_drainedも必要という推論を訂正。idle pumpはNotifyで待機し、5msは実際の送信逆圧、worker枠待ちは通知+10msfallbackのみ。metadataはArc共有、Native async Portsは現在2worker/2秒制限のため、長時間task/app serviceはT8の移植時に非同期完了/制御planeとの結線を再設計・検証してから広告する。現workはそれらを実装済みとしない。

## D14: 失効後はstdoutを捨ててdrainし、panes生成も有限workerへ
- 背景: T4全体検証で最後のuser handle Drop時にstdout receiverを先に落とし、通常終了でもio_drained=falseになることを観測した。panesの大きいJSON生成をasync loop上で行うと他の処理を遅らせる。
- 決定: 失効後は要求を実行せずstdout packetをdrainし、managerのEOF/abortによるsender終了を待つ。panes構築/正規化はrequestと同じworker2枠へ送る。idleはNotify待機、mailbox callbackはauthority/state lockを取らずguard中からpost可能。
- 理由 / 代替案: cleanup前に操作権を落としつつtransport readerのEOFを妨げない。worker待ちはrunごと1個で無制限spawnを作らない。negative-reader-drain.txtでfix-only revert失敗、cmp復旧後成功。stderr monitorは独立し、遅いold exitがnew logを上書きしないrunId確認も行う。
- 影響: pending long task/app servicesはD13の通り別途T8で非同期制御planeを検証する。現NoServicesはそれらを広告しない。T4 taskcheckは追加した共有Outbox drop API/metadata index/epoch/log/worker規則も点検する。

## D15: scope証明をqueue entryと共に保持し、転送の承認直前に再確認
- 背景: T4 taskcheck round1 must1。生成時/metadata mailbox取出し時のscope確認だけでは、その後transport Full中にfolder/paneが変わり古いpanes/actionが送れる。
- 決定: 内部TaggedOutbox<M>へmetaをentryと共に保持し、coalesce/evictで正確に破棄する。従来公開Outboxはunit metaのaliasでwire/byte/queue契約を維持。panesにはscope revision、owned/actionにはpaneを保持し、fence内の最終try_send_lineで検査する。旧panes通知は破棄/再生成、scope外actionは破棄、closedは公開5項目だけでout_of_scopeへ（pane_closedを維持）。queued pane依存の成功応答も安全なnot_found応答へ置換し、parser証明を維持したClone RequestIdで相関を保つ。
- 理由 / 代替案: transportへのownership移譲を転送承認の線形化点とする。既に承認したpipe書込みを途中で切って不完全NDJSONを作る保証にはしない。revisionはscope membership/folder/root対応の変更だけに増やし、単なるlabel/agent state変更で要求を失敗させない。counter枯渇はscopeを閉じ、wrapしない。
- 影響: ScopeMetaはmax512entry、pane36/理由64UTF16/id64UTF16の補助領域でwire8MiBと別枠。final guardだけrevertでpanes/action/UTF16 id付replyの3回帰が失敗（negative-final-scope.txt）、cmp復旧後成功。ext.featuresは現在Portsへ問い合わせdisplay設定を読み直す。新しいNative SDK helper、RequestId Clone、default std-only/元queue oracleもT4 round2対象に含める。

## D16: T5のwrite追跡とmaintenanceを有限の独立経路へ結ぶ
- 背景: 保存のcaller futureが返る/消えることと、実際のcommit/cleanup完了は同じではない。stopと同時に新規保存を後からadmitする窓、旧trackerが新write slotを解放する窓も避ける必要がある。
- 決定: screen/key/digest検証→write slot1予約→Registry fence内でepochを検査してstore.startとCancellation/UUID ticketを登録→独立tracker1taskをspawnする。stop fenceは登録済みCancellationを同期でcancelし、stop captureにはその時点のticketをcloneする。trackerはOperation/CommitInProgress/settlementを最後まで所有し、State→Registry順で同じticketだけをclearし、最後にslotを解放する。callerがawaitをやめても既にadmitした意思は追跡を続ける。Outcome未確定を成功扱いしない。
- 理由 / 代替案: 操作permitを待機queueにせずBusyを返し、API future lifetimeへ保存結果を依存させない。ticketは小さいwatch状態だけを持ち、body/commandを保持しない。commit側が勝った後のstopは不確定結果をticketで示す。
- 影響: modelのRegistryにwrite admission/controlを追加する。StopReport.completeはD13のcontrolled children回収の意味、未確定writeは別ticket/worker状況で報告し、state移行前にはそちらも待つ。mainternanceはWeakの単一task、50ms tick/try管理permit、2秒scope/5秒approval signature/timeout retry/backoffをまとめ、busy中のapproval確認は独立の一つのpoll枠で続ける。std monotonic/UTCのClock portをOptionsへ入れ、テストは実IOを壊さず論理時刻で進める。長時間service dispatcherはD13のT8 follow-upを維持。

## D17: native管理APIのticketと期限駆動maintenanceを具体化
- 背景: Rust側には既存Web APIをまだ接続していないため、保存のadmissionと確定結果の二段階を型で表す必要がある。50ms固定の2loopはidle時も不要に起き続ける。
- 決定: native管理入口は同期admissionでWriteTicketを返し、waitでFinished/Cancelled/TimedOut、途中progressでUncertainを得る。将来のserver adapterはticketの確定成功を待って既存wireへ変換する。単一write trackerはepoch/UUID照合しstop captureにも同じticketを残す。無効化/revokeはadmission直後に対象を保守的に隔離し、失敗しても確定再readまで戻さない。通常driverはNotifyと次のscope/backoff/retry/panes期限、独立pollは5秒で待つ。50msは管理Busy/未確定保存時の有限fallback。poll自身にもtry permit1を加え手動hookと重複しない。
- 理由 / 代替案: caller lifetimeに保存を依存させず、APIのOk(ticket)を保存成功と取り違えない。待機queueを作らず、実子完了とwrite settlementの異なる境界を外へ公開する。source/server/service全体の完成は主張しない。
- 影響: Clock portはmonotonicとUTCを分離しexit/decision両方に適用。panesは100ms debounce/max500ms。pruneは1件ずつ同じwrite slot、admission fenceで現在のroot/folder/cwdを再検査、deniedを保持する。store/modへcfg(test)専用Operation変換だけ追加し、実blocking gateの取消/timeout/孤立防止を検証する。管理permit競合時maintain_onceはBusyを返し、試験は成功完了まで有限に待つ。

## D18: maintenanceと異常終了cleanupの競合でも終了理由を維持
- 背景: T5初回suiteでbad-line停止のreasonがStoppedへ上書きされた。revoke後cleanup中にreconcileがactiveを片付けると、既にrunが記録したBadLinesが失われる。
- 決定: reconcileでactiveを除くときrequested reasonを優先し、異常reasonのbackoff/failureを適用してlastExitにも保持する。実cleanup callbackをgateし、その間にreconcileを置く決定的試験を追加。論理clockを固定し、実子停止の2秒中に1秒backoffが経過するという別の現象と分離する。
- 理由 / 代替案: monitorだけに終了記録を依存させると、先に除去されたrunはlate exit更新しかできない。固定sleepではなく実phaseをgateする。
- 影響: fix-only revertでnegative-maintenance-exit.txtがBadLines対Stoppedで失敗、元bytes/hash一致を確認して復旧。初回実子flood失敗はt5-initial-tests.txtへ保存。deadline/保存の不確定性は既存persistのcommit/settlement契約を継承し新しい疑似成功を作らない。

## D19: root再検証必要状態をretry以外の再読込みにも保持
- 背景: T5 taskcheck round1 must1/should1。D8の旧bindingはscope維持用なのに、次のnormal passがcacheへ戻すと強制解決失敗が消える。停止時も過去の期限を50msへclampして両driverが起き続ける。
- 決定: Stateにroots_uncertainを保持し、明示forceはread前に立て、次回以降の全reconcileへforceを伝える。saw_timeoutを含む未完了passでは維持し、完了passだけ解除する。config timeoutでもrootを追加で再確認する保守的仕様。stop中はtimerを置かずNotifyだけ、start/stop/lastDropでwakeする。手動maintain_onceはpoll前に管理try permitを確保し、同じpassまで保持してbackgroundへの待機中の取り負けを防ぐ。
- 理由 / 代替案: retry時だけforceにすると、approval変更/publish/write完了の別入口が先に古いbindingを有効扱いする。stop中に2秒/5秒へ間隔だけ延ばすより通知待機にする。
- 影響: rootflagの書換えはState取得後epoch検査し、古い世代は新世代を解除しない。real alias self-loopの継続と復旧、paused 60秒のclock活動0を負対照込みで検証する。初回pool競合も、最初のreconcile終了後にdriverを起動して避ける。これらの規則全体をT5 round2で再点検する。

## D20: 実Node/nativeのrelease controller確認は独立tempとNoServicesに限定
- 背景: pump単独のrelease確認だけでは、設定→最終認可→実行→管理操作→終了の結線を証明できない。実サービスやpackageを未移植のまま広告してはいけない。
- 決定: controller_smokeは明示resolverで2件のuser登録を実Node/nativeへ結び、両者がhello/実pane列挙/features/unsupported応答と環境runIdを検証後にstderrへ完了印を出す。controller側は有限logで確認し、native再起動のUUID変更、agentの保存拒否、screenのdisable/確定保存/再read/全体終了を検査する。tempは既存smoke_process.pyで作り、15秒上限を継承する。
- 理由 / 代替案: NoServicesの広告と実装の一致を試験し、未移植display/task等の成功stubを置かない。Node/nativeを同時に動かして共有pool/流量/停止も通す。外部ソースと実利用stateへ触らない。
- 影響: configured smokeは12件へ追加。T6 targeted release smoke/clippy/fmt成功。fixture/docsは予定通りcross/finalへ集約し、このtaskで個別taskcheckは増やさない。親T4の実service/packageは引き続き未完了。

## D21: stop後のworker残留を公開診断で観測可能にする
- 背景: cross round1 should1。内部poolがstarted workerを正しく保持しても、外側はchild complete以外のworker残留を観測できず、docsの別途確認を実行できなかった。
- 決定: Controller::resourcesはcontrolled children、IO/request in-flight、management/approval poll busy、write ticketを返す。readは診断sampleで原子的/永続的quiescence証明とはしない。移行側は並行start/writeのない状態に呼出側を調整し、使用中枠が残れば未完了として扱う。
- 理由 / 代替案: 同期syscallを強制停止できるという誤った保証を導入せず、既存poolの実所有を外から確認する。停止ticketを待つ経路は維持する。
- 影響: public API追加はcross round2と最終reviewへ含める。実blocking gate中の停止後IO枠1とwrite ticket一致を公開APIから確認する。親T12の完全停止/状態移行手順は引き続き未完了。

## D22: 実子枠解放を登録全体の再調停へ結ぶ
- 背景: 独立最終review round1 must1。finishedはNotifyだけでdirtyを立てず、正常Exitedはretry/backoffを持たないため、承認signature不変の33件で空いた枠がOverLimit登録へ回らない。reviewerが実子で31running/1OverLimit/1Exitedを再現した。
- 決定: finishedはslot回収/exit/logを反映した後request_reconcileを呼ぶ。正常終了登録のExitedはstart_oneの既存判定で維持し、空いた枠を必要とする他のeligible登録を再評価する。古いrunのclosing解放でも現在世代に空きができるため、通知だけで終わらせない。
- 理由 / 代替案: 周期的な全reconcileを追加するより、実際の資源回収イベントでdirtyを立てる。5秒pollの偶然の再読込みに依存しない。APIのreloadや設定変更で試験を成立させない。
- 影響: T8をreview修正のtaskとして追加し、T7のtest/review完了はそれにも依存させた。既存33件fixtureを共通化、1件だけファイルgateで正常終了させ、approval signature不変のまま次の登録起動とExited保持を実子で検証する。fix-only revertと独立taskcheck/再review、全体test/smokeを改めて通す。

## D23: controller層をlocal着地し、次はT3 terminal採用試験へ継続
- 背景: T1–T6/T8実装とT7検証が完了し、最終must1の修正後206tests/外部12smoke/独立再review0を満たした。親の製品移行全体は未完了で、利用者はwork deliverで止めず全未完了taskへ継続するよう指示している。
- 決定: controller workのみを段階受入し、parent T4は実サービス/製品結線が残るため未完了のまま証跡を追記する。次は依存T1/T2を満たす未着手T3のterminal core/PTY採用試験から、別full/autonomous aidev workで進める。技術候補は採用済み親設計を入力に実装前調査で検証し、OS実機の未検証を完成扱いしない。
- 理由 / 代替案: NoServicesとlibrary成功を製品の全service/GUI/配布完成へ読み替えない。新しいremoteや公開先を作らず、全task完了までpushしない利用者方針を維持する。
- 影響: 今回のlocal task履歴は保持しsquash/rebaseしない。review差戻しで追加したT8は独立taskcheckと全体再test/元reviewerの不変条件再reviewを通した。crossは規定2round完了済み、最終再reviewでも結合条件を点検した。最終approve reviewの通算mustは1を記録する。
