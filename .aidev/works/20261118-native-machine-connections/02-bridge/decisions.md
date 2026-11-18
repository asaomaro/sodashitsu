# 決定記録

## D1: OS producerから既存serviceの実actorへ結線する
- 背景: 親T2はpure Coreだけでは証明できないOS/認証と実B serviceを担当し、Coreは3038db7で子review完了した。
- 決定: endpoint/proof→Bridge auth→共通mux→realm/private router→server/CLI→恒久検証の6taskでroot直列実装。T6の外部正式実行はtest工程で消化するためcoding承認時だけ未チェックを許容する。
- 理由・代替案: saved一般session発行や架空Cookie、別serviceのmock serverを権限の代用にしない。共通muxはruntime内に置き、Aは同producerへ接続する。coreへOS/auth依存を足さない。
- 影響: 重要T1–T5は各taskcheck/local commit。child cross/fresh finalで責務/修正を再点検。A SSH/catalog/proxy/Webと全15AC共同受入は後続子/親へ残す。途中push/PR無し。

## D2: pinned endpoint cleanupの狭いIO拡張
- 背景: Rootが現ParentDir/BoundedFile/StateFiles/Context/PreparedWriteを再読。ParentDirはpinned FDを公開せず、外部moduleへidentity限定unlink APIが無い。Context commit/effectはpersist crate内だけ。
- 決定: 必要な場合persist内部にcontext/parent/current identity/regular fileを検査する狭いcleanup APIを追加し、StateFiles実leaseとaccepted IO groupで使う。raw FDやunsafeをruntimeへ公開しない。
- 理由・代替案: 絶対pathだけのunlink、invalid空endpoint書換え、他fileの削除をcleanupの代用にしない。known effect/unknown/cleanup不完全を正確に保持する。
- 影響: T1の保存/namespace点検とactual guard/取消/lease試験へ含める。same OS UIDをsandbox境界と見做さず、actual第二UID試験の有無も別途記録する。runtimeの一般権限/永続schemaは変えない。

## D3: T1 endpoint/proofの実所有
- 背景: actual StateFiles lease/private namespaceとsafe Tokio abstract socketを使うproducerを実装した。
- 決定: bridge.jsonはstrict derived address/native boot UUIDだけ、既存native staleはheld server lockの下で置換する。一般旧形式reader/初回引継ぎではない。peer proofはkernel UID/checked root/Attach instanceからだけ発行し、physical Lifetime guardのclose/dropで失効する。factoryはproof.currentとactual current runtimeを照合する。
- 理由・代替案: wire UID/DTOや架空proofを受けず、長いpathname socket/unsafe/raw FDを追加しない。private cleanupはpinned directoryとexact identity/instance/regular/nlink/modeの確認下で行い、same UID内のatomic compare-unlinkとは主張しない。cleanupは永続target置換でないためTargetEffectへReplacedを捏造せず、失敗はcleanup_incompleteと実Resultで保持する。
- 影響: endpoint9/cleanup3のactual tests成功（kernel owner mismatchは実第二UID processと区別）。T1 helperはまだserver startup/CLIへ未結線なので中間dead_code許可を明示し、T5で属性を削除してactual入口へ結線する。auth/SSH/provider完成を先取りしない。

## D4: Bridge verifierと失効通知のlock順序
- 背景: Rootがactual Clients::ConnectionGrant::check/ClientLease::authorizedを直読し、Clients guard内でAuthService.verify_sessionを呼ぶと確認した。
- 決定: verify_bridge/session_owner_currentはcallback無しのcurrent観測に留め、realm ownerのdeadline/close/reset/guard shutdownがAuth map除去とactual RevocationSink通知をguard外で実行する。
- 理由・代替案: verify内で同期Sinkを呼ぶとClients再lockでdeadlockになる。unowned spawn/通知の落下や正常sessionの保存枠流用を避け、bounded runtime-only map64と専用domain Secretを使う。
- 影響: T4はowned期限timerからexpire_bridgesを必ず呼ぶ。normal text/parse/SHA256/保存schemaは不変、Bridgeだけprefix domain、一般Cookie/build/Login/Logout拒否。root内bridge moduleをpub(crate)にし、authは非Deserialize actual peer proof型だけを受ける。

## D5: 認証のboot固定と有限枠の検証
- 背景: Bridge domainだけではactual AuthServiceのboot固定が文書上明示されず、同raw値が既存normal bearerへ衝突するentropy異常も排除する必要がある。
- 決定: actual B startupがbind_bridge_runtimeを一度だけ呼び、factory/proof/entry currentが同boot/generationへ一致する。Bridge/raw Normal変換のhashと既存normal token/session衝突を拒否する。normal current形式を変換/救済しない。
- 理由・代替案: wireのinstanceやCookie文字列だけを権限へ昇格しない。一般session4096とephemeral64は独立で、どちらも他方をevictしない。大きなnormal枠の試験は検証済み現在AuthDataを一度ロードして確認する。
- 影響: normal15 tests成功。最初の容量fixtureは4096回の逐次serializeで不要に時間を使ったため、所有するtest processだけ中断し、O(n)の通常保存入力fixtureへ修正（生出力t2-initial-capacity-interrupted.log）。製品不具合/negative合格とは数えない。中間factory methodsのdead_code warningはT4/T5の実consumer結線で解消し、未結線を完成としない。

## D6: T2 R1逆順衝突の修正
- 背景: 独立点検で一般IssueSessionが後からlive Bridgeと同じraw文字列を発行できるentropy異常を検出した。
- 決定: BridgeMemoへnormal_verifierを保持し、一般session/tokenの採用guard内でもlive Bridge rawと衝突するhashを拒否する。両発行順で同じAuth state lockが排他する。
- 理由・代替案: 発行前の別時点だけの確認では同時発行を防げず、現在形式のCookieやnormal SHAを変える必要もない。
- 影響: 逆順のnamed regressionはこの採用guardだけへ戻したactual compile/FAILED/bytes SHA復元で確認。追加13guardも同様に確認（T2計14）。別actual peer instanceをAuthへ取り違える拒否も追加しnormal17。保存されたcurrent auth Values/Lifecycleもscoped回帰へ追加した。

## D7: 既存normal認証回帰の具体化
- 背景: T2のauth testsアンカーには既存integrationの具体pathが無かった。
- 決定: Rootがauth_values/auth_lifecycleを追加探索し、private HOME/TMPDIR/PATH＋明示tool cacheで実行した。
- 理由・代替案: 新Bridgeのunitだけで一般認証/現在保存形式の回帰を受入しない。default auth-only compileも確認した。
- 影響: 既存integration23とdefault auth unit23を別群として46件で記録する。追加アンカー探索1をcoding metricsへ計上し、同群は後続で理由無しに二重実行しない。

## D8: actual AsyncIO adapterのCore観測口
- 背景: T3のactual AsyncWriteはcreditが3bytesだけ空いた時もpartial writeで前進する必要があり、opaque Flowの全chunk enqueueだけでは待ち続ける。
- 決定: Coreにread-only ChannelStatusとwritable byte数を追加し、actual stream adapterから使う。入力/認証/完了の根拠にはせず、更新は既存Flowの検証付きmethodだけで行う。
- 理由・代替案: 可変phaseの二重管理やenqueueを繰り返す推測的二分探索を避ける。01の既存挙動/保存wireは不変更で、同familyのruntime consumerの必要観測口としてT3差分へ含める。
- 影響: Coreのpartial3bytes/phase/inflight実遷移testを追加し、T3 taskcheck/crossと親統合でconsumerとの整合を再点検する。Core単独smoke件数は41へ増える。actual Unix frame helper2件は成功。

## D9: T3 actual IOの終了競合とfair scheduling
- 背景: 実Unix多重化のcoding試験で、cold stop後のwatchを新規subscribeすると次の変更を待つ問題と、peerが消費する前のgraceful Closeが受信側をresetする問題を検出した。pending WINDOWの固定ID順も、低IDが再readyになると他channelを飢餓にできた。
- 決定: reader/dispatchは通知待ち前にcurrent closedを検査。graceful Closeは実peer consumptionまで待ち、既に消費したEOF/実write済HalfCloseは遅いCloseでresetにしない。purgeした未読bytesをconsumedに変換しない。data/control比は最大8control後にready dataを一回、channel intentはround-robinとする。
- 理由・代替案: queue空やfuture取消だけを完了とせず、byte ring以外の64KiB adapter bufferを足さない。Coreのread-only consumed flagsをactual counterから派生させ、actual service権限へ昇格しない。
- 影響: raw failureはt3-initial-mux-failed.log/t3-duplex-failed.log/t3-eof-before-fix.log/t3-window-fair-before-fix.logへ保存。cold stopで所有testだけ中断後、非待機のfirst-poll回帰を追加。現mux13 testsとframe IO2成功、Coreは42へ増加。恒久Core smoke件数は以前の40/41と区別する。T3には実Auth/HTTPサービス/SSHの受入を含めない。

## D10: T3 R1 HalfCloseの開始/完了分離
- 背景: 独立taskcheckで、HalfClose実送信の完了通知よりpeer Close/host abortが先にclosingを立てると全linkがInternalになる不具合を検出。
- 決定: Coreでstart_half_closeとactual completionを分け、開始済みHalfCloseの完了はclosing後も採用する。half in-flight中のsettlement/Closed ACK/slot releaseを拒否し、poll_shutdownは実完了まで待つ。旧呼出側へfallbackせず現在APIをすべて更新する。
- 理由・代替案: peerの反応をactual write完了に読み替えず、正常な終了を全link faultへ変えない。
- 影響: 実UnixへHalfClose bytesを書いた後だけwrite結果の通知をholdするfixtureを追加し、peer Closeを先行させてから解放する。Mux14からpure graceful-consume試験も追加し15へ、Coreは開始/完了の追加で43。Core READMEとconsumer/crossで同一契約を維持する。

## D11: T4 realmの論理寿命とphysical actorを分離する
- 背景: 同一realmのresumeでも旧stream/actorを新しいphysical接続へ昇格させてはならない。
- 決定: realmのsecret/token/絶対期限は保持し、attachmentごとのactorと取消watchを発行する。detachで旧actorを閉じ、grace中のsecretを永続sessionへ移さず、actual同UID-peer検証済resumeでのみ新actorを作る。
- 理由 / 代替案: Bool frameやrealm UUIDだけでの認証/旧streamの再使用を防ぎ、受理済みbroker jobのownerは同じsecretで保持する。失効通知はtable guard外から行う。
- 影響: T4/T5のowned deadline loop/Shared view/actual transport permitを結線する。追加のsourceアンカー具体化（panesのmod.rs、ResumeTokenのtoken.rs、portsの実配置探索）3件を記録し、子のunplanned_lookups累計は4。

## D12: T4の実サービス境界と拒否されたOpenを実体化する
- 背景: B側がtransport/role/16channel上限でOpenを拒否する場合、未作成streamにClose ACKを偽装すると実所有が崩れる。またHTTP half-closeとWebSocket upgradeにはHyperの異なる接続設定が必要だった。
- 決定: definitive Errorだけで未受付Openを終えるCore状態と有限UUID tombstoneを追加し、実stream dropまでA枠を保持する。virtual IOはnormalと同じShared transport64とphysical別16のpermitをupgrade後も持つ。B producer serviceでactual listener/Attach/Hello/physical8/realm timer/cleanupを所有し、T5が通常startupへ結線する。
- 理由 / 代替案: 不正roleやbusyを他channelのfaultにせず、未受付Errorを既知の拒否として相関する。HTTPは一要求/half-close許可、WSは実upgradeを保持し、outer guardで同kind以外を拒否する。旧方式の互換分岐は加えない。
- 影響: source/guard一次照合はinstalled Hyper1.12.0 http1::Builder::half_close/keep_alive。raw失敗t4-http-half-close-before-fix.log、upgrade/fixture初期結果t4-initial-service-fixtures.logを保持する。grace受付は正確なInstant期限で拒否し、timer cleanupの試験のみTokioの1ms分解能を考慮する。

## D13: bridge owner終了時はrealm tableの新規受付を先に封鎖する
- 背景: 通常serverが生存したままbridgeだけ停止すると、close_allと並行中の別threadが新realmを発行し、owner timerを失ったsecretを残す可能性がある。
- 決定: table共通のsealed latchをclose_allの最初に立て、peer確認とactual table guard内の双方でopen/resumeを拒否する。attachment actorも同じlatchを参照する。
- 理由 / 代替案: 認証の一時的な有効性だけを頼りにした終了後発行を防ぐ。既存normal sessionやB PTYをstopしない。
- 影響: actual正常serverを保つ独立bridge終了試験、停止後のopen/resume拒否を追加。T4の17server guard＋4Core definitive rejection guardでcompile/named FAILED/exact bytes SHA復元を記録した。

## D14: T4 R1 detach通知とresume入場を直列化する
- 背景: Detached公開とguard外の旧Clients失効通知の間にresumeすると、新しい同secretのWS leaseまで取り消す。table待ちより前のInstantはgrace期限の入場判定に使えない。
- 決定: detachは旧linkを保持したDetachingを立ててactorを閉じ、guard外のactual Clients通知が完了してからDetached（link=None）を公開する。resume/openはtable取得後にpeer/sealed/時刻を再確認する。
- 理由 / 代替案: 通知をguard内へ移すとlock順序を壊すため、状態の二段階遷移でresumeだけを待たせる。grace期限はdetach開始からで、通知待ちで延ばさない。
- 影響: actual Clients mutexを保持して通知を止める試験と、actual table lock待ち中に期限を越す試験を追加。cfg(test)の通知hookはlock前へ到達したことだけを知らせ、時刻や権限/結果を注入しない。旧遷移と旧時刻取得位置を各々再現した2変異がcompile成功/指定named FAILED/exact SHA復元した（negative/t4-r1-results.json）。T4累計successful guard23（server19/Core4）。

## D15: actual startupと二段階drain、cancel可能なstdioへ結線する
- 背景: endpointをvirtual/physical drainだけで消すと、通常runtimeの受付済みbroker IOが残る間にprivate namespaceが消える。Tokio stdinのblocking workerは入力を開いたままpeerが終了する場面でprocessを残す可能性がある。
- 決定: service Ownerはphysical/virtual join済みのdrainedと、全runtime broker/Auth IO終了後のfinish/identity cleanupを分離する。通常Server::startが毎boot実serviceを起動する。fixed soda bridgeはcurrent-thread runtime上でOwnedFd pipe/socketをAsyncFd登録し、Connect→actual Located/kernel UID→Attach→検証済Hello→有限copy relay、片方向EOFで他方向待ちを終える。
- 理由 / 代替案: fake完了やstdin専用blocking threadを導入せずactual IO/FDを所有する。installed Tokio1.54.1の新register_with_interestはunsafe APIのため、private wrapperが独立dup OwnedFdを固定所有/不変FD/borrow syscall/Drop後closeする1箇所だけに安全性根拠を記載し、T5独立点検の対象とする。旧safe with_interestのdeprecated回避を目的にunsafeを一般公開しない。
- 影響: standalone B actor/realmの全試験をactual Server.startへ更新。cfg(test) weak referenceは観測・直接realm unit用だけで循環所有やwire権限を作らない。A側opened/rejected adapterはactual A consumerが入る03までcfg(test)に限定し、module全体dead_code許容を削除。actual debug server2/bridge3/reject7 processでstdout binary-only/long Unicode inert directory/stdin開放待ち無し/PTY run維持/boot変更時旧realm拒否/entity UUID維持を検証（t5-process-fixture.py/positive.log）。正式release/external smokeはT6。

## D16: T6は恒久入口を追加し、正式検証をtest工程へ引き渡す
- 背景: B bridgeの通常startupとfixed CLIを今後も起動確認し、debugの単発fixtureだけで受け入れない必要がある。
- 決定: --machine-bridgeをsmokeCommandsの32本目へ追加し、Core/current server全lib/normal runtime・PTY・WS・binary args回帰とactual production CLI/serverを恒久入口で動かす。Node/Vueに変更はなく、二server/A proxy/served Vue共同受入は03〜05/親へ残す。
- 理由 / 代替案: full libは起動/Shared/認証/所有の横断変更に対して一度だけ正式外部worktreeで実行し、rootで同じ全体を二重実行しない。Auth lifecycle17/values6のtest-support専用回帰はT2の実測を継承し、通常production featureの全libとnormal Cookie/PTY/WS/restart実processで今回の結線を確認する。
- 影響: T6のdocs/script実装をcrossへ含め、task本文の例外に従いcoding承認時はT6未チェックのまま、formal committed release/独立target/strict verifyをtest工程で完了してチェックする。全体/資源PSS/他OS/実第二UID/上位全機能移行完了とはしない。

## D17: Cross R1のOpening/取消/拒否を一つの有限状態として整合する
- 背景: 受付済みOpenedがwriter待ち中にClose/abortが先行すると、単一task内の正常系だけでは見えないphase矛盾でlink全体を落としていた。同じOpeningの拒否Errorと既送信Closeの交差も列挙した。
- 決定: Core::openedはactual ackをclosing後も記録し、closingを解除せず、重複/definitive rejectedは拒否する。open_rejectedは取消後も実Errorを採用し、既に開始したCloseのwrite/Closedを消さない。未受付側はUUIDに1bitの状態（4096件で固定512bytes）を足し、相関した実Closeを受けた場合だけ一度のClosedをControlQueueで実送信する。未作成stream/jobを作らず、架空ACKでsettledを作らない。
- 理由 / 代替案: queued応答の黙殺やlink全終了で帳尻を合わせず、実応答・実write・実Close受信を別々に保持する。UUID保管64KiBは維持し、bounded metadata512bytesを明示する。旧Node互換や操作の再送は加えない。
- 影響: actual Unix writerを停止してpeer Close/host abortを先行させ、別live channelが動く回帰を追加。拒否ErrorとCloseの交差でも未作成channelを割り当てず別channelを維持する。Core状態回帰を追加し、両側のactual read/write/settlementをcross再点検へ提示する。

## D18: 正式R1のnormal shutdown競合をT7で修正する
- 背景: 正式release全libでdisplay fixtureの通常shutdownがClosedとなった。selectでstatus.changedがPendingの後に、同じpollのrealm ownerがactual停止を観測してOkを返すと、旧branchは無条件にClosedへ変えていた。
- 決定: realm ownerがOkのときはactual monotonic shutdown/statusを再確認し、正常停止ならOkを保つ。unexpected生存中のowner終了や実Errは成功へ変えない。cfg(test) hookはowner prune内でactual Clients.stopを起こし同一poll順序を制御するだけで、完了を注入しない。
- 理由 / 代替案: drain/ACK/actual IO判定を緩めず、所有ownerの正常終結をエラーへ誤変換しない。旧branchで指定named FAILED、compile成功/exactSHA復元をnegative/t7-results.jsonに記録した。
- 影響: T7をAC6/7/9へ追加し独立taskcheck/fresh finalへ渡す。crossは既にR2で通過し上限に達しているため新規R3を増やさず、新差分はT7点検と最終全体reviewで確認する。もう1件のapps clock fixtureはserver/bridgeを起動せず、apps/Controller sourceは3038db7→8df73c4で差分無し。committed external releaseの指定scopedを2回実行し各1 passed（app-deadline-scoped-r1/r2.log）。R1の失敗証跡は保持し、再正式検証で全体を再確認する。

## D19: final R1のidle summaryと検出済みnamespace失効を結線する
- 背景: summaryのSource-only待機はpeer Closeを見ずにactual jobを残した。またactual root/lock破損を検出してもnew linkだけの失敗となり、既存current authorityが残った。
- 決定: write-only MuxStreamに所有したchannel closing futureを作り、summaryの書込/Source待機双方で選ぶ。directional HalfCloseは閉鎖にしない。Published.current_rootは受理した検証/失効通知を別owned taskへ保ち、actual InvalidState/Persistence/cleanup失敗だけでStateFilesのactual ClientsをFaultへする。bad peer、Busy/読取期限の未確定はnamespace破損と同一にしない。
- 理由 / 代替案: 背景poll/架空EOF/単なるnew link拒否では既存jobやgrantを閉じられない。失効callbackはFS/Auth/Clients/Source guard外。最大8件のmonitor permitとStateFiles leaseを通知完了まで保持し、in_flightはFS完了後の通知待ちも数える。
- 影響: actual idle summary close/new subscription/同link HTTP、HalfClose後Source更新、actual root mode/identity/lock破損と既存WS grant拒否、actual FS gateでcallerを取消しても失効通知継続、actual Clients mutexで通知を止めた際のmonitor所有を検証する。T8は独立点検と修正fresh final、正式committed external再検証へ渡す。

## D20: journalの仮想時刻試験では実childを先に終了する
- 背景: 外部R3でR1と同じapps fixture StopReport.complete失敗が再発。apps/controllerはbridge差分に無い。Rootがprocess/linux.rs::runを直読し、実OS終了のGRACE/STOP_WAITも同じTokio clockを使うことを確認した。journal試験は実childを必要とせず、時刻を632秒進めるためprocess終了の猶予も飛ばし得る。
- 決定: time::pauseの3journal試験だけ、実controller.stopとactual completeを確認してから仮想clock制御へ入る。journal caller/IO記録/期限/保持のassertはそのまま保つ。
- 理由 / 代替案: productの終了期限を延ばす、失敗assertを外す、同じ全体試験を偶然通るまで再実行する方法は採らない。fixtureの実processと仮想時刻の寿命を分ける。
- 影響: T9はtestのみ。個別taskcheckは不要、修正fresh finalの差分へ含める。R3をNO-GOとして記録し、修正commitから正式外部R4で判定する。
