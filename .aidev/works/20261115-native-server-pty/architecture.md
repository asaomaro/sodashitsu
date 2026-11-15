# 構造: server domain ownerとpane owner

## アーキテクチャ概要
```mermaid
flowchart LR
 HTTP[認証済HTTP/currentWS state] --> Admission[grant + Running + queue32]
 Admission --> Hub[domain/slot owner]
 Hub --> Save[StateFiles shared async writer/pool2]
 Hub --> Public[Arc current document]
 Hub --> Spawn[blocking start permit2 + lease]
 Spawn --> Started[new PTY + independent lease observer]
 Started --> Pane[per-pane owner + control32]
 Pane --> Terminal[LiveSession Owner + deadline]
 Pane --> IO[PTY input/output bounded queues]
 IO --> Child[new child process group]
 Child --> Observe[independent ExitObserver]
 Observe --> Lease[files lease until settlement]
```

## コンポーネント / interface
- new runtime/panes/mod.rs: Hub handle/32intent queue、currentdocument RwLock<Arc<SessionDocument>>、worker joinの取消安全な消費とstatic outcome、slot max64。workerにServerShared/HubHandleをcaptureせずcycleを防ぐ。startupのslot/path/count検査はdomain/authの新規保存より前に行う。
- new panes/hub.rs: serialdomain mutation/slot lifecycle、typedworkspace候補、focus整合、create/save/delete/start/stop/input/resize/info。jobはSecret/operation/payload/oneshotを所有し、未着手失効を再検証。start/createのbegin後はcaller dropだけで破棄しない。
- new panes/owner.rs: per-pane handleと実PTY/LiveSession owner、control32とqueue外stopwatch、Owner query pending64KiB/1024とretry2s、同期150ms deadline/端末error/child終了/残出力drain。自然終了時もFinalPane{terminal,ExitInfo}をjoin出力で所有し、Hub slotがretireして保存画面を保持。get/startのchannel-close競合はjoin結果を取り込み同じslot状態へ収束。
- new panes/snapshot.rs: PaneInfo/ExitInfo/TextSnapshotのcurrent DTO、visible textのみのsemantic bool/modes/cursor/title、screen512KiB/JSON2MiB。nativeflagsや既存JS型をwireへ写さない。
- storage.rs: save_domain(expected,new)。currentnative typed readとexpected一致→shared async writerでatomic replace→settlement。失敗はstickyglobalfault、未知形式を救済しない。元のWriterGateのfail-fast競合を通常auth/domain並行で踏まないよう、StateFilesだけasync直列mutexへ置換。owned guardはblocking callbackへcaptureしcaller cancel後も開始IOの排他を保持、pool2は拡大しない。
- runtime/mod.rs: Shared.documentをHubのdynamiccurrent所有へ直接切替。Server::startのpreflight/ready、ManagerGuard/handleDropとHub start/stopを接続。
- http.rs/ws.rs: 既存auth/HostOrigin/TLS/budgetを共有して全REST操作、readonly HTTP/WS state_readをdynamic currentへ直接接続。input202はqueue受理、Full429は未受理。余分なcompat routeなし。
- transport.rs drain: 接続/WS guard→Hub acceptedqueue/PTY/lease-observer→authworker/IO→完了。global10s timeoutはunknownを非成功にする。

## started processとleaseの所有
blocking callbackがPty::spawnした直後、返却前にPty.exit_observer cloneとArc<StateFiles>を所有する独立observer futureを作ってspawnする。StartedはPtyとobserver JoinHandleを所有する。callbackの受取側がdropしてStartedが破棄されてもPty::Dropがstopを送り、observerはdetachして終了reportまでleaseを保持する。単にcallbackにfilesをcaptureするだけでは、spawn完了後の返却先cancelでchild回収より先にleaseが落ちるので不十分。

pane owner futureもspawn前にPty/stopguardをcaptureしcold abortでも停止要求する。Hubはowner joinとは独立のExitObserver/lease-observer joinを確認し、worker JoinErrorをchild回収済みと混同しない。observerのreportが不完全/失敗なら静的unknownとしてglobal停止を成功にしない。通常回収後のFinalPaneはterminal/statusだけを持ちfiles/FDを保持しない。

## シーケンス
create: validation/UUIDcandidate→blocking-start→startedPTY/leaseobserver→save(expected,new)→publicsnapshot/slot commit→201。失敗は子停止/observerをsettleしてfailed reply。delete:対象全paneに先stop→全owner/observerをjoin→candidate保存→公開除去。stopはpane設定を削除しない、startは同UUID/新runUUID。既存native保存はnot_running slotとして起動し明示start。

globalstop: Clients admission fence→Hubreceiver.close/accepted仕事settle→全slotへ先stop→全join/observer→Huboutcome→authShutdown/join→pool/lease。この順序はmanager cold/handleDropでもwatchで始動する。新規processの取込み・FD採用・旧state readerは存在しない。

## 設計判断 / 分割
正常公開APIを増やす目的のない未使用library facadeやdead_code抑制を避けるため、T1はHub/owner/saveとREST/currentconsumerの不可分結線を1taskとする。T2は追加実process/regression/production smoke/docs。約20file内、root直列。T1は重要taskcheck、T2はtest/docのためcrossへ。全体fresh finalと修正再review、外部committedsmoke、各task localcommit。

## tasksへの申し送り
T1でread-only旧参照を全解除し、leaseobserverをcallback返却前に所有。preflightはauth/domain初期化前。auth/IO/PTY既存核を変更せずproducer-consumerを同時更新。T2でactual HTTP/TLS/callerabort/queuedIO/coldowner/spawn/stop/FD/非上書きを実証、意味のあるbugはfix-only負対照。親T5はstream/sequence/再接続を残して次workへ。
