# 調査: server workspace/PTY

## 調査の問い
dynamic domain/保存とaccepted操作、blocking spawn所有、LiveSession/PTY問い合わせ/期限/終了、HTTP/WS consumer、有限snapshotと資源。

## 判明した事実 / root actual source確認
- F1: runtime/mod.rs Shared.documentはArc<SessionDocument>固定、http.rs stateとws.rs StateReadが直接参照。変更後は全consumerをdynamic ownerへ同時接続する必要がある。現HTTPはbody8KiB/handler10s/header16KiB/5s/connection20s、WS1KiB要求/4MiB+8KiB write/20queries秒/32clients。TLS64TCP/8handshakeとHost-Origin/Secureは前leafで実証済み、変更不要。
- F2: domain/model.rs Snapshot/Workspace::single/Tab/Pane/Layout/FocusはUUIDの現行型。Pane.shell/cwdはString、shell argvは無い。SessionDocument::newは参照/重複/深さ/4MiBを検証、into_snapshot/cloneで通常mutation候補を作れる。schema_version1/current形式だけで今回を実現でき、旧readerやschema救済は不要。現在の型を使いshellをabsolute program pathとして扱い、argv/agent設定は親後続。
- F3: runtime/storage.rs StateFiles::workはpool2/WriterGate/5s/closure-heldlease/Outcome settlement/stickyglobalfault。auth saveはcurrent保存のtyped再読取り→atomic replace、initialize_domainはmissingだけ作成する。通常domain saveは未実装。writerはauth/domainで共有して同一poolの競合を有限化できる。new save_domainはexpectedcurrentのtyped再検証→replaceで非上書き境界を維持する。fsync耐久性保証なし。
- F4: auth/state.rs workerはaccepted requestをcaller drop後も所有し、wait_stoppedでjoinする。runtime/lifecycle.rs ClientsのStatus/Notify/watchはglobalstopとWS失効を所有。ClientLeaseはcurrent Secretを保持して同期verify、revocationcallbackはauth lock解放後にclients lockを取得する。新操作queueのgrant確認/停止admission/accepted仕事の順序を明示する必要がある。logoutは接続を失効させるがworkspace所有PTYを自動削除する操作ではない。
- F5: pty/linux/mod.rs Pty::spawnは同期OS spawn→Tokio async IO/supervisor生成。try_write成功はqueue受理でありchildが読んだ証明ではない。Fullは未受理、queueは既定32x8192bytes。readはcaller cancel-safe channel recv、stopはqueue外watch、ExitObserver::waitはclone可能かつcancel-safe。stop後もread/drainとtypedreportを観測してからruntimeを終了する。FD/IO/child所有の核は変更不要。
- F6: rootが隔離 /tmp/soda-native-server-pty-probe-2xlgepnk でspawn_blocking→Pty::spawn→Send result→actual read/exitを確認。blocking callback内でもTokio contextが有効で正常TTY handle/supervisorを構築し、owned /bin/sh printfの出力とcomplete reportを取得できた。manifest/lock/source/rawをresearchへ保持。product source/lock未変更、realstate/稼働process不変更。
- F7: terminal/live.rs LiveSessionはrawchunk<=64KiB/journal無し/nativekernel有限、defaultchunk8192/geometry132x43/history5000/cells2M。queryqueue64KiB/1024とPoisoned、cellcombining64、同期buffer2MiB/150ms、ownerがnext_deadline/flush_expiredを駆動する。Replicaはqueryを返さない。view.rs projectionはvisiblecopy8MiB、native Color/Attributes/CellDataはSerialize未実装、nativeflagsはwireとして使わないと明記してある。製品snapshotには既知field/semantic enumのDTOが必要。
- F8: queryをtake_responsesした後はcallerがbytes所有。Pty Fullの間に新しい出力がqueryを生成する場合、持ち出したpending返信とfreshqueueの合計にも64KiB/1024上限が必要。Fullで破棄せず、retry/deadline/停止失敗を明示する。ユーザーinputはHTTP202等でqueue受理とchild読取りを区別できる。
- F9: accepted spawn/IOにcaller cancellationを伝えてhandleを放棄しない。開始spawn callbackには有限permitとStateFiles leaseをcaptureし、result/子を受取・停止/観測まで所有する。pane workerがpanic/cold abortしてもJoinErrorだけでchild回収済みとみなさず、独立ExitObserver/PTY stop guardの所有を設計する必要がある。global managerのDRAIN_TIMEOUT10sはunknown停止を成功扱いしない既存境界。

- F10: persist/operation.rs WriterGate::startは待機せずWriteBusyを返す。現在StateFiles::workはその全errorをglobalfaultにしている。独立auth/domain writerを並列結線すると通常の競合でfaultになるため、runtime StateFiles内部のgateをasync直列待合せに置換し、owned mutex guardをblocking jobへcaptureしてcancel後も排他を保持する必要がある。pool2は拡大しない。

## 実装アンカー
A1 runtime/mod.rs Shared/Server::start/ServerHandle/ManagerGuard、transport.rs run drain、http.rs router/authenticated/state、ws.rs StateRead。A2 domain/model.rs Workspace::single/Pane/FocusとSessionDocument::{new,snapshot,into_snapshot,to_json}。A3 runtime/storage.rs StateFiles::work/read/replace/initialize_domain、new save_domain。A4 new runtime/panes/{mod,owner,snapshot}.rs（具体名はdesign）、auth/lifecycleの正常認証/stop API。A5 pty/linux/mod.rs SpawnSpec/input/read/resize/observerとterminal/live.rs methods、view.rs Projection/Color/Attributes/CellData。A6 new server/tests/panes.rs、existing runtime/tls/CLI/accepted-save tests、scripts/smoke_server*.pyとnew live-server smoke、docs/server-runtime/pty/core/README/親T5。

## 実現性 / リスク / 実装時の注意
rootが内部sourceとactualblocking-start probeを確認、新外部library不要。serverへ既存workspace pty/terminalを直接依存追加しcurrent APIで接続可能。shell/cwdはruntime絶対パスで拒否、引数のshell解釈/Node設定fallbackなし。PTY spawnはexecutor上で同期blockingしない。持続PTY/command queue/IO/開始syscall/snapshotはそれぞれ有限にする。UUID/config保存は通常機能、既存process引継ぎと混同しない。full feature/正式性能/OSを未確認のまま合格にしない。

## designへの申し送り
一つのdomain操作ownerとpaneごとのPTY ownerを用意し、HTTP callerの寿命から独立したbounded command intentを所有。mutable documentのreadonly snapshotも同じownerから公開しHTTP/WSを更新。作成はprepareUUID/validate→新規PTYを所有→current保存成功→public commit、失敗なら子停止を観測し成功にしない。stop/delete/保存/失効/cold worker/shutdownの結果をtypedで区別。新規stateはempty、保存済paneはconfigured/not-runningとして復元し明示startで新規子を起こす。WS配信/sequenceは直後slice、ここは認証済みHTTPで実利用可能な操作を優先。
