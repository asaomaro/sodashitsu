# 仕様: 拡張host controller

## 概要 / 設計方針
既存有限process/store/JSON部品をopt-in `controller` featureで結ぶ。直列管理operationはtry admission1件、stopとsnapshot更新は独立した同期fenceで失効する。critical sectionで最終認可と同期spawn/run登録を不可分にし、handler/IO中のstopはqueue待ちせず古いepochを無効化する。D1–D3を採用し、原典差の保守的な追加拒否を明示する。

## 対象範囲 / 依拠する既存の事実
research F1–F12/実装アンカーA1–A6、原典hashとoracle184行動ケース。controller/{mod,model,reconcile,runtime,pump,ports,actions}.rs、process内部同期spawn/StopHandle、controller tests/release fixtures/docsへ変更を限定する。既存store/quote/codecを複製しない。追加getrandom=0.4.3 optional（既存persist採用済み）でUUIDv4を作る。default std-onlyは不変。

## インターフェース / データ構造
- `Controller::new(Options, Arc<dyn Ports>) -> Result<Controller>`。Optionsは絶対home/state/sessionパス、base Environment/actual server URL、明示Node override等。Linuxのみ実行、他OSは明示Unsupported。同一sessionの単一controller/state writerは呼出側のsession lock取得後という前提。
- Controllerはclone可能handle。`start/reload/restart/set_enabled/approve/deny/revoke`はasync管理操作で、同時待機queueを持たずBusyを返す。key/root/id等は既存schema/上限で検証。`stop()`は同期失効してbounded完了待機を返し、`stop_now()`/最後の所有handleのDropも失効する。stoppedからstartする場合だけ新epochを開始する。進行中の古い管理操作はepoch不一致で終了し、新しい世代へ結果を適用しない。
- `snapshot()`/`log(key)`はbounded owned view（body/commandはDebug/logに出さない）。stateはdisabled/pending/denied/running/backoff/failed/exited/over_limit/waiting。DesiredはValidatedEntry/key/digest/root/scope/path/decision。Statusはfailures/retry時刻/last exit/logを持つ。時刻はSystemTime UTCとmonotonic Instantを分け、backoffはmonotonic、wire時刻はISO millisecondsへ固定変換する。
- `SessionSnapshot`はtyped workspaces/panesとそれぞれのwire metadata。publishで上限（workspace1024、pane8192、合計wire4MiB）と参照整合を検証し、超過/不整合は全scopeを閉じる失敗にして部分採用しない。これは原典未宣言の保守的上限。実体idはUUID、root/folderはLinux UTF8 path。private scope helperの原典oracleはsynthetic ws/pane labelを許す。
- `Ports`は提供methods/events/display featureとhandler（boxed Send future）、所有pane列挙/close/run cleanupを持つtrusted Rust adapter。生成payloadはbounded `NormalizedJson`等の証明付き型、service resultは欠落/JSON/BusinessErrorを区別。未実装methodはunsupported、body詳細はinternal errorへ隠す。ports広告は固定上限64methods/各64UTF16・8events/feature JSON64KiB、raw metadata/resultは既存JSON予算へ掛ける。
- `Authority`はkey/runId/epochのprivate共有capability。`is_current()`と`with_pane(pane_id, closure)`/`with_run(closure)`で直前検証し短い同期critical section内のmutationを保証する。closureは同期・nonreentrant・短時間、controller/Portsを再呼出ししない。async portはawait後にもguardを通す。public fieldsを偽造して権限を作れない。

## 直列操作 / 失効 / 実子所有
authority Coreのstd mutexはstopped/epoch/grants/controlled child handles/root対応/snapshotを所有し、desired/status/current runの台帳は別State mutexに置く。nestはState→Registryだけで、stopはRegistryを解放してからStateへ進む。await/一般Ports呼出しをlockへ含めない。最終sync spawnだけはRegistry内で行い、OSの起動syscall/guarded同期closure自体の停止時間は保証しない。Authority guardの同期closureだけは副作用と失効を直列化する。stopはmutex内でstopped=true/epoch増加/current run revoke/StopHandle.request_stop、外で所有資源closeを行う。worker cancellationも通知する。monitor完了は一致するrunIdだけ状態変更、古いexitは同じlastExitのcode/signal追記だけ。

実子の予約+running+closingは32。slotはprocess completion確認まで保持し、rapid restartで上限を越えない。最後のhandle Dropでもstopし、background maintenanceはWeak参照を持って所有を延命しない。同期fence取得/失効後、IO/portが止まらない場合stopのmanager待機は3秒で未完了を明示し、slot/worker/monitorは終了まで保持する。古いpidへsignalする責任は既存process group guardに任せる。

## 読込み / reconciliation / 起動
1. 同一IO pool2で各read2秒。共通storeのOutcome Finishedだけ採用し、Busy/timeout/cancel等は一時失敗。approval loadはどの不成功も空の承認へ。user/project ConfigLoadのproblemはそのfile0件、StateLoad::Failは全disabled。
2. snapshotのworkspace rootは2並列・全体5秒で解決。complete tableを一度に反映する。既存folder一致のrootを再利用、reloadはforce。未知は未登録、確定nullだけcache。snapshot publishで場所変更/削除の旧rootを即時削除する。
3. user/project（canonical root UTF16順で32まで）の設定を読み、state/approvalを読む。先にapproval失効を既存project runへ適用する。他readが一時失敗ならdesiredを維持/新規見送り/waiting、timeout retry5秒×3まで。承認のpruneは根が開かれていない/cwd下でない/根ENOENTかつ親存在を同じ有限readで確認した場合にapprovedだけ取り消し、denied保持。root不明workspaceがあればpruneしない。
4. 成功passでDesiredを設定順に構成。userはenabledかつnotdisabled、projectはさらにdigest承認。現runで不在/非eligible/digest違いは先にrevokeして停止。現runは優先維持。eligibleの非activeを順にstartOneへ。
5. 唯一のstartOneでepoch/desired/枠→設定再読+digest→project承認再読→disabled再読→未確定writeなしを確認。blocking launch準備はIO poolで行い、その完了後に**もう一度設定/approval/stateを確認**する。最終mutex内でepoch/run/desired/digest/枠/現在workspaceにrootが存在を再確認し、sync spawn→run registry登録を行う。外部ファイルは原典同様最後の読取り後に第三者が変更でき、同UID/rootの非協調書換を原子的に防ぐ保証ではない。
6. env/CWDはlaunch既存契約。legacy commandは/bin/sh -cでそのまま、Node/native明示起動は既存launchを利用し、manifest2登録解釈は親T5へ残す。commandのstrictUTF8変換失敗は起動拒否。run UUIDv4/tagを生成してhello→panesをRequired/coalescedで送る。

## 実行 / pump / service ports
実子ごとにstdout pumpとstderr/exit monitorの固定2tasks、既存transport自身の有限tasksを使う。全runでSharedInputを共有。stdout packetは処理完了まで保持し、JSON解析/handler/wire応答は別の共通OperationPool2で実行する。blocking worker内でruntime Handleによりboxed handler futureを駆動し、deadline/authority revokeをselectしてfutureを破棄する。poolがbusyなら元packetを保持して有限のwait/retry、runごと同時1packetだけ、停止時は破棄する。started同期処理は強制abortできずpool枠を終了まで保持する。

workerはRequestDecoder（runごと状態）→native params解釈→Ports handler→replyの完成lineを返す。business/serialization errorはbad-line加算せず、unexpected handler panicだけhandler_failed相当、20連続でbad_lines停止。worker期限/資源予算失敗は権限revokeし停止（追加拒否）。replyがidなしならNone。回復不能なRequired queue full/transport stallはnot_readingで停止。完成replyをenqueue前にauthority再確認する。

runごとにOutbox512/8MiB、transport512/8MiB。外部owned/panes送信はbounded mailbox（各run32件、全run共有8MiB、各行8MiB-LF、try admission）を通し、Required満杯は停止、droppableは既存Outboxへ集約する設計とし、mailbox満杯時もdrop数を有限counterへ計上する。panesは最新1個へcoalesceし古いsnapshotを列に溜めない。panes更新の待ち状態はdirty flagだけにし、同じ全snapshotをrunごとに複製しない。pumpはmax16項目/8msでyield、送信はtry_send受理後だけack、Fullは5ms再試行し最長30秒で停止。stderrはLogBuffer200×4096UTF16、monitorが独立してdrainし本文を診断へ出さない。終了済みlogは全体32件かつ8MiBまでのLRUで保持、超過は古いものから本文を除き、log取得時に捨てた行数へ加算する（追加の保守的保持制限）。Status一覧にlog本文を複製しない。

## scope / maintenance / owned events
Controllerが公開するsnapshotとroot対応をAuthorityの都度検証に使う。userは実在pane、projectはfolder token/canonical root一致。pane wireはscopeでfilterし、同JSONならext.panesを省略。public publish_snapshotは即時旧scope失効、maintenanceは100ms debounce（max500ms）でpanes更新、2秒ごとowned pane再点検、5秒ごとapproval signature確認/変化時reconcile、5秒timeout retryとbackoffの最短期限を扱う。単一maintenance taskはbusy時にflagを保持して次tickで実行し、operation queueへ溜めない。

owned_eventはtag/runIdを引きcurrent確認、scope内ならdroppable、scope外actionは送らずclose予約、closedならpane_closed維持/その他out_of_scopeへ変更。event callback内でPortsのcloseを再入呼出しせず有限フラグへ予約し、maintenanceで実行する。run全体失効時は所有資源cleanupを一度だけ実行する。

## 操作 / 保存 / エラー
screen権限はPortsのtrusted client-kind判定で確認。decideはpending/denied projectでdigest一致、staleはextension_stale。approve/deny/revoke/set_enabledは既存storeで保存し、Finished Okだけ成功。Pending/Unknown/Cancelled/TimedOutは成功と返さずaffected runを隔離停止し、is_writingが消えるまで起動を禁止、次reconcileで確定readを使う。Pending handle/monitorは単一のbounded slotで終了結果を追い、outcomeとeffect/cleanupを外へ報告する。書込みを始める前にそのslotを予約し、既に占有中ならBusyを返して新しい書込みを始めない。Finished確定時は即解放、Pending/取消/timeout時はworkerのsettlementと結果回収まで予約を維持する。追跡中はaffected runだけでなく全新規起動を見送り、停止後もslotを追跡する。disabled書込み成功時は他readを待たず先に対象停止。全体stopは進行中writeを取消し、commit済み側なら未確定として報告し後での起動を防ぐ。

backoffは原典oracleの100ケースに一致し、stable60秒/5failures/正常exitedを維持。manual restartはfailures reset、reloadはfailed/exited解除。stdout/stderr IO/ownership/manager failureはcrashed、failed spawnはspawn_failed、20不正行bad_lines、queue/stallはnot_reading、明示停止stopped。診断はkey/run/state/code/reason/countだけ。

## 受け入れ基準との対応
- AC1: 実file/承認/disabledの各再確認と変更race、唯一syncspawnの独立taskcheck、初回/再起動/上限。
- AC2: read/launch/handlerの同期gate付きstop競合、epoch/restart/late exit、最後handle Drop、実子終了/closing32/worker2とqueue上限。
- AC3: oracle exit100/gate28/retry20、実stderr/queue/rate、paused time backoff/failed/stable/transient/approval failclosed、宣言した追加拒否を検証。
- AC4: oracle scope36、snapshot場所変更/削除/同root、hello→panes/owned event/cleanup、実Node/native release smoke。ports未移植serviceの範囲をdocsへ。
- AC5: screen拒否/stale/approval/deny/revoke/enabledのstore結線とpending保存の隔離/確定後再確認。
- AC6: default/allfeature fmt/clippy/tests/release、全外部smoke、必要taskchecks/cross/final review、local履歴保存と次work継続。

## 複雑度 / 未確定事項
責務はauthority/state、有限read/reconcile、process/pump、service portsを跨ぐためarchitecture工程を挟む。製品変更は約25ファイルを目安に小タスクcommitで進める。service本体とmanifest2は別workへ留め、controllerを口実に範囲拡大しない。
