# 仕様: 画面からの拡張管理

## 概要 / 設計方針
既存native画面WSのsession-bound ConnectionGrantを永続変更のactorにし、既存controllerのscreen/write trackerへ接続する。画面は最小のnative modalに一覧/詳細/log/確認をまとめる。操作IDを画面が生成して保持し、受理済み処理は再送せず結果だけ照会する。D2–D4の通り偽の画面/sessionや全通信の上限引上げを使わない。

## 対象範囲
controller/runtime.rs（atomic metadata/candidate）/actions.rs（trackerの完了時刻）、server runtime/{lifecycle,extensions,http}.rsと管理/journal submodule、web/{client,extensions}.tsとExtensionManager.vue/App.vue/style、Rust/Vue/browser試験とfixture、smoke/docs。20前後のproduct filesを想定し、30を超える見通しならtasksで分割する。設定編集/配布/業務サービスは追加しない。

## 依拠する既存の事実
research F1–F10の各シンボルに依拠する。特にConnectionGrant::check、Controller::{set_enabled,decide,revoke,pending_write}、WriteTicket/WriteProgress、Hostのqueue/stop/lease、Client::{http,fence}、App native dialogのrevision保護を使う。UI規範はresearchの[APG](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/)と[HTML dialog](https://html.spec.whatwg.org/multipage/interactive-elements.html#the-dialog-element)の一次確認。以下は新規に定義する仕様である。

## backendインターフェース / データ
- Clientsにlive native画面接続の照会、ConnectionGrantに自身のUUID accessorを追加。Ports adapterはNoServicesのfeatures/handleを委譲し、is_screenではcanonical UUIDと実Clients entryのRunning/未cancelを検査する。拡張のNDJSONへ管理methodを広告しない。HTTPで得たgrantをqueueへ渡し、dequeueで同session/AuthService/leaseを再検査してから、そのgrantのIDでcore actionを呼ぶ。完全なuser資格情報や同一OS userをhumanとして識別する仕組みではない。
- Controllerの一つのstate lockからmetadata/candidateを得る。Viewへid/scope/configured_enabled/disabled_by_user/group_writableを加える。root全文/entryは候補1件だけで返し、一覧へ全entry/rootを繰返し含めない。既存registrationsとsnapshotを別取得してjoinしない。
- GET `/api/v1/extensions`は従来のready/problem/extensions/problemsに上記metadataを追加。各rowはkey/id/scope/configured_enabled/disabled_by_user/group_writable/decision/state/failures/run_id/digest/last_exit。
- POST `/api/v1/extensions/candidate` JSON `{key}` → `{key,digest,scope,root,entry,decision,disabled_by_user,group_writable}`。entryは全current Entry.to_value、rootはuserでnull。bodyは通常8KiB以内、unknown/duplicate fields拒否。読取なのでsnapshot publish/設定reloadを誘発しない。
- POST `/api/v1/extensions/change` JSON `{operation_id,key,digest,change}`、Soda-Connection-Id header必須。operation_idは新規canonical nonnil UUID、digestは小文字hex64桁。changeはtag kindがenabled（enabled bool必須）、approve、deny、revokeの4形。root/id/entryはbodyから受けず、current candidateから取得する。未知field/tagは拒否。
- Changeのdequeueではgrant、現在key/digest一致を検査し、enabledはcore set_enabled、approve/denyはcore decide、revokeはcurrent projectのroot/idからcore revokeへ渡す。userへのproject判断、不一致digest、対象消滅を拒否する。永続判断のscope/root/digestを使い、enabledをproject承認の代わりにしない。
- 現在登録自身configured_enabled=falseの場合、disabled stateを解除しても起動しない。UIに理由を表示し有効化actionを無効にする。projectのDisabled/Pending/Deniedとuser disabledを区別し、coreが承認可能なPending/Deniedだけapprove/denyを提示する。projectの保存済み判断の取り消しはrevoke（既存decisionがなければ変更なし）。

## 受理 / 結果journal
- Hostの8件queueを維持。Changeはqueue slotとjournal枠を同期確保してからqueued recordとjobを送る。recordはoperation_id、ownerのsession verifier（secretは保存しない）、key/digest/change、admitted時刻、core ticket（開始後）と結果を保持する。caller取消でもqueued record/job/core trackerを捨てない。
- journal最大32件（queued/runningを含む）。受理前に古いterminalを除去し、満杯なら429で未受理。保持中の同operation_idは409で処理せず、再実行しない。この重複拒否保証はrecord保持期間内だけであり、期限/evict/server再起動を越える永久保証ではない。画面は新しい明示intentごとに新規UUIDを作り、古い不明IDを再送・再利用しない。進行中recordはevictせず、terminalはcore実完了または拒否確定から5分で失効、容量時は古いterminalからevictする。
- actorはdequeueの認証/grant/key/digest失敗もrecordへrejectedとして記録する。core write前Busy等はrejected/code/effect=none。core ticketを得たらそのWriteProgressを直接観測する。既存core trackerへ最終結果をpublishする直前のcompleted_at（単調Instant）を追加し、ticket cloneから参照できるようにする。trackerがsettlementの実完了後にだけ時刻を設定するため、journalは追加observer taskなしで確定観測後の保持期間を判定できる。最大active writeは既存coreの1件、queuedは8件まで。
- Changeの応答は200でOperationRecord（受理後のrejectionもrecordに含む）、未受理の形/認証/Host-Origin/接続/容量/duplicateは400/401/403/429/409等の通常拒否。dequeue時失効は401/503等の拒否とともにrecordにも残す。HTTP待機は現在10秒で、timeoutは取消成立と扱わない。
- POST `/api/v1/extensions/operation` JSON `{operation_id}`は同sessionの認証でrecordだけを読む。別session・未知・期限/evictは404。WS再接続後も同sessionなら照会できる。server再起動でjournalは消え、404は未実行/失敗の証拠ではない。現在一覧/保存済み状態を確認する。UIはUUIDを再利用せず、古い不明操作を再送しない。
- OperationRecordは`operation_id/write_id/key/digest/change/status/changed/error/effect/cleanup_incomplete`。write_idはqueued/rejected時null、core ticket取得後UUID。呼出し直前のrunningや異常時uncertainでも未取得ならnull。statusはqueued/running/uncertain/succeeded/failed/rejected/cancelled/timed_out。changedは成功時bool、それ以外null。errorは固定codeかnull。effectはnone/unknown/replaced、queued/rejectedはeffect=none、running/uncertainの未確定はunknownと表示する。
- WriteProgress::Finished(Ok)だけがsucceeded。StoreErrorの固定分類とPersistence.errorのeffect/cleanupを保持する。Cancelled/TimedOutはSettlementを反映する。effect=unknownやcleanup失敗を成功/取消済みと表示せず、replaced後の失敗も部分完了として状態再確認を促す。結果照会はwrite/再読込を起こさない。
- core呼出し前にStartingを記録し、異常guardはQueuedをclosed rejection、Startingをeffect unknownのuncertainにする。shutdownは未着手queued recordをclosed rejectionにし、core stopの取消/失効intentと既存drain/leaseを維持する。UI closeやjournalの照会/evictがcore trackerの所有を奪わない。新規の無制限task/queue/historyを作らない。

## frontendインターフェース / 上限
- 新規extensions.tsはCatalog/Candidate/Change/OperationRecord/Logの型・strict envelope/値/上限検証を持つ。entryは現在のbounded JSON objectを全て表示し、exec/args/cwd/allow等を省略しない。candidateのkey/digest/scope/rootを確認対象として固定する。
- Clientにcatalog/candidate/log/operation読取とchange送信、既存reload/restartの画面用methodを追加する。実connection/epochからheaderを作り、再接続後に古い変更を再送しない。operation_idはcomponentの保持する新規UUID。reply時epochが変わったらoutcome_unknownにし、既知IDのreadだけで復旧する。
- httpの既定64KiBは既存呼出で維持。管理一覧/logは各2MiB、候補128KiB、操作record16KiB。POSTの読取（log/candidate/operation）は明示read-onlyとしてネットワーク取消をunavailable扱いにする。readはAbortController/Promiseで中断可、mutationはUI closeで中断しない。strict UTF8/JSONと実read byte上限を維持する。
- 監視は開いている管理画面だけ、単一の直列refresh loopで前の読取完了から2秒後に次を開始。read同時数1、閉じたらtimer/readを取消し、full entryは選択変更/明示更新時だけ取得。選択logだけ読む。操作中の結果照会は同じloopへ統合し、mutationを自動再送しない。read errorでterminal入力のconnectionを勝手に破壊しない。

## UI / 相互作用
- Appの「拡張」buttonから専用ExtensionManagerをshowModal。既存workspace dialogとは同時に開かず、管理open中もPaneView blocked/PaneLayout disabledを通して背面入力を防ぐ。headerは390pxでも操作可能なwrap/spacingにする。
- 一覧→詳細/log→確認の段階表示を同じdialog内で行う。native button/list/tableを使い、独自のgrid keyboardを作らない。開いたらタイトル/先頭説明へfocus、確認では非破壊の「戻る/取り消す」を初期focusにする。dialog自体にtabindexを付けない。長いroot/JSON/logは内部のkeyboardでscroll可能な領域へ折り返し表示する。
- 全登録JSON、scope/root/key/digest、allowと有効状態、明示操作の影響を確認してから確定する。conflicting/changed候補は確認を破棄して再確認を要求し、同じrequestを自動再送しない。再起動/再読込も対象と結果不明を明示する。
- Escape/閉じるは未送信確認を破棄し、送信済みは続行中/結果不明のまま記録する。componentを閉じても送信promise/operation_idは保持し、再開時にreadで確認する。ログアウト時はprivate表示を消す。
- focusはopener、詳細から戻る際の同じ登録buttonへ戻す。詳細/確認から戻る際の対象消滅は表示中の管理タイトル等へ。dialog全体を閉じる際は元のApp入口、消滅時は表示中のAppの別入口へ。logout時はlogin画面のfocusを妨げない。late async応答はopen generation/selected key/focus intentを確認し、新しいfocusを奪わない。queued closeイベントは現在open状態を検査して再openを消さない。Tab/Shift+Tab/Enter/Space/Escapeが背面PTYへ漏れない。

## 異常系 / ドメイン制約
AGENTS.mdのcurrent専用、UUID、accepted IO/失効所有、実state/参照repo不変更を守る。不正current保存を修復上書きしない。group writable等の警告はcandidateに表示し、登録の対象外権限を追加しない。server/Runtime強制終了はgraceful保証外。正式性能/全OS/全UIは後続。

## 受け入れ基準との対応
- AC1: 隔離Rust/Node登録を入力にmetadata/current candidateを取得し、実browserの一覧・詳細DOMで全内容/rootを確認。
- AC2: 大きいfixture logと更新/closeを入力に読取上限・停止・設定非再読込・run不変を検証。
- AC3: UIの確認済みenabled changeを入力にStateStore/current restart、project pendingを検証。
- AC4: full candidateのroot/key/digestとstale/別root fixtureを入力にapprove/denyと拒否を検証。
- AC5: 承認済み2root/別runとrevokeを入力に対象失効/reap・通常restart後の判断を検証。
- AC6: UIのreload/restart、busy/late response/対象消滅を入力に対象結果と非再送をブラウザ送信側で検証。
- AC7: session/live grant/閉鎖/別session/架空ID、不正Host/Origin/body/shapeを入力にHTTPとdequeueで拒否。NDJSONでは管理method unsupported。
- AC8: known operation_idで保留IO/caller取消/closed connection/shutdown/失敗/重複/evictを入力にjournal/core ticket/lease/result分類を検証。
- AC9: 全scoped tests、root静的検証、実browser DOM/focus/screenshot、committed外部smoke、fresh finalを証跡として通す。
- AC-I1: 拡張入口→一覧/詳細/log/確認→Escape/閉じるの実操作を入力にopen/closeと未確定破棄を検証。
- AC-I2: 明示確認/取消/送信後closeを入力に保存有無とaccepted結果を検証。
- AC-I3: キーボードだけの遷移を入力に全管理actionを実browserで検証。
- AC-I4: opener/対象削除/late reply/再openを入力に実document.activeElementを検証。
- AC-I5: 表示中のkeys/wheelと390pxを入力にbrowser送信frame非漏洩・geometryと既存workspace flowを検証。
