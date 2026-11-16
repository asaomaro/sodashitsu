# 子計画: actual app runtime / guarded admission / semantic operation

## 凍結scope / 順序
親03-runtimeをT1〜T7の実装とT8正式確認へ直列分解し、再分割しない。root実装/一次照合、全7実装taskは状態/protocol/権限/所有を触る重要taskcheck、各task local commit、全cross/fresh final/修正再review。01のstrict値/typed AppCallと02のcurrent domain/Source/actual保存をconsumeする。04 SDK/CLIと05完成Vueは作らず、作者peerはprivate literal NDJSONを使って実結線を確認する。

API/router/bootstrapの最小限のconsumer追従はproducer task内でも行い、T6/T7で全結線を完成する。実providerが未提供のmethod/eventを広告せず、未提供は拒否する。仮grant/固定成功/ダミーPTYを使わない。新しいapp構成はDeserialize無しAppEditへ、actual grant/現在宣言/期待Source値を確認後にだけ渡す。ordinary topology endpointから迂回させない。

## 検証方針
pure API値/budgetsと実Authority/Source/current grant/context/model/journal/Hub保存/provider最終try_send/作者resultを確認する。queue受付/actual stdin enqueue/作者完了を分け、Full再試行/容量破棄/停止/期限/登録置換/同ID別intent/早い返答/取消を実ownerで検査。負対照は一保護/指定FAILED/実build/exact SHA復元、他edit/build/review無し。現在private state/HOME/portだけを使い、既存display・通常PTY・認証を維持する。子はscoped committed外部smoke、親がactualSDK/API/CLI/servedVueの全結合と恒久全smokeを受入する。

## タスク
- [x] T1: current app API値/対象指定/結果DTOをpure contractへ定義する
  対象: research A3/A5/A6、crates/apps/src/{lib,types,limits,target,event,commands}.rsとnew api.rs/selectors.rs・tests、02 current domain型
  依存: なし
  AC: AC1, AC2, AC4, AC5, AC6, AC7, AC-I2
  検証: catalog/current宣言選択、strict構成intent/known UUID/期待revision/u53/actual run+digest参照、semantic対象指定/optional instance/名前/params object64KiB、結果raw result_json/input_schema_jsonによるu64保持。全体envelope余白とcount/depth/node予算、unknown/duplicate/nil/旧alias拒否、Debug非漏洩。parse自体をgrantと呼ばない。04のprefix解決と矛盾しない対象型を決める。
- [x] T2: actual admitted context/catalog/current bindingとcaller権限を所有する
  対象: research A2/A3/A4/A5、new server/runtime/apps/{mod,model,catalog,grants}.rs、panes/source.rs::current_with_revision/with_version、lifecycle.rs::ConnectionGrant/AuthService、RunContext::app_declarations/Authority
  依存: T1
  AC: AC1, AC2, AC3, AC4, AC6, AC7
  検証: actual current runのprivate宣言/key/digestだけを最大32保持、domain実main/view instanceとscope/project/requires_project/targets/7配置照合、catalog512KiB超はbusy/切詰め無し。Registry→Doc→Modelの順、current revision/current grantを同sessionへ固定。semantic CallerGrantは実AuthService/Secret/Clientsからのみ作る。inactive理由と通常restartの同UUID/現在宣言への収束、未承認候補を起動しない。
- [x] T3: accepted intent/result journalと有限deadline ownerを実装する
  対象: research A6、new apps/{journal,operations,worker}.rs、display/journal.rsとsettings owned ticketを規範参照
  依存: T2
  AC: AC2, AC4, AC5, AC6, AC7
  検証: 同session/known UUID/immutable intent、同intent再送無し/別intent conflict、pending全32/1run8/20s率/受付30秒/terminal5分、作者encoded結果256KiB。queued/running/succeeded/rejected/uncertainとnone/enqueued/unknown、caller drop後もworker/期限/result/cleanupを所有。未終端をevictしない、idleにpollし続けない。configとsemantic resultのdomain混同/別session readを拒否する。
- [x] T4: 実Hubへ現在宣言付き構成admissionとowned保存結果を接続する
  対象: research A2/A4/A5/A6、new apps/control.rs、panes/{mod,hub,topology}.rs::Hub handle/Job/State.apply_change/Publication、storage.rs::DomainSave、HTTP構成adapterの最小consumer
  依存: T3
  AC: AC1, AC2, AC3, AC5, AC6, AC7, AC-I2
  検証: Weak<App Broker>のadmission tokenと実same-session ConnectionGrant/期待revision/current run+digest/対象をworker選択確定点で照合。pure AppEdit→実保存→Sourceへ結線し、cancel/停止中のaccepted IOを失わずPublicationのactual effect/cleanup/不明をjournalへ返す。add/moveは現在宣言、remove/close/set_projectは実run無しでも現在対象/grantで可能。保存後run停止のinactiveを許し実保存を偽らない。
- [x] T5: 実author登録/返答とtyped AppCall最終配送guardを接続する
  対象: research A3/A4/A6、new apps/{ports,delivery}.rs、apps/model/operations、host/controller/ports.rs::{send_owned_app_call,app_call_not_sent}/pump最終hook、OwnedEvent::from_app_call、strict Register/AuthorResult
  依存: T4
  AC: AC2, AC4, AC5, AC6, AC7
  検証: app.registerはactual key/version/changedを返す。Registry→Source→Modelで固定target/instance/anchor/run/操作登録版/呼出期限/CallerGrantを各Full試行毎に照合し一回だけ実send、成功enqueue印を作者早期resultより前に確定。unsent/容量破棄は同ID終端、sentを未実行へ戻さない。登録置換はunsent失効/sent旧版継続、別run/古いtarget/二回目result拒否、u64とopaque結果保持。
- [x] T6: ScreenPorts routerと実startup/target失効/停止回収を完成する
  対象: research A2/A3/A4、runtime/{mod,transport}.rs、extensions{.rs,/control.rs}::ScreenPorts/Host、new apps worker/owner、Source watch/ControllerLinkの弱参照
  依存: T5
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7
  検証: Hub/Source→App Broker→typed ScreenPorts→Controller→弱いlink bind→listenerの順、self strong cycle無し。featuresは実2method/1eventを提供時だけ広告し既存7+app.call=8event上限内。display stopped/owned_panes/close_owned/is_screen/send_owned_actionを保持。target閉鎖/reanchor/宣言やscope失効/接続失効/server stopでqueued/sentと実段階/結果を回収し、owned期限/IO/処理をjoin。app binding由来faceの回収も既存display ownerへ正規に伝える。
- [ ] T7: strict認証HTTP/catalog/構成/semantic APIとknown結果を完成する
  対象: research A5/A6/A10、new runtime/http/apps.rs、http.rs::router/bounded body/Host-Origin/query guard、new apps public methods、server/tests/new app runtime/API fixtures
  依存: T6
  AC: AC1, AC2, AC4, AC5, AC6, AC7, AC-I2
  検証: actual cookie/session認証、UI catalog/changeは実Soda-Connection-Id/same-session grant、semantic list/call/known readは実CallerGrantだけでCLIをscreenへ偽装しない。有限native JSON・正確u64・safe error/status、known ID別intent拒否/結果read-only/自動再送無し。無権限/expired/別session/旧connection/悪意query/overbudget/偽targetを非破壊拒否。実NDJSON peer/実APIでproducer→runtimeの単独結線を確認しSDK/GUIの全結合は親へ残す。
- [ ] T8: 正式単独検証と独立review後に04へ引き継ぐ
  対象: T1〜T7/test-result/review/walkthrough/current API手順/committed外部scoped smoke/親進捗
  依存: T1, T2, T3, T4, T5, T6, T7
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I2
  検証: test/reviewで消化。重要taskcheck/cross/fresh final/修正再review/negative/exact復元/strict verify。通常保存・actual app/APIまでを受入し、SDK/CLI/current Vueの未結合穴を04/05/親へ明記。子review後04へ自動前進、途中push無し。
