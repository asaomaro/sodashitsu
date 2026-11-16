# 構造: 表示model・現在scope・実renderer

## アーキテクチャ概要
crateの依存はdisplay→domain/protocol、host(controller featureだけ)→display、server→host/display/persistとする。displayからhost/serverへは依存しない。Vueとframeは現在wire契約の別consumer。状態の真実は用途ごとに一つで、scopeのpublish ownerはHub、表示のownerはBroker、設定IOのownerはPreferences workerとする。

```mermaid
flowchart TD
  Hub[Hub domain publication] --> Link[weak ControllerLink]
  Link --> Registry[Authority Registry]
  Host[Controller pumps] --> Ports[ScreenPorts + DisplayPorts]
  Ports --> Broker[Display Broker]
  Broker --> Model[pure display Model]
  Broker -. weak events .-> Link
  HTTP[HTTP / real ConnectionGrant] --> Broker
  WS[WS subscription / ACK] --> Broker
  Prefs[owned Preferences worker] --> Persist[StateFiles lease / OperationPool / PreparedWrite]
  Prefs --> Broker
  Vue[Vue current client] --> HTTP
  Vue --> WS
  Vue --> Frame[opaque fixed frame / MessageChannel]
```
Broker→LinkはWeakだけで、Controller→Ports→Broker→Controllerのstrong cycleはない。Publicationの呼出はHubからRegistryへの同期処理で、Hubのdocument write lockとは同時に保持しない。

## コンポーネント / モジュール
### producer: coreとhost接点
- `crates/display/{Cargo.toml,src/lib.rs,types.rs,wire.rs,limits.rs,model.rs,rate.rs}`（必要時testsは別file）: 検査済みId/Version/Owner/Target/Set/Action/Data、Metadata/ContentSnapshot/Closed、core Modelとlimits/rate。本文Arcはprivate。transportや権限の真実を持たない。
- `display::Limits`が表示/ownerの有限値の単一定義。host NoServicesの限界広告もここから作り、未実装wait/layoutを成功した機能として広告しない。hostのcontroller以外のfeatureには新依存を追加しない。
- owner slotは実run単位で最大32、面の寿命から分離する。Ports.features/handleは実Authorityがcurrentのときだけownerを登録し、stoppedでrateと一緒に回収する。最後の面のcloseはrunのset/send rateを消さない。画面action rateもsubscriptionではなくWS lease単位で保持する。close/setやview再登録によるrate resetを許さず、未知name/targetで新bucketを作らない。
- `host/controller/runtime.rs`: Weak<Shared>を持つ公開ControllerLink。publish_snapshot/owned_eventは既存の本体と一つの実装へ接続する。リンクは起動権限/任意run生成を提供しない。
- `host/controller/model.rs`: paneの期待Workspace(id/cwd/project_dir)/optional allowを同じRegistry lockで検査する同期guard。
- `host/controller/ports.rs/pump.rs`: Display Target付きOwnedEventの現在shape、閉鎖のpayload除去、新しいobject-safe send_owned_action closure。defaultはstale。callbackは同期・最大一回・保持不可で、accepted/full/stale/closedを返す。pumpがRegistry guardを持ち、providerが現在modelとtransport受付を直列化する。

### consumer: server ownership
- `runtime/panes/{mod.rs,hub.rs}`: `ScopePublication`のone-time bindingと`with_current(expected Arc,closure)`を提供する。起動時binding後、domain保存→scope publication→document write→watch配信を一つのsource ownerが行う。
- `runtime/extensions.rs`: 初期documentをpublishし、以後はHubの実publicationだけを使う。非同期watch/管理操作前の再publish経路は撤去する。既存readLog無副作用、package Checked resolver、実ScreenPorts/管理journal/終了ownerは維持する。
- `runtime/displays/{mod.rs,ports.rs,view.rs,body.rs,journal.rs,settings.rs}`を基本境界とする。Brokerは同期model lockとwatch/latest token、ownerの実RunContext（AuthorityはWeak）、connectionごとのview/ready/queue/ACK状態を所有する。固定順のlockだけを使い、IO/await/通知はmodel lockの外。
- `displays::Ports`は現在contextをcore ownerへ変換する。ScreenPortsの実is_screenは維持し、業務handle/features/回収だけをbrokerへ委譲する。script policy/版変更はcoreとready登録/queueを同じlockで無効化する。
- `displays::Preferences`はstrict現在documentとowned writer/queue8を持つ。StateFilesへprivate parent/leaseを検査する限定接点を足し、共有pool2でstable read/PreparedWriteの実effect/cleanupを保持する。結果とpolicy公開をcaller futureへ所有させない。
- `http/displays.rs`と`http.rs`、`ws.rs`: actual grant/strict入力、content raw body、resource view登録、metadata/dataの単一in-flight ACK。大body例外はaction16KiBだけで事前grant。他の8KiB/registration128KiB/PTY既存budgetを維持する。
- `runtime/assets.rs`: 固定static/script frame page/JS/CSSの明示whitelistと専用CSP/header。主画面にframe-src self以外の作者script許可を追加しない。

### consumer: Vue/frame
- `web/src/displays.ts`（pure wire/limits/target）、`display-client.ts`（現在view/本文/readiness/ack・accepted結果）、既存Clientの新method/event接点。接続epochとsubscription UUIDを明示し、ordered WS consumerでHTTP待ちをしない。
- `components/DisplaySurface.vue/DisplayFrame.vue/DisplaySettings.vue`、必要な小さいframe/focus helper: pane right/top、Disclosure/dismiss、明示script engage、非steal/復帰、通常設定dialog。
- `web/src/display-frame/`（static renderer/sanitizer、script bridge、page source）: Marked18.2.0/DOMPurify3.4.18はframe側だけにbundleする。script bridgeは自己完結inline、作者scriptとは親windowの権限を共有しない。Viteの固定出力とlicenseをserver埋込へ接続する。
- `App.vue/PaneView.vue/style.css`: 既存terminalのkey/ref/ResizeSchedulerを保持して表示領域を追加する。frame/本文の破棄はPTY widgetの破棄を伴わない。

## インターフェース / データモデル
詳細wire/予算はdesignを正典とする。producerは次の契約を公開し、subtaskで別schemaへ再決定しない。

|境界|入力|出力/所有|
|---|---|---|
|wire→core|strict現在Value/UTF8、検査済UUID、ownerと時刻|検査済Command/固定Error。本文は一度だけcore Arcへ取り込む（借用Requestからの有界な一時copyは予算と区別）|
|core更新|trusted owner/pane/Target、Command|metadata/Arc snapshot/回収metadata。通知/IOを実行しない|
|弱いlink|SnapshotまたはRunIdと検査済OwnedEvent|本Controllerと同じ判定。upgrade不可/停止は拒否|
|現在副作用guard|期待document Arc→Workspace binding/Target→Authority|Registry→document read→model lockの順。document/sourceが違えばeffect無し|
|本文read|実grant/subscription/current Target|全体4/connection2のbody owner。16KiB程度のchunkとactual Dropまでpermit/Arcを保持|
|設定change|caller-known ID/期待version/flag/実grant|owned IO終端、実effect/cleanup、commit後policy。journal32/終端5分|
|view/frame|実connection/subscription/pane集合/capability、Target/ready・closed|最大64 prepared frame/connection。古いtarget閉鎖は新登録を変えない|
|送信|現在Target/dataとprepared recipients|connectionごと16件/256KiB（active含む）、metadata/latestと交互、一つのACK window|

操作IDと完全intentは一度だけ結び、同IDの再実行や別内容への再利用を拒否する。effect enqueuedは作者実行完了ではない。許可/版/scope変更でapplication queueのaction/sendを破棄し、transport受付済みbytesは遡及消去を保証しない。error/status/journalをtypedにし、任意path/本文/題/dataをDebugへ入れない。

## 処理フロー / シーケンス
### 起動とpublication
1. private StateFiles/lease、現在domainとpreferencesを検査する。missing prefsはin-memory falseのみ、invalidは修復しない。
2. auth/Hub/Brokerを作り、実PortsでControllerを作る。BrokerへWeak ControllerLinkを一度設定し、Hubへその実ScopePublicationを一度結ぶ。
3. 現在documentを初期publishし、必須bindingが揃ったことを確認後だけlistener managerを開始する。standalone試験も現在source ownerを明示する。
4. 後のHub mutationは保存後にRegistryへ同期publishする。Registry新/共有document旧の短い間はbinding/Arc guardが不一致を拒否する。逆順のlockとHost watchからの古い再publishはない。

### setと実frame
```mermaid
sequenceDiagram
  participant E as Rust/Node extension
  participant P as Ports/Authority
  participant B as Broker/Model
  participant W as real WS renderer
  participant F as opaque frame
  E->>P: display.set
  P->>B: guarded current source + owner set
  B-->>E: metadata / capable renderer count
  B-->>W: ACK-window metadata snapshot
  W->>B: display_ack
  W->>B: content(current target, actual grant)
  B-->>W: bounded raw UTF8
  W->>F: fixed page / one bootstrap port
  F-->>W: first ready + load
  W->>B: display_frame ready(current target)
  B-->>W: registration ACK
  W->>F: render once through port
```
readyはpreparedの意味。本文が実行/描画済みとは呼ばない。render失敗はrender_failed reportで回収し、version変更/たたみ/接続変更では旧frame/queueを失効させる。set後すぐsendした場合はまだrecipientが無くqueued=0になり得る。初期内容はsetへ含める。

### action/send/回収
frame→親portのdataをbounded検査し、現在prepared Targetとknown operation IDでactionを送る。Brokerが実grant/Registry/document/modelを検査してmailboxへ受付。pumpが送る直前に同じcurrent Target/policyをproviderの同期closureで確認し、staleなら捨てる。閉鎖通知は機密payloadを含めず、既存scope送信ルールに従う。

sendはprepared recipientsだけへ受付し、current subscription/Targetでqueueに固定する。metadataとsendのACK windowで一つだけtransportへ送り、親はportへ引き渡してACKする。collapseや版/許可変更はready/queued分を消す。見えないframeに無制限に蓄積しない。3秒未ACKでWS1013となり実lease/viewを回収する。

TTL/run停止/pane閉鎖/範囲逸脱/設定解除/dismiss/reportはcore共通closeを通り、body readの次chunkと新操作は現在判定で拒否される。notifyの失敗はmodel回収を取り消さない。設定commit後は同broker lockでpolicyとscript面・queueを変え、その後に通知/journalへ反映する。

### 終了
Clients停止で新入力/本文を止め、WS/HTTP body ownerを実終了まで回収する。displayのタイマー/設定writer/journalは新規受付を止め、accepted IOとpolicy反映/cleanupを終えてからjoinする。extension停止callbackとmodel全回収はidempotentで、順序が逆でも再作成しない。transportの最終Shared/StateFiles/全pool/actual permits待ちへ統合し、期限後もcleanup ownerがleaseを保持する。

## 設計判断 / 参照
D2〜D4の同期publication/弱いlink/固定frame/prepared登録とACKを採用する。根拠はresearch F2〜F10、明示Primary URLと実probe。全PTY actorへサービスを集約する案、非同期pollの短縮、strong Controller cycle、本文公開HTML echo、主画面のscript許可緩和、自作旧sanitizer/互換readerを採らない。

## tasksへの申し送り
詳細化でtests/固定asset/Host試験更新を含む見込みが約50〜60filesへ増えた（機能scopeはdesignのまま）。単一codingへまとめず、親tasksで単層3子を候補とする。
- producer: pure model/strict wire/予算・TTLとhostのlimits共有/弱いlink/同期guard/現在OwnedEvent・delivery callback。
- server: Hub同期publication/Host watcher撤去、実Ports/Broker、preferences IO/owned journal/lease、real HTTP/WS/body/frame registration/ACKとscoped検証。frame固定assetの埋込接点はこの子で定義し、実UI結合は親へ残す。
- Vue/frame: current client/parser/本文/port、実pane/basic layout/設定dialog/isolated page・bundle/license、scoped pure/DOM検証。
producer→server→Vueを直列にし、子testは単独契約だけ、親が実Rust/Node/current grant/served assets・browser/全smokeとfresh finalで結合を受入する。各重要taskは独立点検/負対照/local commit。scope同期/accepted IO/readyとsend/解除をまたぐcrossは子と親の双方で射程を分ける。未提供の実renderを固定true/fixture成功で代用しない。
