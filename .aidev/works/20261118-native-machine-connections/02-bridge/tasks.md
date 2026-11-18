# タスク: B private bridge / actual OS peer / service

## 実装方針
親`../tasks.md`のT2を継承する。AC定義は`../requirements.md`の「完了条件（受け入れ基準）」「相互作用の受け入れ基準」、実装契約は`../design.md`と`../architecture.md`を参照する。

OS/private endpointからactual Bridge actorと既存Sharedサービスへ結線する。01-coreのstrict codec/Flow/Bookをconsumerとして使い、normal Secret/hash/保存形式と一般Cookieを維持する。rootが実装/一次照合、重要T1–T5を個別taskcheck/local commit、T6はcross。actual SSHのA側と二server/Vue共同受入は03〜05/親T6へ残す。

## 順序 / 所有 / リスク
下の依存に従いroot直列。Bのactual root/instance/kernel UIDを持つ非Deserialize proofを最初に作り、それ以外からBridge権限を発行しない。endpoint/peer helpersは実runtime startup/CLIへ結線するまで一般online/providerを告知しない。IO/失効/physical/virtual streamはowner groupが実終結まで保持する。Caller future dropとcleanup成功を混同しない。一般sessionの永続枠へBridgeを混ぜない。悪いpeerは当該linkだけを終了、actual保存root破損はcurrent namespace失効として扱う。

## テスト方針
private root/long path/actual Unix kernel credentials/role/auth実session/HTTP-WSとowned processを使い、同UID positive/期待owner mismatch/actual別UID processの実施有無を分ける（research F14）。root HOME/SSH/state/稼働環境は不変更。actual guard変異/compile/指定FAILED/bytes SHA復元。子担当のscoped回帰を一度正式に流し、committed外部worktree/独立targetの恒久smoke、cross/fresh finalと修正再点検。外部原典/依存照合はrootが行い、点検agentへ委譲しない。

## タスク
- [x] T1: private endpoint保存/参照/identity cleanupとkernel Unix peer proofを実装する
  対象: research A2/A4/F13–F14、runtime/bridge/{mod,endpoint,peer}.rs（新）、runtime/storage.rs::StateFiles::checked_parent/pool、persist/file.rs::ParentDir/BoundedFile、persist/file/directory.rs・operation.rs/atomic.rs（参照）、必要なidentity限定unlink API、server Cargo/runtime module
  依存: なし
  AC: AC2, AC3, AC6, AC7, AC8, AC9
  点検: taskcheck必須（OS/namespace/保存/所有）。
  検証: private0700 root/0600-nlink1 endpoint、strict version/UUID/derived abstract address、StateFiles actual Flock/current identity、長いabsolute path、safe Tokio abstract Unix/kernel UID双方、symlink/mode/owner/replace拒否、未知形式非修復、own identityだけcleanup、accepted IO取消とactual lease保持。proofはwireから作らない。
- [x] T2: 実OS proof由来のephemeral Bridge認証domainと失効を実装する
  対象: research A3/F3–F4、auth/{secret,crypto,model,state,worker,cookies}.rs、runtime/bridge/peer.rs::VerifiedUnixPeer、runtime/lifecycle.rs::RevocationSink/Clients、auth tests
  依存: T1
  AC: AC3, AC4, AC6, AC7, AC8, AC9
  点検: taskcheck必須（認証/一般保存/失効所有）。
  検証: actual Unix proof factory、normal Secret parse/text/hash/persisted session不変、Bridge same raw textをnormal parseしても不許可/Cookie build拒否/非保存、loaded/blocked/generation/絶対期限/current owner、bounded separate ephemeral枠、realm close/reset/fault/shutdownでactual Clients失効、guard外通知/queued/dropまで失効保持。
- [x] T3: finite共通mux streamとphysical reader/writer/actual settlementを結線する
  対象: research A1/A4、runtime/bridge/{mux,stream,io}.rs（新）、01-core wire/control/Flow/ControlQueueとactual stream用read-only status/writable API（D8）、runtime transport resource所有
  依存: T1, T2
  AC: AC2, AC4, AC6, AC7, AC8, AC9
  点検: taskcheck必須（protocol/credit/queue/実IO）。
  検証: actual private Unix byte stream/分割と連結、bootstrap後の同Decoder/Encoder sequence継続、16channel/64KiB credit/consume時WINDOW、one writer/control優先/fair round/有限pending32、short read/write/backpressure/slow/EOF/malformed/timeout、早いWINDOW/Closed/同時Close、caller取消で枠を返さずactual task/stream join。A SSH ownerからも使えるruntime内producerで、coreへOS/authを持ち込まない。
- [x] T4: B realm/role/private Shared routerとsummaryを既存実サービスへ接続する
  対象: research A3–A4/F5–F9、runtime/bridge/{realm,dispatch,summary,link,service}.rs（新；serviceはT5 startup前のproducer）、runtime/{mod,http,ws,transport,lifecycle}.rs、Shared/CallerGrant/Hub/Source、既存http handlers
  依存: T2, T3
  AC: AC2, AC3, AC4, AC6, AC7, AC8, AC9
  点検: taskcheck必須（authority/role/resume/transport予算）。
  検証: actual factory/Shared/Auth/Clients/サービス、role exact allowlist/未知provider非告知、一般HTTPはCookieのみでactor override不可、outer guard→known Host正規化、body/URL/header/WS元上限、実B welcome/input run/connection所有、bridge8/realm64-perlink16/normalと共有transport64、resume同UID-instance-realm/token/offline60秒/絶対24h/live二重拒否、actual auth revocation watchとowned期限timerでexpire_bridgesをguard外から呼ぶ、受付済みjobのowner継続/非再送、source-changeだけのbounded summary/no端末購読/無poll。
- [x] T5: actual server startup/shutdownとfixed soda bridge CLIを結線する
  対象: research A2/A4–A5、runtime/mod.rs::Server::start/ServerHandle、runtime/transport.rs::run/wait_transport_resources/cleanup、bin/soda.rs::Action/parse/run、runtime/bridge/{mod,endpoint,io}.rs、CLI tests
  依存: T1, T2, T3, T4
  AC: AC2, AC3, AC4, AC6, AC7, AC8, AC9
  点検: taskcheck必須（起動/終了/CLI/資源所有）。
  検証: boot UUID/private endpoint公開→actual listener/Attach/Hello、固定引数なしsoda bridgeがbounded Connect stdinでのみdirectoryを受け、private root/peer UID/instanceを検証しbinary relay、stdout protocolのみ/固定有限stderr/current-thread runtime、未起動/未知endpoint/EOF/cancel拒否。T1中間producerのallow(dead_code)を削除し実startupへ接続、actual runtime/client閉鎖→virtual/physical/IO実join→自身endpoint identity cleanup→StateFiles release、B通常restartのnewinstanceとUUID state維持、remote側PTYはbridge切断でstopしない。
- [x] T6: bridge恒久smoke/関連回帰/外部target/公開契約文書を整える
  対象: research A7、scripts/smoke/.aidev/config.yml、scripts/smoke_machine_bridge.py（新）、private fixture/server tests、runtime/bridge README、子test-result/review
  依存: T1, T2, T3, T4, T5
  AC: AC2, AC3, AC4, AC6, AC7, AC8, AC9
  点検: docs/test/smoke-onlyは単独taskcheck無し、cross/fresh final。
  検証: scoped auth/bridge/transport/current service regression、actual binary→Unix→B actual service/PTY/bridge close/root cleanup、guard陰性とexact復元、committed独立target恒久smoke/strict verify。T6のformal外部実行/strict結果はtest工程で消化しcoding承認時は未チェックを許容する。private SSH A→B/served Vue/CLI共同受入は親T6へ明記して残す。
- [x] T7: 正式回帰で見つかったnormal shutdownとrealm owner完了の同一poll競合を修正する
  対象: runtime/bridge/service.rs::run、realm.rs::runのcfg(test)順序制御、正式R1のdisplay shutdown failureとscoped回帰、必要時のみ既存apps clock fixtureの切り分け
  依存: T5
  AC: AC6, AC7, AC9
  点検: taskcheck必須（状態/実終了/誤ったClosed拒否）。
  検証: status.changedを先にPendingとしてからrealm ownerがactual Clients.stopを観測してOkを返す同一pollを制御し、正常StopReport/IOjoin/identity cleanupを確認。旧branchでnamed FAILEDを確認してexact復元。serverを使わない既存apps試験は現差分が無いこととscoped結果を記録し、全体の再失敗がなければ無関係なproduct変更を増やさない。
- [x] T8: summaryの実channel closeと検出した保存namespace破損をowner全体の失効へ接続する
  対象: runtime/bridge/{summary,stream,endpoint,service}.rs、storage.rsのnamespace失効の狭い通知口、actual service/endpoint回帰
  依存: T5, T7
  AC: AC3, AC4, AC6, AC7, AC9
  点検: taskcheck必須（current authority/失効/実job終結）。
  検証: idle summaryのCloseでactual stream/job/slotが終わり、half-closeは継続し、同physicalの別channelが生存する。private実root identity/mode/server.lock破損の検出はbad UID/peer frameと分け、actual Clients/既存realm/WSを失効する。受付済みFS検証がcaller取消で失効通知を失わない。個別guard compile/namedFAILED/exact復元、関連/committed外部再検証と修正fresh final。

- [x] T9: journal仮想clock試験から実拡張processの終了deadlineを分離する
  対象: runtime/apps/tests.rs::Fixture、runtime/apps/journal/tests.rsのtime::pauseを使う3試験、extension-host/src/process/linux.rs::run（一次読解のみ）
  依存: T8
  AC: AC6, AC7, AC9
  点検: test fixtureのみの変更は個別taskcheckを増やさず、既存fresh final修正差分再reviewへ含める。
  検証: 仮想clockを進める前にfixture実childをactual stop/joinし、journalのcaller/記録/deadline/retention検証は維持。関連journal全件とcommitted外部正式smokeを通す。失敗R3生logを保持し、実processのtimerを仮想clockで飛ばして終了結果を壊さない。
