# 仕様: 拡張所有の表示サービス

## 概要 / 設計方針
純粋な有限display model、実scope/画面権限を結ぶserver broker、必要時だけ作る隔離frame rendererへ分ける。本文はArcで共有し、通常の状態配信にはmetadataだけを載せる。拡張の操作は現在runのAuthority、画面の操作/本文読取は実ConnectionGrantへ結ぶ。公開frameは固定空pageで、作者の本文を直接公開HTMLとして返さない。

現在domainの保存後publicationをRegistryへ同期してから共有documentを更新し、古いHost watchがscopeを戻す経路を除く。参照は弱いControllerLinkを使いcycleを作らない。基本panel右/band上と折りたたみを実装し、高度な配置は広告しない。

## 対象範囲
新`crates/display`の純粋model/strict DTO/limits、host controllerの弱いlinkと同期guard/owned event契約、server display broker/現在設定IO・journal/HTTP/WS/固定asset、Vue client/基本面/設定dialog/isolated frame、SDK表示例・scoped/結合/browser/smoke/docs。概算36〜44files以上になる可能性があり、architecture/tasksでproducer→server→Vueの単層subtaskへ切る。CLI/pane.sock/TUI・高度配置・artifact/app/task/desktop routingは後続へ残す。

## 依拠する既存の事実
- research F1〜F4、`controller/{ports.rs,model.rs,runtime.rs,pump.rs}`: NoServices、同期Authority、bounded mailbox/実送信時scope検査とcleanupがある。弱いlink/新serviceは未提供。
- F5、`runtime/panes/hub.rs::State::publish`と`runtime/extensions.rs::run`: 現在documentのownerと非同期scope sourceが別。同期publicationは新規実装する。
- F6〜F8、`runtime/{http.rs,lifecycle.rs,ws.rs,storage.rs,transport.rs}`: actual grant、query拒否、既定8KiB、PTY逆圧、server lease/pool2/回収を維持する。
- F9/F10、`runtime/assets.rs`と`web/src/{client.ts,App.vue,components/PaneView.vue}`: public pathは固定、PTY widget/focus/現在dialogの所有がある。
- F11/F12とresearchの一次URL/実probe: 機能調査と隔離/Disclosure/Dialogの規範。旧format/quirk/移行を再現する根拠ではない。

## インターフェース / データ構造
### 純粋core
`sodashitsu-display`はfilesystem/transport/extension Hostへ依存しない。標準UUID/serde/native JSONを使い、本文はprivateな`Arc<str>`に一度取り込む。Debugは本文/題/操作dataを出さない。Commandのparse/finishでstrict形状・duplicate key・UTF8・深さ/node/byteを検査し、検査済み型を外から無検査で作れないようにする。

- Display: `id:UUID,pane_id:UUID,name,owner,kind,format,title,size,version:UUID,expires_at_ms?`。ownerはtrusted serverが実RunIdから作るopaque UUIDと利用者表示用extension_id/scope。root/資格情報は内容へ混ぜない。
- kindはpanel/band、formatはtext/markdown/html/script-htmlだけ。nameはASCII英数字/underscore/hyphen1〜32、titleはcontrol/bidi制御を拒否し80 scalar以内。panel size160〜800/default320、band24〜96/default32。TTLは省略で無し、指定は1000〜86400000ms。基本配置はpanel右/band上。collapseは画面側の状態で、作者の初期collapsedを使える。
- 新setはUUIDを生成。同じowner/pane/nameのsetはidを保ちversionを新UUIDへ替える。close後の新setは新id。別owner同名は拒否する。失敗は旧面/予算を変更しない。本文のbyte数はUTF8、fieldの数え方は明記し旧JS文字quirkを入れない。
- Modelはset/list/close/send準備/dismiss/expire/close_owner/close_missing_panes/policy_offを持つ。時刻とUUID生成は明示入力または検査済みgeneratorを使い、単独試験で実時間待ちを不要にする。timestampは現在UTC、TTLの経過判定はmonotonic clockを使う。
- 上限: 本文2MiB/面、64面/32MiB全体、paneごとpanel4/band2、runごと16面/8MiB。setはrunごと10件/s burst10、byte2MiB/s burst8MiB。send64KiB（JSON全体）/20件/s burst20、action8KiB/20件/s burst20、action名ASCII英数字`_.:-`1〜64・dataは最大64組のstring→string（key1〜64 scalar）。sendのJSONは深さ8/node4096で全encoded64KiB以内。空/未知format/未知field/不正UUID/数値は拒否する。
- rate bucketのkeyは現在owner/connection等の既存有限集合だけ。runのset/send rateは最後の面を閉じてもrun停止まで保持し、close→setで上限をresetできない。action rateはWS leaseの寿命まで保持し、viewの再登録でresetしない。ownerは実Authorityの生存を確認して登録する最大32枠で、stoppedで回収する。任意nameや未知idの失敗でkeyを増やさない。overflow/期限加算失敗は拒否し再利用/巻戻りしない。

### 現在の拡張API
paramsは現在のextension wireとしてcamelCaseを直接定義する。REST/metadataはsnake_case。alias/fallbackは置かない。

|method|入力|成功|
|---|---|---|
|display.set|`{paneId,name,kind,format,content,title?,size?,ttlMs?,collapsed?}`|`{display,renderers,epoch}`|
|display.list|`{paneId}`|`{displays}`（自分のactive面だけ）|
|display.close|`{paneId,name}`または`{paneId,all:true}`|`{closed:[name...]}`（自分の面だけ）|
|display.features|`{}`またはparams省略|現在のdisplay機能/上限/renderer数/epoch/scriptEnabled|
|display.send|`{paneId,name,data}`|`{queued:N}`（現在versionのscript frame宛queueへ入った数。JS実行済みの証明ではない）|

CRUD/featuresは全run、sendは登録allowのscript-htmlがあるrunだけをmethodsへ載せる。登録allowはrunの固定条件で、server設定の変更ではmethods表を替えない。script format能力はallowで絞り、現在実行可否をscriptEnabledで示す。set/sendは現在server policyも検査する。ext.featuresは現在値を返す。未実装layout/float/artifact/task/desktopを広告しない。NoServicesを単独で使う場合は今までどおりservice無し。

出来事はdisplay.action/display.closedを使い、paneId/nameに`displayId/version`を追加して厳密UUIDを必須にする。actionはoperationId/action/data?/at、closedはreason/atを持つ。hostのOwnedEventとout-of-scope再構成もこの現在shapeへ直接更新し、既存試験を合わせる。旧shapeのreaderを残さない。actionは受理時のid/versionを保持し、新版の操作へ書き換えない。scope/失効と、後述のcurrent action guardをtransport受付直前まで検査し、古くなったqueued actionを捨てる。閉鎖はpayloadなしmetadataだけ。

### controllerとdomainの同期fence
- 新`ControllerLink`はWeak<Shared>だけを保持し、`publish_snapshot`と`owned_event`を提供する。upgrade不可/停止なら拒否する。Controller自身の同名処理と同じ実装を使い、Portsへstrong Controllerを渡さない。
- Hubはbootstrap時に一度だけtrusted publicationを結び、外部listener開始前に実bindingを確認する。domain保存完了→同期Registry publication→共有document write→watch配信の順とする。publication失敗はclients fault、保存済みかもしれない結果を未実行と偽らない。Hubのstandalone fixtureは直接source ownerを用意する。
- Hostは初期documentからsnapshotを作るが、以後は別taskのwatch/管理readからscopeを再公開しない。現在のsourceはHub publicationだけ。Host単独試験もsource ownerから明示publishする現在契約へ更新する。
- 新Authority接点はpaneと期待Workspace binding（id/cwd/project_dir）/optional allowを同じRegistry lockで照合する。brokerは先にHub.currentをcloneして期待bindingを作り、Registry guard→Hubの`with_current(expected Arc)` read guard→broker/model lockで副作用を行う。Arcが替わっていれば拒否する。domain側はRegistryを更新してからdocument writeを取り、Registry guardとdocument writeを同時保持しない。guard中にawait/通知callback/IOを置かない。
- 通知はguardを抜けてからwatch/mailboxへ渡す。古いaction/閉鎖のrun fenceは既存pumpで実送信時にも検査する。pane変更直後にHost taskが止まっていてもRegistryは現在で、古いwatchが巻き戻せないことを試験する。
- Portsへobject-safeな同期`send_owned_action(context,target,send_closure)`を追加する。既定はstale拒否。targetは検査済みpane/displayId/version。pumpはRegistry guard内で呼び、brokerは現在document read→model lockを取りowner/version/policyを検査し、同じlock内でtransportのtry_send_line closureを最大一回だけ呼ぶ。戻り値はaccepted/full/stale/closedで、staleはaction破棄（run停止ではない）。close通知にはこのaction専用guardを掛けない。これによりpolicy解除/版更新と最後のtransport受付を直列化する。transportへ既に受け付けたbytesは過去の配送であり、子の実読取前でも遡及消去は保証しない（`process::try_send_line`の現在契約）。

### server brokerと実画面API
Brokerはcoreと現在run context/弱いlink、policy、renderer集合、有限send queueを所有する。Core側へauth/任意pathを渡さない。Portsは実Authorityを使い、stoppedはそのrunの面を回収、owned_panes/close_ownedは既存scope回収へ接続する。Hub変更でも現在paneをsweepし、API/本文/配信の各時点でscopeを確認する。

WSへ次の現在view契約を追加する。view登録はidempotentな資源管理で、author action/設定変更のjournalとは分ける。

- `display_subscribe`は現在connectionのpane UUID集合（最大64）と実装済みrenderer能力を登録/置換し、毎回新subscription UUIDを返す。空集合は解除。旧subscriptionのframe/queue/ACKを無効化する。connection終了でも回収する。
- `display_frame`は`{subscription,pane_id,id,version,state:ready|closed}`。実current pane/owner/version/policy/登録能力を検査し、connectionごと最大64のprepared frameを保持する。readyは本文取得とblank frameのchannel準備後、作者本文を渡す前に登録する。意味は配送準備済みでありDOM描画/作者JS実行済みではない。成功ACK後に一度だけrenderをportへ渡し、以後sendを同portへ渡す。
- collapse/unmountは該当versionだけをclosed登録し、port/body観測を回収する。新setのversion変更・core close・scope逸脱・policy off・pane集合変更はserver自身もready登録と未配送sendを破棄する。古いclosed/ACKは新version/新subscriptionを変更しない。ready登録前とcollapsed中はsend対象にならない。
- set/featuresの`renderers`はpane範囲内のcapableな生存subscription数で、frameの存在/描画成功数ではない。sendの`queued:N`だけが現在prepared frameを持つrecipient queueへの受付数を表す。同じpane内の複数面はid/versionで個別に扱う。
- metadataはwatchで最新へまとめ、`displays_changed`としてvisible集合の有限snapshot（128KiB以内）だけを送る。本文やaction dataを通常stateへ載せない。script宛dataはconnectionごとのqueue最大16件/256KiB（activeを含む）、満杯はそのrecipientを数えない。各envelopeはsubscription/id/versionへ固定し、現在policy/ownerが外れたものを配送しない。
- metadataとsendを合わせてconnectionごとin-flight一つにする。各messageにUUIDを付け、`display_ack {subscription,message_id}`が一致した後だけ次へ進む。metadataは未送信の最新一つだけを保ち、sendと交互に公平化する。親は検証・metadata反映またはportへのデータ引渡し後にACKし、本文HTTPや作者JSの実行完了を待たない。3秒の未ACKは既存PTYと同じWS1013終了/全view回収とし、無制限なbrowser受信queueを作らない。PTYの既存global ACK/選択/期限は変更しない。
- send envelopeは現在の`data_json`文字列にcoreの正確なJSON（64KiB以内）を入れる。外側のJSON escaping/metadataもqueue byte budgetへ計上し、送信message自体は256KiB以内。これによりPTY/metadata用の既存JS safe-integer検査を緩めない。frameだけが標準JSON.parseのreviver sourceを使い、安全整数を超える整数lexemeをBigIntへ復元する（floatはNumber）。source未対応ならscript rendererをunsupportedとしてreadyにせず、精度を黙って落とすfallbackは置かない。

HTTPは`/api/v1/displays/{content,action,dismiss,report,operation}`と`/api/v1/display-settings/{read,change,operation}`をPOSTで追加する。既定8KiBを維持し、actionの実data上限8KiBを含むenvelopeだけは16KiBへ限定する。大きいbodyを読む前に実ConnectionGrantを検査する。content/read/operationは副作用を起こさない。画面はsession cookie＋Soda-Connection-Idを使い、拡張へ渡さない。

- content: `{pane_id,id,version}`。正しいcurrent rendererだけへraw UTF8を返す（JSON/Base64にしない）。最大2MiB、Content-Type text/plain、no-store/nosniff、id/version/byte長を固定headerで返す。全体4/connection2の読取permitをbody実消費/Dropまで保持し、chunkごとにgrant/owner/pane/version/policyを再検査する。古いsnapshotの無制限保持や遅いHTTP読取を許さない。
- action: `{operation_id,pane_id,id,version,action,data?}`。実screen/current prepared frameの操作だけをowned mailboxへ一度enqueueする。満杯はbusyでeffect none。effect enqueuedは子の処理済みを意味せず、後の版/許可/scope変更で配送前破棄される場合がある。dismiss/reportもcaller-known operation_idと同じtargetを持つ。report reasonはnavigated/unresponsive/focus_steal/render_failedだけ。render_failedは当該current面を閉じ、次の明示setで回復できる。任意文字列/本文は受けない。
- 操作journalは最大32/終端5分、pendingはevictしない。IDはsessionと完全intentへ結び、重複IDで別intentや再実行をしない。状態queued/running/succeeded/rejected/uncertain、effect none/applied/enqueued/unknown、cleanup_incomplete、固定errorを返す。body/題/dataをDebugへ出さない。失われた結果はIDだけで観測し、期限/not_foundは未実行の証明にしない。
- mutation admission後はworker/同期ownerが結果/回収まで所有する。callerのabortは観測停止であり、成功した取消へ丸めない。sync action/closeはguard内で完了、設定IOは下記ownerへ渡す。queue8、journal/worker/IO admissionは順序を固定し、未受付をacceptedと表示しない。

## 現在設定と許可解除
`preferences.json`にstrict `{schema_version:1,version:UUID,script_html_enabled:bool}`を保存する。missingはfalseで一つのin-memory versionを生成し、readだけではfileを作らない。unknown/invalid/unsafe fileは起動を拒否し修復しない。これはnativeの現在設定で旧形式readerではない。

settings readは現在version/valueを返す。changeは`{operation_id,version,script_html_enabled}`と実grantが必要。単独owned writerが現在versionとdiskの現在typed値/targetを照合し、同Contextのstable read/PreparedWrite/commit直前grant・source検査を通す。競合は上書きせず拒否。no-opも現在sourceを検査しbytes/modeを保つ。server lease/shared pool2を保持し、IO完了後にだけ新version/policyを公開する。public effect/cleanupを失う既存storage::replaceの成功/失敗だけのwrapperはそのまま流用しない。

commit後のmemory反映とjournalはcallerが閉じても所有し、期限後commitは実effectを報告する。falseの公開と同じbroker lockで全script面/queued send/renderer操作を無効化・回収し、guardを抜けて通知する。frameが既に保持したbytesは遡って消せないが、以後の取得/送信/操作は拒否する。設定IO/cleanupが未完了なら終了ownerがleaseを保持し、正常終了を偽らない。

## 隔離frameとVue
### 固定page/依存
主画面CSPへ必要なframe-src selfだけを追加する。static/script frameは固定公開pathと専用CSP/headerを持ち、本文/資格情報を公開pageへ埋めない。合い札はqueryでなくfragmentのランダム値。frame-ancestors self、nosniff/no-store/no-referrerとCSP sandboxをHTTPでも付け、直接開いても権限が増えない。

- static: sandbox allow-scripts allow-forms。script-src self（固定rendererだけ）、default-src none、style-src unsafe-inline、img-src data、base-uri none、form-action none。作者script/inline handler/evalを実行しない。textはtextContent、MarkdownはMarked18.2.0→DOMPurify3.4.18、HTMLはDOMPurify。HTML profileと明示tag/attribute/URL allowlistを使い、script/iframe/object/embed/meta/base/autofocus/動的資源/外部URL/styleの外部参照を拒否する。無害化後に未検査markupを足さない。フォーム/ボタンはtrusted handlerがpreventDefaultし、明示action名/文字列fieldだけを返す。
- script: sandbox allow-scriptsのみ。default-src none、script-src unsafe-inline（self/unsafe-evalなし）、style unsafe-inline、img data/blob、font data、media data/blob、base-uri none、form-action none、frame/objectなし。bridgeは固定inlineとして先に起動し、作者本文は後で挿入する。親DOM/認証APIを公開しない。camera/microphone/clipboard等のPermissions-Policyも拒否するが、未対応browserの保証にはしない。
- bootstrapはsource window/期待origin（opaque側はnullを条件だけで信用しない）/nonce/最初のloadとreadyを検査し、一度だけportを渡す。その後window messageを採用せずportのみ。作者向けAPIは`soda.action(name,data?)`と`message`受信を小さく定義し、管理/terminal/host objectを公開しない。親は全dataを再検証し、closed/旧versionのportを無効化する。untrusted scriptとbridgeは同realmなのでbridgeの自己申告を認可根拠にしない。
- static DOMはnode10000/depth64でrenderを制限し、超過は固定render_failed表示/報告。parserの一時heapや任意scriptのCPU/heapに硬いOS上限を保証しない。自己navigationは2回目のloadでframeを破棄・報告するが、network要求が始まる前の全面封鎖とは呼ばない。

### 配置・操作・focus
PaneViewの既存TerminalPane/run keyを保ったまま、右panel/上bandと名前付きheadを追加する。たたみはnative button＋aria-expanded/aria-controls、閉じるは明示dismiss。狭い画面では積み重ね/scrollにし、端末・head・閉じるを失わない。高度dock/float/D&Dは広告しない。collapseでframe/port/body観測を回収し、開けばその時点のcurrent versionを読み直す。親の本文fetchは全体2件まで、phase/visible/version変更でabortし、古いresponseを捨てる。

新set/更新はfocusを奪わない。script frameは最初overlayと「操作を始める」でtab対象外にし、明示gesture後だけengageする。trusted bridgeは作者codeより先のcaptureでEscapeをportへ取り次ぎ、親がheadへ戻す。無断focusは元の生存要素へ戻し、同paneで60秒に3回ならscript面を閉じ5分cooldownする。見えているframeのみ2秒ping/10秒無応答で閉じる。非表示/未engageのlate callbackや復帰でfocusを奪わない。CPU停止で親ごと固まる可能性は制限として文書化する。

設定はheaderの「表示設定」からnative dialogを開く。現在version/valueを読む→checkbox→確認→確定、取り消し/Escapeで変更せず戻る。初期focusをdialog内部に置き、Tabを閉じ、閉じれば生存するopenerへ戻す。通信/対象変更は未確定確認を無効化する。accepted IDは閉じても保持し、結果だけを累計30回×2秒まで読む。その後手動readだけ。新しいmutationを自動再送しない。入力/キー/wheel/pasteはPTYへ漏らさず、全既存58browserの所有を維持する。

## エラー・回収・検証
業務errorはunsupported/invalid_params/not_found/invalid_display/display_limit/display_busy/display_script_disabled/display_closed/conflict等の固定kindとし、HTTPへ固定statusを対応させる。内部path/本文/題/dataをmessage/Debugへ出さない。run停止・pane閉鎖・scope逸脱・TTL・policy解除・dismiss・異常reportは同じcore回収経路を使う。closeの通知不能でも回収を止めず、mailboxのdrop計数/本体回収と区別する。

純粋modelの境界/不変性/予算、弱いlinkと実scope同期、実IOの設定/競合/取消/期限/commit/lease、実Rust/Node SDK→service→current screen→frame/action/失効、CSP/偽frame/旧port/navigation/focus/再接続/狭幅/キーボードを検証する。修正負対照は実build・指定FAILED・exact復元を記録。新display入口を恒久smokeへ追加し、子は単独契約、親は実結合/既存全smoke/served Vueを受入する。重要taskcheck/cross/fresh finalと修正再reviewを省かない。

## 受け入れ基準との対応
- AC1: 実SDKの現在NDJSONを入力にstrict coreとPortsでCRUD/TTL/format/metadata/機能広告を確認する。
- AC2: 実AuthorityとHub binding、別owner/root/旧runの要求を入力に同期fenceと各guard・非破壊の上限拒否を確認する。
- AC3: 実allow/現在settings/versionとbrowser攻撃入力を使い、二条件/通常保存復元/解除、専用page/CSP/sandbox/channel/無害化を検証する。
- AC4: 実served Vueのmetadata/raw本文/port入力を使い、owner表示/基本配置/たたみ・閉鎖/操作/send/再接続と既存PTYの所有を確認する。
- AC5: 実TTL/pane変更/run失効/政策変更/遅いIO・handler・caller dropを入力に、core共通回収・同期scope・owned IO/journal/leaseとno replayを確認する。
- AC6: 選定したbyte/node/数/頻度と実slow consumerを入力に、有限model/queue/読取permit/過負荷/ログ非漏洩を確認し、OS heap/CPU保証と混同しない。
- AC7: 子scoped証拠と親の実SDK/server/current grant/browser、committed外部全smokeと各独立点検を入力に合否を決める。
- AC8: 現在のAPI/JSON/操作結果と未提供機能を入力に手順/進捗を更新し、T7以降を未完了として継続する。
- AC-I1: 実set/Disclosure/dismiss/設定button入力で表示と開閉・新set以外の復活なしを確認する。
- AC-I2: 実version付き確認/取消/接続変更とaccepted IDを入力に、設定CASと既知結果readだけを確認する。
- AC-I3: 実keyboardとDOM focus/accessible nameを観測し、dialog/面/headをマウスなしで操作する。
- AC-I4: 実focus世代/生存要素/旧frame callbackを入力に、非stealと正しい復帰を確認する。
- AC-I5: 実IME/キー/wheel/paste/狭幅を入力に、PTYへ漏れず既存view/resize/focusが保たれることを確認する。
