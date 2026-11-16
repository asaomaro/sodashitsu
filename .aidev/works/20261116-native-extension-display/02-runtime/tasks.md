# 子タスク: 表示serviceの実runtime/保存/transport

## 実装方針 / 順序
親tasksの02-runtime境界と01-coreの検査済みproducerを継承し、scopeを再決定しない。rootが同期document/source→実Broker/Ports→有限view/queue→現在Preferencesの所有IO→認証HTTP/journal/body→実WS/終了所有の順に直列で実装する。各重要taskに独立点検とlocal commitを掛け、途中push/PRなし。T7の正式確認はtest/reviewで消化する。

## リスク / 留意点
Registry→現在document read→Modelのlock順、同期callback内のawait/再入/通知禁止を維持する。Hubの保存→同期scope公開→document公開→watchを唯一のsourceとし、Hostの古いwatch/管理前再publishを撤去する。実ControllerLinkは一度だけ結び、固定trueの権限/providerを置かない。readLog無副作用・Checked package verifier・登録編集の128KiB例外・PTY ACK/resize/focusを保つ。

run32枠とrate、実ConnectionGrantとWS lease、prepared frame/queue/ACK、body実Drop、Preferencesの実worker/cleanup/leaseの寿命を混同しない。callbackへ受け付け済みtransport bytesの遡及消去は保証しない。unknown/旧保存reader・移行handoff・暗黙修復・作者データのDebugを追加しない。固定assetの実体/CSPは03が提供するため、本子で存在しないpageや常に成功するrendererを作らない。

## テスト方針
本子はcurrent source/実Registry/Ports、Broker/実grantの単独契約、有限queue/ACK/回収、現在Preferencesのstable read/CAS/owned IO/実effect/cleanup、HTTP/WSの認証・body/leaseの単独契約を受け入れる。実renderer/served Vue/実Rust-Nodeからの全結合は親へ残す。既存Controller20とserverの関係する機能は退行を検証し、変更のない全browser/全21smokeを子で反復しない。正式起動確認はcommitted外部worktree/独立targetの適切な現行入口で行い、新displayの恒久結合入口は04/親へ用意する。

T1〜T6は状態/保存/権限/プロトコル/所有の変更なので全てtaskcheckする。T7はtest/reviewの確認で自前product差分を生まず、task_checksに加算しない。cross/fresh finalと修正差分の再reviewを省かない。保護の負対照は一箇所ずつ実rebuild/指定FAILED/raw/exact bytes/SHA復元を記録し、その間は他edit/build/点検を止める。

## タスク
- [x] T1: Hubの現在documentと拡張scopeの同期sourceを結線する
  対象: 親research A2/A3/A4、runtime/panes/{mod.rs,hub.rs}のHub/current/State::publish、新panes/source.rs、runtime/extensions.rs::snapshot/publish/Host::start/own/run、runtime/mod.rsの起動、source/既存Host単独tests
  依存: なし
  AC: AC2, AC5, AC6, AC7
  検証: 実ControllerLinkの初期bindingをlistener前に完了、一度だけbind、保存→同期Registry公開→document write→watch、with_currentのArc同一性/期待Workspace/lock順、古いHost watchと管理前再publish不在。変更中のsource不一致は副作用なし、readLog無副作用、通常Hub/Host起動停止・更新/権限失効を確認。実serviceの成功stubを作らない。
- [x] T2: 実Broker/Portsへ現在display CRUDとownerの回収を接続する
  対象: 親research A1/A3/A4、01-core公開API、新runtime/displays/{mod.rs,ports.rs}、extensions/control.rs::ScreenPorts、runtime/mod.rs/Server ownership、server Cargo.toml、panes/source.rsの公開中fence、実Rust/Node fixture、Broker/Ports単独tests
  依存: T1
  AC: AC1, AC2, AC5, AC6, AC7
  検証: actual Authority/source/binding/登録allowと実runをcore ownerへ変換、current methods/limits/policyを広告、本文/作者dataを通常metadataへ含めない。set/list/close/featuresを実Modelへ委譲し、sendの実recipient受付とmethods追加はT3で完成、現在pane/owner/version/policyの最後のtransport guard、通知はlock外。stopped/scope/pane/TTL sweepで面・rate・contextを回収し、weak link/worker終了で強い循環を作らない。renderer未接続時にqueued/成功数を偽らない。
- [x] T3: 接続leaseが所有するview/readiness/送信queueとACKを実装する
  対象: 親research A5、architectureのview/送信境界、新displays/view.rsとBroker、lifecycle.rs::ConnectionGrantの現行接点、view/queue単独tests
  依存: T2
  AC: AC1, AC2, AC3, AC5, AC6, AC7
  検証: actual connectionのpane集合64/capability/subscription UUID、prepared frame64と正確なtarget/version、古いclosed/ACK拒否。lease寿命ActionRate、send queue16/256KiB(active含む)/metadata latest128KiBと両者一つのin-flight、公平交互/3s期限/現在data_jsonのescaping予算。新version/たたみ/policy/scope/lease終了でready/queued/activeを回収し、sendは実recipient queueへ入った数だけ返す。実frame実行済みとは扱わない。
- [x] T4: 現在Preferencesのstrict load/CASと所有された保存を実装する
  対象: 親research A4、新displays/settings.rs、storage.rs::StateFiles/ServerLease/OperationPool/PreparedWriteの限定seam、Broker policy/起動・終了接点、Preferences/実IO単独tests
  依存: T3
  AC: AC2, AC5, AC6, AC7
  検証: strict schema_version1/versionUUID/script_html_enabled、missing false+一つのmemory version/read非書込、invalid/unsafe/unknown起動拒否/非修復。実lease/shared pool2/単独writer/queue8、同Context stable read/現在diskとtargetのCAS/no-op bytes-mode保持/commit直前grant。caller取消後もworkerが実effect/cleanupを保持し、commit後同Broker lockでpolicyとscript面/queue/操作を失効。未完了IOがleaseを保持し正常終了を偽らない。
- [x] T5: 実画面grantのHTTP/bodyと操作journalを追加する
  対象: 親research A5、新runtime/http/displays.rs・displays/{body.rs,journal.rs}、http.rs::admit/router、lifecycle.rs現在grant、Broker/Preferences、controller/{runtime.rs,pump.rs}のdeferred mailbox notify限定seam、HTTP/body/journal単独tests
  依存: T4
  AC: AC1, AC2, AC3, AC5, AC6, AC7
  検証: 現在POST routesとstrict snake DTO/unknown拒否、cookie+実ConnectionGrant/同session、既定8KiB/registration128KiBを保ちaction16KiBだけ事前grant例外。raw UTF8本文2MiB/no-store/nosniff/target-byte header、全体4/接続2のbody ownerをactual Dropまで保持しchunkごと現在grant/source/owner/version/policy検査。journal32/終端5分/pending非evict、known ID+session+完全intent、重複再実行なし/実effect/cleanup/観測のみ再読。actionはcurrent prepared frame、本文/dismiss/reportはcurrent登録rendererとtargetを検査して受け付け、通知/IOをguard外へ分ける。
- [x] T6: WSとserverの実生存期間へ購読/配送/回収を結線する
  対象: 親research A4/A5、ws.rs::runとcurrent parser/connection owner、runtime/mod.rs/transport.rs/Host終了接点、T3〜T5の実Broker、WS/終了単独tests
  依存: T5
  AC: AC1, AC2, AC3, AC5, AC6, AC7
  検証: 実WSlease/grantでdisplay_subscribe/frame/ackを処理、ready登録は本文取得/channel準備後の契約、current metadata/data_jsonを実ACK窓へ配送。3s未ACK→1013/全view回収、stale subscription/版/policy/sourceの失効、接続/認証失効とserver終了のbody/view/worker/lease所有。既存PTY global1ACK/64pane/resize2latest/選択所有を保ち、placeholder assetや偽rendererを配信しない。
- [ ] T7: runtime consumerの正式検証/cross/fresh finalと引継ぎを完了する
  対象: 子test-result/review/walkthroughとT1〜T6のscoped/static/負対照/committed外部smoke、親進捗
  依存: T1, T2, T3, T4, T5, T6
  AC: AC1, AC2, AC3, AC5, AC6, AC7
  検証: test/reviewで消化。単独service/実IO/current grant/HTTP-WS契約、既存機能の必要な退行/static/minimal、committed外部起動確認とfresh final/修正再reviewを記録。fixed assets/served Vue/実SDK全結合の穴を03/04/親へ明示して、review後も自律継続する。
