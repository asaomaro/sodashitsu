# 構造設計: native server startup

## 全体 / 責務
```mermaid
flowchart LR
  Soda[soda binary] --> Runtime[Server runtime]
  CLI[sodactl client] --> HTTP[HTTP1 routes]
  HTTP --> Auth[AuthService actor]
  HTTP --> Doc[Validated SessionDocument]
  HTTP --> WS[WebSocket session]
  Runtime --> TCP[Bounded TCP accept]
  TCP --> HTTP
  WS --> Clients[Client registry / lifecycle]
  Auth --> Clients
  Auth --> Files[Native state IO]
  Files --> Pool[OperationPool / PreparedWrite]
  Files --> Lease[Process lease]
  Runtime --> Files
```

Rootが実装と一次source確認を行う。別contextはdoccheck/taskcheck/cross/fresh finalだけ。旧Node API/移行reader、fake成功store、legacy adapterなし。現在のtyped IO/認証/domainを直接接続する。

## Modules / 恒久的interfaces
- server::runtime/mod.rs: Config{state_dir:PathBuf,listen:SocketAddr}、Server::start(Config) async、ServerHandle（address/take_initial_token/wait/shutdown/Drop）。初期化/manager/typed StartupErrorとStopReport、normal token reset入口。Config検証はloopbackだけ、Linux以外Unsupported。ServerHandle Debugはcredentialを表示しない。
- runtime/storage.rs: Arc<StateFiles>、private ServerLease（canonical directory identityとFlock<File>）、bounded native read/initialization/auth保存/IO settlement。AuthStorage実装は通常auth APIとpersistだけに依存。process leaseを返す/解除する公開escapeなし。全IO closureがArc<StateFiles>を保持し、context/ParentDirはclosure内だけ。
- runtime/lifecycle.rs: Arc<Clients>。同期Mutex内Status{Running,Stopping,Fault}/bounded pending+active client map、watchによるstop/個別失効、Drop登録解除/Notify drain。RevocationSinkを実装するがAuthServiceを所有しない。入る方向はRegistry→短いverify_sessionのみ、authのnotifyはstate mutex解放後。逆ロックを作らずawaitを同期区間へ入れない。
- runtime/transport.rs: TCP listener/semaphore64、OwnedSemaphorePermit付きsafe Io wrapper、HTTP1 builder/JoinSet/reap/drain。socketがupgrade先へ移ってもpermitを失わない。Root managerがlistener/JoinSetを所有し、HTTP全体20秒のtimeout/停止を確定結果として回収。proxy/HTTP2等の別入口なし。
- runtime/http.rs: current Router/Host-Origin/cookie/body/method/budgets/固定error、login/logout/session/state/health、WS admission。auth commandのOperationは待機futuresをdropしてもactorが所有。stateはArc<SessionDocument>のimmutable readonly値。
- runtime/ws.rs: registered ClientLeaseとsocketを所有。masked native websocket parser、current subprotocol/request/response、有限read/send/idle/rate。metadataやdomain変更を偽装せずread-only。Revocation/stopを優先して閉じる。on_upgrade callbackのclosure自身が事前取得leaseを所有する。
- domain::SessionDocument: 同じViewに委譲する通常Serializeを追加。typed validated documentをREST/WSへ渡すだけで、raw JSON/旧serializerを導入しない。private内容/validation/既存to_jsonは維持。
- server/bin/soda.rs: exact flags、manual Tokio runtime2workers/4blocking、SIGINT/SIGTERM、初回tokenとreadyの明示出力、stop結果/退出。offline token resetは同じleaseを使う。既存debug機能を置換しない。
- sodactl/client.rs: explicit endpointとenv secret、bounded HTTP1 Reqwest client、loginのopaque session明示出力/current domain parse/JSON結果。mainの分岐だけを追加し、debug処理と既存終了コードを維持。

## Lifecycle / 開始所有
```mermaid
stateDiagram-v2
  [*] --> ValidateConfig
  ValidateConfig --> AcquireLease
  AcquireLease --> ReadCurrentFiles
  ReadCurrentFiles --> BindLoopback
  BindLoopback --> InitializeMissing
  InitializeMissing --> InitializeAuth
  InitializeAuth --> Ready
  Ready --> Stopping: signal/drop
  Ready --> Fault: IO failure/unknown
  Stopping --> Drain
  Fault --> Drain
  Drain --> Settled: clients/HTTP/auth/IO complete
  Drain --> Incomplete: deadline
  Settled --> [*]
  Incomplete --> [*]
```

Config validation→private directory/process flock→current auth/domain両方のbounded preflight（不正で先へ進まない）→loopback bind→missing domain通常保存→AuthService Initialize/EnsureToken→manager/TCP準備→ready。token_created/initial tokenは最後の成功後にだけ呼出側へ渡す。既存ファイルは再採番/救済しない。domain readonlyは現在保存を忠実に返し、runtimeのpane稼働はまだ意味しない。

各awaitに跨るStateFiles/ServerLeaseはArc所有。start Futureが取り消されても、受理済みIO/actorは自分のArcを保持する。accepted auth saveはIOの最終result/monitor.settledまで待つ。起動failureはnew listenerを閉じ、workerが終わるまでleaseを失わない。unknown rename/cleanup errorで成功を返さず、Clientsをsticky Faultとして止める。

ServerHandle Dropは同期のstop要求だけを発行し、manager JoinHandleをdetachしてcleanupを継続する。manager futureにも事前guardを置き、cold future/panic/dropでClientsをcloseする。wait(&mut self)はJoinHandleをawait前にtakeしない取消安全な待機、shutdown(self)は同期stop後に同じmanager結果を受け取る。呼出側が待機をやめてもcleanup ownerを失わない。public APIからmanager abort/lease解放は提供しない。

## TCP / WS / 失効
TCP64permitはsocketIO wrapperのfieldなのでupgraded IOにも残る（prototype成功）。HTTP taskがUpgradeで完了しても枠は戻らない。WSのpending/active32枠はClientRegistryで別に数え、callbackの起動前にも取得する。error/failed upgrade/callback dropは同じguardが登録解除する。

登録はRegistry mutex内でRunning/空き/current authを確認してmapへ入れる。logoutが先にauthを失効すれば登録は失敗、登録が先ならRevocationSinkが登録済みguardを取消す。callbackは保存された取消状態も開始時に確認する。WS request時も同じcurrent検査、送信待ちは取消selectを優先する。送信済みbytesは撤回できないが、後続requestを失効後に処理しない。

RevocationSinkはsecretのverifierでbounded client mapを探しwatchを同期更新。mapはAuthServiceを所有しないので循環しない。ClientLeaseは自身のSecret/receiver/登録idを所有しDebugをredact。dropでmap除去しdrain通知。stop/faultは全pending+activeを取消し、新登録を拒否する。

## Shutdown / 取消 / 不明結果
managerはstop statusを現在値でも検査する（subscribe前/初poll前のstopを見落とさない）。新accept/新HTTP admission/新WS登録を止め、periodic touchを止める。HTTP Connection::graceful_shutdownを完了までpollし、WS read/sendを取消す。HTTP/WS/pending guardがなくなった後AuthService Shutdownをqueueし、先行accepted意図とtouchを終えてAuth worker/IO settlementを確認する。global poolの使用枠0と接続0、healthStopped/AuthService.wait_stoppedによるworker joinがnormal completeの条件。

10秒drain期限を超えた場合はincomplete/非zero。runtime終了処理の上限とunknown OS syscallを成功と呼ばない。終了に伴いprocessが最終的に切れたことと保存完了は別。leaseはremaining closure/state Arcにも保持される。正常時は全workerがsettleしてから最後のprocess leaseがDropされる。atomic renameのpower-loss耐久はこのprimitivesで保証しない。

## Current API / 有限予算のproducer→consumer
数値/route/statusはdesignを正典とする。HTTP1 BuilderにTimer/header boundsを明示→Axum Routerへ接続。keep_alive=trueとordinaryだけConnection:closeを同期し、101 upgradeを壊さない。WSUpgradeにはinput/frame/writeのmaxを渡し、ClientLease→socket callback→read/send/dropまで所有。subprotocol/version namespaceはcurrentだけ。typed SessionDocument Serialize→HTTP/WS DTO→native CLI parseが同じ単一schemaを使う。

AuthStorage→actorの完了result→login/logout HTTP成功を順序化する。worker故障はFault→HTTP503/WS停止、caller cutはactor result破棄だけでaccepted意図を失わない。CLIはexplicit loopback URL/no-proxy/no-redirect/no-retry/10秒/chunk上限を使い、secretをquery/argv/通常errorに載せない。

## tasksへの申し送り / 分割
新規moduleが強く結合するruntime/state/認可/transportのproducer→consumerは1つの検証可能taskとして直接接続し、start/stop/actual HTTP+WS試験で検証する。binary/CLIを次task、production外部smoke/docsを次task、最後にtest/review/deliver。全体を概ね30file以内に保つ。重要state/lifecycle/API/CLIはtaskcheck、文書/test-onlyはcross、最後のfresh finalと修正再review必須。親T4はTLS/remoteが残り未完了のまま、次の実PTY/Vueまで自律継続する。
