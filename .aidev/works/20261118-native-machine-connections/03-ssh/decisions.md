# 決定記録

## D1: 凍結したA側sliceをproducer順で8タスクに分解する
- 背景: 兄弟02-bridgeは正式外部552outcomes/独立再review/strictを完了。親T3のA側catalog/SSH/current所有を実装する段階になった。
- 決定: native保存、SSH child、A link、realm binding、profile manager、操作job、実起動終了、恒久smokeの順で直列実装する。rootが実装と一次照合、重要T1..T7はtaskcheck、T8はcross/fresh final。
- 理由 / 代替案: 親の分割とscopeは確定済みであり再設計/再分割やユーザー確認を要しない。共有するauth/storage/current linkは直列のproducer順で結線する。
- 影響: T8のcommitted外部正式検証はtest工程で消化し、coding承認時は未チェックを許容する。04公開proxy/CLI/metadata購読、05Vue、親共同受入、上位残機能は継続して進める。この子の完了で全移行完了とはしない。

## D2: accepted catalog保存は有限ownerで実settlementとpublicationまで保持する
- 背景: T1はStateFiles/Flockと既存checked atomic IOを利用し、T6操作job/T7startupのproducerを作る。caller futureやsave observerの取消をactual IO終了と混同できない。
- 決定: Storeは実CallerGrant/Clientsとextra current intent checkを照合し、8個のowner permitとsingle writerで保存する。実FS結果をworker内に保管し、OperationPoolのactual effect/cleanup settlement後に既知Replacedを公開する。observerのdropやrename後logoutで巻き戻さない。unknown/unsafe diskはcurrent/admissionをsealし、root/lock破損はguard外でactual Clientsをfaultさせる。
- 理由 / 代替案: wait結果だけではcommit後の取消で実保存を失う。ownerのファイル参照をmonitor permitより先に破棄し、drainの受付閉鎖と実owner数を一つのguardで直列化する。missing fileだけは空native revisionをmemory上に生成し、最初の通常変更で保存する。旧形式default/修復readerは追加しない。
- 影響: T1はactual save/observer契約を後続へ供給する。中間machines moduleのdeadcode抑制はT7で削除する。通常11試験/14guardで検証し、正式外部と公開APIは後続。

## D3: 単一writer試験の制御mutexを実待機前に解放する
- 背景: guardのsingle-writerを外しても旧試験が通った。Rootが試験hookを直読し、実FSを止める間にhook mutexも保持して第二workerを偶然止めることを確認した。
- 決定: hookをtakeした直後にmutexを解放してからFS待機する。二番目のaccepted saveが第一FS待機中に完了しないことを実観測し、singlewriter guardを外してnamed FAILEDとなることを再確認した。
- 理由 / 代替案: 有効でない陰性を成功件数に数えず、試験側の隠れた排他を除く。製品のsingle writer以外が試験を通す構造を残さない。
- 影響: ineffective build/logはそのまま保持。最初10guardの復元SHAとhook修正後4guardの復元SHAを区別し、計14有効guardと復元後11通常試験で判定する。

## D4: actual caller拒否とatomicのCreateOnly衝突を区別する
- 背景: T1 taskcheck R1 must1。Rootがpersist/atomic.rsのRENAME_NOREPLACE/EEXIST分岐を確認し、同じConditionChangedでも実disk出現とgrant/intent拒否が別であることを認めた。
- 決定: workerが実grant/intentチェックで拒否した事実を結果と共に保管する。この場合だけnone/conflictとして既存currentを維持し、atomic側ConditionChangedを含む他の失敗はcatalog admission/currentをsealする。
- 理由 / 代替案: Errorの名前だけをcauseへ読み替えると、最終read後の外部ファイル出現をcaller取消と誤って扱う。実CreateOnly衝突をChecked pauseから作り、上書き無し/none/既存current非公開を確認した。
- 影響: 追加回帰1件＋旧分類/書き直したgrantとintentの各陰性3件をcompile/namedFAILED/exact復元。累計12通常試験/17有効guard、独立R2指摘0。過去陰性とSHA/無効試験の履歴は残す。

## D5: SSHは固定remote commandと非対話・専有childで接続する
- 背景: T2に先立ちRootが公式 https://man.openbsd.org/ssh.1 と https://man.openbsd.org/ssh_config.5 を再読した。command追加argvはremote側で空白結合され、BatchModeは対話を止め、ControlPath=noneは既存masterへの接続も止める。ForkAfterAuthenticationはstdin切断/背景化を伴う。installed Tokio1.54.1 process APIと既存extension-host/process/linux.rsのWNOWAIT/実reap所有も直読した。
- 決定: profile由来のremote argvはstrict targetだけ、commandはsoda bridge固定、state directoryはConnect stdin。通常OpenSSH設定を読むが、対話/TTY/forward/LocalCommand/background/master共有をCLI側で止め、未知hostkeyを自動登録しない。actual unreaped leaderの所有を保持してprocess groupを終結し、実reapとpipe終結後にのみbudgetを返す。新unsafeは足さない。
- 理由 / 代替案: local shell無しだけではremote command安全性を満たさず、free directory/argsは渡せない。Tokio Child::start_killは実reapではなく、単にJoinHandleをdropして回収済みとはしない。PID再利用後のgroup signalを防ぐため既存owned kernel patternに従う。
- 影響: T2はprivate actual OpenSSHと契約peerによるbootstrap/OS所有のslice検証、actual Rust B/二serverの共同受入はT7/T8/親へ残す。SSH connect argvのConnectTimeout10とremote Rust CLIのbootstrap5、Aのouter15を重ねる。system sshにはauth完了のstructured通知が無いため、stderr自由文から架空のphaseを作らない。

## D6: 接続試験はprivate actual OpenSSHと契約peerで行う
- 背景: T2のSSH実行基盤はT3 link/T7 actual startup前のproducer。Rootの実fixtureで最初にprivate HOMEへ切替えてからPythonを起動すると、user cacheのParamikoが見つからず接続前に終了した。Rootが実module位置を直読して依存cacheとprivate fixture環境を分離した（T2 unplanned_lookups=1）。
- 決定: fixtureはprivate HOME/config/key/known_hosts/cwd/PATH/portで実OpenSSH公開鍵認証と固定soda bridge execを検証する。tool dependencyだけSODA_TEST_PYTHONPATHまたはhostのPython user-siteから読み、fixtureの資格情報/SSH設定はそこから読まない。private外部runnerにはcache pathを明示する。契約peerはcurrent Hello/control/frameを返しactual Rust Bの代わりに受入しない。
- 理由 / 代替案: 稼働SSH/実ユーザー設定へ試験接続する代用を禁止する。raw stderr/秘密を公開せず、8KiB超を当該childの固定失敗へ分類する。receiver/future/Ownerが消えてもactual ChildOwnerとreservationがreapまで残る。
- 影響: 7normal試験は実認証SSH10接続（valid1/reject5/cancel1/取消waiter1/予算4/Owner drop1は複数構成のため単純7件とprocess数を同一視しない）。9重要guardは各compile/namedFAILED/exact復元。Root現在test/正式metricsはRust試験件数としてのみ数え、actualRust B/二server/proxy共同受入はT7/T8/親へ残す。初回依存不足をpositive/陰性成功へ数えない。

D6件数注記: 上の「SSH10接続」は集計前の誤記でありprocess件数には採用しない。未知hostではSSH認証へ到達しないなど経路も異なるため、現在の正式なscoped検証件数は7 Rust試験（保存を含む関連19試験）の成功だけとする。

## D7: A control ownerはfinite queue/相関/実mux終結を単独で保持する
- 背景: T3はT2の実SSH/Hello/decoder/encoder/child ownerを消費する。callerがreply futureをdropしても、既に送ったrealm/channel要求と遅いackを無所有にできない。
- 決定: 32個のpermitをqueuedとpendingで共有し、5秒の絶対request期限、actual request/channel/role/realm/token相関をactor内で検査する。期限後/不正/不明応答は当該linkを閉じ、再送しない。遅いRealmReadyのobserverが消えていれば実RealmCloseを所有し、遅いOpenedはactual Flow adoption後に当該streamを閉じる。
- 理由 / 代替案: physical muxの実ownerとRPC pendingは同じwire actorがdrainし、外側ownerはその結果とT2 childのactual joinを両方保持する。unit境界はactual Unix B serviceへのwire ownerで検証でき、SSH childの無い試験で架空のchild完了を作る必要がない。
- 影響: production opened/rejectedのA consumerを結線し、T3だけでlocal CallerGrant/scope/proxyを受入しない。T4/5がimmutable実connection ID/peer/capabilities/currentを消費する。全二server/SSH公開操作は親共同受入へ残す。

## D8: 未受領のRealmReady自体に実cleanupと原request slotを持たせる
- 背景: T3 R1 must1。oneshot send成功後にもreceiverがbufferを未pollでdropでき、従来のsend失敗だけの回収ではB realmが残った。Rootがinstalled Tokio1.54.1 oneshot::Receiver::is_emptyを確認し、受領せずbuffer状態だけを観測する実B回帰を追加した。actualB test fixture aliasの位置をresearch A4から再探索したためT3 unplanned_lookups=1（子累計2）。
- 決定: Readyを非Serialize/非DebugのDeliveryで包み、元request permitとbounded Close intentを保管する。typed realm/resume APIが期限/stop/actual closedを照合してadoptした時だけdisarmする。送信失敗/未受領buffer破棄/採用不可時は同じ32slot/queueへ実Closeを移し、受付不能なら当該linkをsealする。Dropで新task/外部IOを起こさない。
- 理由 / 代替案: send成功は利用側adoptionの証拠ではない。queue/pending/buffered/cleanupが同じ32permitを共有するため、cleanupだけ無制限に受ける構造や別budgetを作らず、実RealmClosedまでslotを保持できる。adopt後のReadyはT4のowned scope registryが所有する。
- 影響: 15通常試験/20有効guard（初期15＋書き直したDelivery所有の5）で検証する。受領前drop/受領後採用/期限後/stop後/原slot保持と実B閉鎖を区別。内部oneshot sender喪失はpublic request APIでOutcomeUnknownへ正規化し、内部receiver試験の当初誤ったassertは修正した。時計試験は実childのないadversarial Unix fixtureに限定、5秒境界にはTokioのms粒度2msだけを許し、実装定数を写して試験を通さない。

## D9: revocation intentは観測者の有無ではなくCloseの種類で所有する
- 背景: T3 taskcheck R2 must1。Deliveryのowned Closeもqueue内で期限を超えると通常要求の期限分岐が捨てていた。Rootは同じ不変条件の全経路を一次点検し、明示Closeのreceiver取消/queue期限/peerによるClose拒否にも同じ所有が必要と確認した。
- 決定: Wanted::Closeはobserverが消えてもdispatchする。queue期限とdefinitive Close拒否では成功を作らず、そのmachine linkをsealして実IO/child回収へ進む。通常の未送信create/resume/openだけはobserver取消/期限で既知未送信として終えられる。
- 理由 / 代替案: reply=Noneだけでは内部cleanupしか守れず、user側の明示的失効も同じ所有条件を満たさない。送信後の相関不正/期限/forward失敗もlinkの実終結へ集約し、Close ACKはadmission撤回だけでremote job/PTY停止の成功にはしない。Rootがinstalled Tokio clock::advance（時刻変更後にyield）を読んでqueue内期限をactual Unix fixtureで制御した。
- 影響: taskcheck上限2のため追加独立ラウンドは作らず、最小修正/個別陰性/通常関連再検証を記録してcross/fresh finalへ渡す。T3通常19（actual B service6、adversarial component13）、有効陰性実行25（改修途中の同じガード再検証を含む）、子累計51有効陰性実行。未解消mustとして放置せず修正済みだが、この最後の差分の独立再点検はcross/fresh final待ち。

## D10: logical scopeはactual local callerとepoch/peer/realmへ固定し、physical pinだけをverified resumeで更新する
- 背景: T4はT3 actual controlとB-issued realmのconsumer。scope UUIDやowner hashを権限とせず、実CallerGrant/Clients/Authを使い、caller取消後も採用したcapabilityの後始末を所有する必要がある。
- 決定: Registryは64 lifecycle owner、physical linkごとterminal15枠（summary用1枠を別途残す）を持つ。epochはmanagerだけが発行/失効し、label-onlyなら保持する。Ready/tokenはworker内部のみ、public Pinはimmutableなconnection/realm/expiryへ固定する。samepeerのactual旧IO終了＋B-issued token resume後だけcurrent bindingを交換する。newpeer通知は旧scopeを直ちに失効し、旧Pin/IO/入力を再利用しない。
- 理由 / 代替案: cleanup観測にCallerGrant.checkを繰り返すとログインTTLを延長するため、既存AuthService.session_owner_currentのpure観測を使う。B24h上限/返却TTLとdetach60秒の期限のみを保持し、空table/idleでpollしない。resume成功は元absolute期限を延長せず、detach graceを新しいabsolute期限にもしない。unknown createは有限recordを保持し同peerで自動再送しない。
- 影響: scope workerはobserver drop後もReady採用→close ACKまたはactual physical IO終了まで保持する。T3のadmission closedとは別のdrained watchをmux owner.waitの後にpublishするproducer refinementを含む。SSH childの実reapは引き続きT5/SSH Ownerの責務。公開POST machines/open/proxyは04へ残す。

## D11: scope停止と受付を直列化し、owner失効のcontrol枠待ちを元の期限で所有する
- 背景: T4 taskcheck R1 must2。停止と新規受付の競合、および一時的slot不足による他ownerの共有link切断が指摘された。
- 決定: stopはentries admissionを閉じてから実64slotの終了を待つ。openは同じ境界内で再確認/slot取得/worker作成を済ませ、workerも送信前currentを再確認する。close_realmは元の5秒絶対期限でnormal control枠を待ち、取得後のqueued requestも元startedを引き継ぐ。期限/physical faultで失効未確認のときだけlink終結へ進む。
- 理由 / 代替案: 一時Busyを共有接続の故障と混同しない。無制限のcleanup task/queue/新しい32枠は追加せず、scope64の既存owned workerとTokio Semaphoreの有限待ちを使う。Rootがinstalled Tokio1.54.1 acquire_owned/permit ownershipを一次確認した。
- 影響: 以前のsubmit.tryの通常受付は変更しない。Closeだけが有限owner待ちを使い、受付済みCloseのobserver取消後所有はT3のまま。各回帰/個別陰性/再点検を行う。全体cross/fresh finalも省略しない。

## D12: 再接続のACK不明/試行切断でも既存scopeと固定resume capabilityを保持する
- 背景: T4 R2 zero後のRoot一次点検。既存realmへのresumeが不明となっただけでentryを削除すると、後のopenが別realmのcreateになり得る。
- 決定: resumeのOutcomeUnknown/Closedだけではlifecycle workerを終了しない。試行した新linkのactual IO終了は引き続き待つ。既存token/realm/scopeを残し、元absolute/detach期限とactual owner/epoch/currentの範囲内で同peerのverified resumeのみを許す。local stop/epoch/owner失効/期限/実join不完全は従来どおり終結する。
- 理由 / 代替案: ACK喪失はrealmの不存在や完了を証明しない。固定capabilityを持つ同realm resumeは入力/業務操作の再送ではない。unknown createには元のcapabilityが無いので既存unknown記録を保持し新createへ変えない。
- 影響: 狭いfatal条件一行と専用adversarial回帰/旧guard陰性を追加。taskcheckは上限2なので第三ラウンドは行わず、この最後の差分の独立判断をcross/fresh finalへ渡す。T4有効陰性15実行、子累計66実行（同じguardの途中改修後再検証を含み、unique logical guard数ではない）。

## D13: profile常駐workerを実SSH予算と通知待ちで所有し、保存の反映枠はeffect前に予約する
- 背景: T5はT2/T3/T4のconsumer。normal enabled profileを各1workerで実接続し、T6のprobe/save/known publicationへ渡すproducerを作る。
- 決定: profile32/actual child4/connecting2、停止・再設定は実旧IO/childのjoinまで待つ。未接続の空き待ちはSemaphore通知、失敗だけ1→2→4→8→16→32→60秒、正常接続60秒で1へ戻す。無登録/disabledはworker/timerを起こさない。label-onlyはepoch/SSHを保ち、target/remote_state_dir/enable変更・removeは旧epoch失効後に実retireする。samepeer reconnectだけscopeの固定realmをresumeし、新peerは旧scopeを直ちに失効する。
- 理由 / 代替案: 実Hello前にonlineを作らず、原SSH argvを使う。Source/current lockを保持してIOしない。保存前にPublicationの8枠を予約し、known effect後のpublishは既存予約からinfallibleに所有する。停止後でも既存予約はsystem catalogを反映し、接続は開始しない。scope detach/resumeの結果と旧入力/業務操作の再送は分ける。
- 影響: live target変更のprobe前はSuspensionで旧childを実joinしてparkする。失敗時はT6 ownerがprobeの実終了を確認後abortし同epochで再接続、known commitならfor_publicationで旧epochをretireする。異常Dropはcleanup不明なのでmachine admissionをsealし、未回収probeより先に旧childを起こさない。T6の実caller/保存/receiptは後続で接続する。公開API/起動は04/T7へ残す。

## D14: constructor登録失敗後もfallbackのactual reapをprofile ownerへ伝える
- 背景: T5 R1 must1。既存ChildOwnerのDrop reaperはactual PID/Poolを保持していたが、同期Attempt生成のErrだけを受けたmanagerは終了成功/再試行へ進めた。
- 決定: Reservationにbounded cleanup trackingを加え、spawn前失敗とspawn済みを区別する。managerはAttempt生成失敗時にactual reaper終了を待ち、所有不明はmachine admissionをsealする。Owner drainは全worker/変更ownerの後に同じPoolの4active/2connecting枠の返却も待つ。reaperは実try_wait成功後だけcompleteを出す。
- 理由 / 代替案: active permitの保持だけでは上位ownerの完了を証明しない。誤ったPIDを再信号しない既存WNOWAIT/group signal/ECHILD境界を変えず、そのactual結果を有限watchで伝える。T5のprivate fault hookは実PIDをspawnした後だけ登録失敗/回収停止を制御し、偽PID/偽grant/偽終了を作らない。
- 影響: 通常FD登録/handshakeは既存OpenSSH/pipeを使う。Rootは既存ChildOwnerと実reaper/installed Tokio permit所有を一次確認し、新unsafe/追加SSHライブラリは導入しない。回帰/元guard陰性/復元後関連検証と独立R2を行う。正式B bridge共同受入・外部smoke・OS/性能はT8/親/上位へ残す。

## D15: actual caller付き変更は8ownerでprobe/save/effect/publicationまで保持する
- 背景: T6はCore Book/Store/managerの実consumer。receipt ownerは鍵でありCallerGrant/現在boot/current revisionの代わりにはならない。
- 決定: actual grant/Clients/bootを受付前に検査し、Bookの同owner同intentは同record、別intentはconflict。新規8枠とguardを受理時に取得し、caller/observer終了でもowned jobを失わない。receipt15分の同じ単調originをjob絶対期限にも使い、status/cancelで延ばさない。single writerは期待catalog revisionを実probe前とStoreの最終checkで確認する。add/enable/target変更はactualSSH Hello前には保存しない。label-onlyはprobe/世代変更を起こさない。
- 理由 / 代替案: manager Publicationを保存前に予約し、known Replacedはcaller logout/stop後もsystem currentへ反映する。actual effectをjob内部でも保持し、receipt期限を過ぎた後始末でも既知ReplacedをNoneに戻さない。Noneならprobeを実回収後に同epochへrollback、Unknown/unsafeはmachine admissionをsealする。入力/業務操作や古い参照の自動再送はしない。完了recordと実settledを分け、実終了までBook capacityを返さない。
- 影響: actual pub/probe/reconnect helpersをmanagerへ接続、catalogのprivate test hook/Auth fixtureを共有。通常native初期化/保存のみで旧形式/Node引継ぎ/互換処理は追加しない。HTTP/CLI公開は04、実startup/drainはT7、actualRustB共同/外部/OS/性能はT8/親/上位へ残す。

## D16: 再接続の待ちと設定writerを分け、取消よりactual cleanup不明を優先する
- 背景: T6 R1 must2。disabled reconnectが待ち続けること、取消と回収失敗の競合でUnknownを失うことが指摘された。Rootは同じliveness条件を枠待ちのenabled profileにも一次確認した。
- 決定: worker無し/disabledを事前拒否し、受理したreconnect intentの通知後はcatalog serialを解放する。4枠が埋まっていても別profile disableを実行できる。reconnect待ちの期限は再接続達成のExpired、停止は待機の終了として扱い、global enabled intent/PTY停止や実cleanup不明を捏造しない。cancel_requestedだけで先にCancelledへ移さず、actual ShutdownIncomplete/既知effectを先に守る。
- 理由 / 代替案: global connection intentは既存managerが所有し、待ちの時間切れだけで全接続を壊さない。実cleanupが不明ならrecord Unknown/cleanup_incomplete=trueとし、全体終了もfalseとする。各guardを個別に戻すcompile/namedFAILED/exactSHA復元を行う。
- 影響: 実privateSSH5本の枠待ち/無効化、実PIDの別reapによるECHILD＋取消、auth現在でもqueued stopが子を起こさない回帰を追加。clock試験は実child無し・setupIO完了後だけpauseしcleanupIO前にresume。独立R2とcross/fresh finalを省かない。

## D17: 実起動のbridge instanceを全A serviceへ渡し、同じ終了経路でaccepted資源を回収する
- 背景: T7は全producerのactual startup/drain結線。従来B serviceが生成していた実instanceをAが別UUIDへ置き換えず、failed startupも既に動いたserviceのactual終了を待つ必要がある。
- 決定: native catalogをAuth/domain/bridge/SSHより前にchecked loadする。B Ownerに既存instanceのgetterを加え、同じ値からscope/manager/operation Bookを生成してSharedのfresh OnceLockへ一度だけ設置する。通常終了とbridge/machine起動失敗のservice cleanupを共通化し、ops停止→manager停止→scope停止、accepted operations/publication→actual SSH/IO→scope→Store monitor、B IO/一般broker/auth/FileIO、最後にB endpoint identityのcleanupの順を所有する。public timeout後もowned cleanup taskは資源を保持し、未確認をcompleteにしない。
- 理由 / 代替案: nodeの初回移行や旧形式回収は不要。missing catalogは通常新規初期化、既存native catalogのUUID/revisionは通常restartで復元するがreceipt/resume memoryは復元しない。破損したcatalog/bridge fileは上書き修復せず拒否し、起動に失敗した部分資源を回収してprivate rootの再起動を可能にする。
- 影響: 旧machines module全体のallow(dead_code)を削除。HTTP/CLI公開は凍結した04の担当なので、この子で公開入口を先取りせず、未使用の公開入口/DTO fieldだけにcfg(not(test))のexpect(dead_code, reason="04-proxy …")を明記する。04でactual consumerを接続したら各expectを削除する（未履行expectはwarningになる）。既に使うowner/lifecycle全体を隠さない。runtime内consumerに必要な型visibilityをruntimeまで広げ、外部crateへは公開しない。正式OS/性能/配布は上位T11へ残す。
- 検証: 実server boot/bridge identity一致、native restartのID/revision保持とoldboot receipt拒否、malformed file拒否前の無接続、bridge後のpartial failure/retry、known commit中のshutdown保持、実SSH childを持つfacadeのactual joinを追加。private contract peerとactualRust B共同受入の範囲を混同せず、T8/親統合へ渡す。

## D18: 採用されない再開と、子プロセス回収までの結果を区別する
- 背景: cross R1で、未採用の再開による既存 realm の失効、切断期限を過ぎた応答、旧回線の終了待ち中に失効した操作、保存結果と回収結果の食い違い、SSH の PID 観測漏れを検出。
- 決定: 新規 realm の未採用は Close、既存 realm の再開が未採用なら回線を停止して detach。元の猶予を採用まで維持し、期限後の応答は所有して Close。再開中の終結不明は上位へ伝える。probe の開始直前に現在の caller / 取消 / 期限とサーバの停止を確認する。
- 保存: 不明な保存の receipt は実回収後に確定する。安全な catalog の既知 Replaced は回収失敗時にも予約済み publication で反映し、機能を閉鎖して回収不明を記録する。
- 検証: 5件の回帰で実 B、固定トークン、元の期限、旧子プロセスの回収待ち、実 ECHILD を観測。SSH 運用試験は全スレッドから実 PID を発見し、実行ファイルと開始時刻で同一性を確認する。leader だけに絞ったコピーは期待した断言で失敗した。

## D19: 旧接続の回収結果と保存済み catalog を一緒に引き継ぐ
- 全退役対象の実終了を待った後、回収不明なら入場を閉じて保存済み catalog を公開する。新規 SSH は起動せず、操作は既知の Replaced と cleanup_incomplete を記録する。
- 再接続の受付時に同じ worker を保持し、後続世代を探し直さない。停止、置換、再接続は Stopped の通知だけでなく当該 worker の実回収結果も待つ。操作が race しても Stopped を待機中へ戻さない。
- 起動直前の再照合は通知だけでなく Book で確定済みの取消と受付停止も読む。Book の lock は実 spawn へ持ち込まない。

## D20: 再接続時に前の実回線を状態表示と別に追跡する
- Reconnect 受付時に当該 worker の実 SSH 試行または確立済み回線の終了通知を保持する。試行の登録と再接続の意図更新は短い同一 lock で直列化し、spawn・IO・待機へ持ち込まない。
- 確立済み回線、handshake中、生成直後の登録失敗、採用済み probe を同じ実回収境界で扱う。表示が Waiting や Pausing に変化しても前の実回収結果を待ち、回収完了後に新しい接続の観測期限を扱う。前の試行の失敗を新しい試行の結果にしない。
- 2件のテストは隔離した実 SSH プロセスを final signal 後に保持して、期限の経過後に ECHILD の結果を確定する。最初の負対照は timer の実経過を待たず不検出だったため保存して合格数から除外した。期限経過を観測するよう試験を修正し、2件とも同じ guard を外した場合に指定の失敗と復元を確認した。

## デバッグ D1: logic / retry（review round 1・2026-11-18T13:13:59Z）
- 根本原因: 引継ぎ済みの実SSHを公開するcellと受付時の意図、実終了の観測が同じ境界にない。最初のworker pollの最新意図では元のSSHを評価できない。
- 修正方針: T5/T6: cell公開前に証明済みSSHの取得時の意図・終了通知・ownerを結び付け、初回poll前のReconnect/Suspendで実終了してから再試行/Pausedへ進む
- 確認方法: 実OpenSSHのworker初回poll gateでReconnectとSuspendを再現し、回収前の待機・新規起動なし・実終了後の再接続を確認。負対照、外部起動確認、独立再レビュー。
- 確度: high
- 次の行動: retry
