# 設計: 拡張タスクの準備・保存・起動の所有

## アーキテクチャ概要
current wireの値とsafe file IOをcore、実run/instance/保存/processをserver、作者の操作と観測をSDK/UIへ分ける。task IDはserver recordの名前であり、起動権限を持つbearerではない。通常Source publicationとの競合はbusyとして返し、実owner/binding不在のnot_foundと区別する。保存と初回起動はHubの単一ownerが順に所有する。

```mermaid
flowchart LR
  A[Rust / Node author] -->|NDJSON task methods| P[ScreenPorts]
  P --> B[Task Broker / finite records]
  B --> G[Actual Authority + Source instance epoch]
  B --> I[Bounded Task IO]
  I --> C[SelectedFile snapshot + pinned directory]
  B -->|typed owned TaskJob| H[Single Hub]
  H -->|pure background plan| D[Domain]
  H --> S[StateFiles save / Source publish]
  H -->|current activation commit| O[Prepared native PTY owner]
  O --> T[Normal Slot / ExitObserver lease]
  A --> F[Static form / current display version]
```

## コンポーネント / モジュール
- `crates/tasks/src/{lib,values,status,kind,limits}.rs`: strict serde request/response、新UUID/relative path/kind/code、direct argvとbounds。protocol、artifacts、serde/uuid/getrandomへ依存。Controller/server/PTY/GUI依存無し。TaskStatusのstateは保存/起動結果の観測値で、LLM完了を意味しない。
- `tasks/src/{file,io}.rs`: Linux Snapshot/PreparedDirectoryのprivate File、root identity、固定prefix付きprompt、exec pathを保持する非Clone/非Debug prepared値。IO active2/queue8、取消とactual blocking join、task用64KiB/UTF8/NUL/empty制約。非Linuxは明示Unsupported。独立metadataとCoreのproject identityを照合し、Coreと同じrootのdataだけをsnapshot化する。
- `artifacts::SelectedFile::project_identity()`: Linuxの(root dev, inode)を値で返す非認可API。raw FDやtokenは返さない。Coreの既存read/HTTP処理は同じ。
- `domain::SessionDocument::plan_task_pane(...)`: actual resolved workspace/tab/anchor pane、server指定project/shell、現在時刻から背景splitのChangeを返す非Deserialize API。new paneはUUID、通常layout/pane boundsを再利用。focus/active workspace/tab不変、zoomは新paneを見えるよう対象tabで解除する。public Editのwire shapeを広げない。
- `runtime/panes/source/instances.rs` と `apps::InstanceBinding`: artifact固有のprivate名を所有instanceへ一般化するだけ。instance epochはmain/viewのowner/project/key/target changesで進み、unrelated focus/labelやtask自身の通常terminal追加では進まない。Sourceから同readのdocument/epochを取得する。
- `runtime/tasks/{mod,targets,prepare,records,owner}.rs`: Brokerがactual RunContext＋Sourceに結んだrecordを所有する。Core IO、run停止、期限/Clients停止、reserve/start/status/cancelをまとめる。recordは値metadataとready/queued時のPreparedを持ち、Hubがdequeue/current確認後にPreparedをguard外へ一度moveする。cancel/expiry/target失効で取り外したpayloadのdropはguard外。queued/creatingの取消はintentだけを記録し、受理済みjobの完了までphaseを保持する。delivery lossはobserverでもunknownとして読み、workerが既に停止していても取消済み／未実行とは断定しない。
- `runtime/panes/task_jobs.rs`: Hub側task creation/activation。既存topologyのlaunch-before-saveを使用せず、pure Changeをpreflight→save/publish→Slot::newで適用する。生成されたpaneは失敗時に勝手にrollback削除しない。保存effect/cleanup/publication結果をrecordへ一度ずつ戻す。
- `panes::Job`: `Authenticated{secret,operation,reply}` と `ExtensionTask(TaskJob)` のprivate enum。通常HTTP/WSのauth検査は前者へ維持。後者はactual Authorityを持つTaskJob固有検査だけで扱い、public OperationやDeserializeへTaskJobを出さない。両方が同じ32 queue枠を使う。
- `panes/owner.rs`: 共通 `PreparedStart` がLiveSession/2-spawn枠/必要な描画資源を非起動で用意し、`activate`がSpawnSpecと任意のowned directory leaseをactual blocking closureへmoveする。通常startも同じlease/reap処理を利用する。new unsafe/pre_exec処理は追加せず、既存PTY所有kernelは不変更。blocking spawnのpanicを未知結果として扱い、信頼できるchild outcomeが無ければnamespace leaseをruntime終了まで保持する。
- `extensions::Host/ScreenPorts`: Task Brokerをnative providerへ実際に渡したときだけtaskを扱う。featuresは実runのAgentStart許可を照合する。stoppedは当該runの未commit recordへcancel intent。shutdownはIOとHub受理済みjobをsettleする。
- SDKとexamples: public5methods/strict values/固定enumを両言語で対応。既存static formの通常label/controlsを使用。ローカルgenerationとcurrent display versionで古い結果を拒否する。GUIへ新しいarbitrary-command機能は足さない。

## インターフェース / データモデル
wire正典はdesignの5methodsとTaskStatus。型の重複を避け、Rust SDKはCore DTOをre-exportする。Nodeは同契約のbounded clone/validationとtyped public helperにし、raw caller objectを後から読み直さない。business errorsのcode/messageは固定。

内部 `Target` はactual RunContext、InstanceBinding、owning epochと実workspace scope値のsnapshot。`Record` はtask UUID、Target、kind/path、state、有限expires、start deadline/cancel intent、nullable pane/run、save effect/cleanup、固定error、Option<Prepared>、atomic delivery-loss flag。creatingのpaneは保存予定UUIDで、未決着のeffectはunknown。実reportがNoneなら最終結果のpaneはnull、replaced/unknownなら既知UUIDを残す。serialized statusへAuthority/内部path/promptを含めない。

`TaskJob` のqueue tokenはrecord identity/Target/Brokerへの弱いcompletion link/atomic delivery-loss flagだけとactual StateFiles leaseを保持する。Preparedは受付guardでrecordから外さず、Hubがdequeueして現在性を確認してからguard外へmoveする。queue受け手の消失時にtokenがguard内でdropされても最後のdirectory FDを閉じないためである。dequeue後のactual IO/activationはHub/IO ownerがpayloadを所有する。Brokerは独立owner/IO join handleをshutdownまで保つ。記録側の喪失はsuccessに変換しない。

`PreparedStart` は非Clone。取得にawaitを要するspawn枠とLiveSessionをguard外で用意し、まだOS childは無い。Hubはその後current guardでactivation committedを記録する。guardを抜けた後はawaitによる外部caller lifetimeから独立した同Hubのowned flowがactivateし、結果が出るまでjobを捨てない。通常shutdownはHubのqueue drainingとactual owner/reapを待つ。

## 処理フロー / シーケンス
```mermaid
sequenceDiagram
  participant A as Author
  participant B as Broker
  participant I as Owned IO
  participant H as Hub
  participant S as Persist/Source
  participant O as Native owner
  A->>B: prepare(target,kind,path)
  B->>B: actual guard + bounded record reservation
  B->>I: snapshot / pinned project
  I-->>B: prepared or fixed failure
  B-->>A: known task ID / ready or preparing
  A->>B: start(known ID)
  B->>B: actual guard + reserve queue + ready→queued
  B->>H: typed TaskJob (metadata token)
  B-->>A: accepted status
  H->>H: reauthorize / background plan
  H->>S: save / publish unstarted pane
  S-->>H: effect + publication + cleanup
  H->>O: prepare resources without child
  H->>H: current authority/instance/cancel/deadline commit
  H->>O: activate direct argv + directory lease
  O-->>H: owned Handle or actual failure
  H->>B: generated pane/run + outcome
  A->>B: status(known ID), no new work
```

準備失敗はfailed。readyからのcancelはcancelledでpayloadをguard外に破棄。queued/creatingのcancelはintentのみで既に始まった保存は最後まで所有する。publish後は未起動paneが残り、cancel/stale/期限を再検査してspawnしない。save unknown/cleanup failureはspawnせずunknown/failedと実effectを返す。commit後cancelはstateを変更せずcancel_allowed=false。OS childの成功が不明ならunknownであり、自動再実行しない。

prepare時に現在documentの所有世代とrootをcaptureする。IO返却時にもactual guardを取り直す。main/view削除、run再起動、AgentStart許可変更、project往復を同じ古いTargetで通過させない。AgentStartはAuthorityのrun revisionに従い、project/instance往復はSourceのowning epochに従う。artifactとtaskで別の世代を計算しない。

## 並行性 / lifetime / shutdown
- lock順 Registry→Source→records。全guard callbackは同期の値検査/有限map遷移/try_sendのみ。IO、await、通知、Source再publish、最後のFD/prompt dropを外へ出す。
- new prepareとstartの受付をClients状態で閉じ、stopped/run変更で未commitをcancel。Hubに受理済みのtyped jobは既存のdrain対象に含める。Hub jobがBroker ownerの終了を待つ循環は作らない。
- `runtime/transport.rs:180` の既存shutdownはpanes.wait_stoppedの後にextensions.wait_stoppedを待つ。Task IO ownerはClients停止を購読し自律的に受付を閉じるため、後者に到達するまで新jobを送り続けない。待ち順はHub drain/reap→extension controller drain→task IO実終了→Broker残payload破棄→StateFiles解放。actualIOがまだblock中ならpublic shutdown deadlineでIncompleteでも内側owned cleanupはleaseを保持する。
- Fileを持つworkはstarted後にcaller Dropだけでabortしない。actual blocking workがFDとbudgetを最後まで保持する。IO ownerのjoinは取消可能futureに移して失わない。
- 起動しなかったpaneを残す場合も通常Startは/bin/shだけ。snapshot/argvは永続化しない。復元やresult lookupがtask processを自動生成する経路は無い。

## 設計判断
prepare/start分離は有限dedup expiry後の二重実行を避けるため（D3）。保存前のagent先行起動を止めるにはHub専用pathが必要（D4）。root pinは調査済み実PTY probeを根拠とし、Kernel unsafeを増やすfchdir hook案を採らない（D5）。Coreを直接HTTP artifact公開に結ぶ案はScriptHtml許可とtaskの権限を混同するため採らない。通常SDKやGUI sessionを捏造して再利用する案も採らない。

## tasksへの申し送り
source/Core pure/IO→serverのactual認可/保存/Hub→SDK作者/UIの順に段階点検できる。関連file合計は数十を超える見込みなので、tasksで3境界の単層split判定を行う。単独で製品機能をdeliverした扱いにせず、最後に実Rust/Node→served Vue→native PTYと保存の結合受入を行う。重要taskcheck、cross、fresh finalを全層で記録する。文書だけのtaskはcross。上位のT7 operator/desktopとT8以降、他OS/正式性能は未完了のまま引き継ぐ。
