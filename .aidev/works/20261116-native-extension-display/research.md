# 調査: 拡張所有の表示と実画面

## 調査の問い
- Q1: 実service/権限/出来事・回収へ接続できる現在の接点は何か。
- Q2: paneの変更と拡張scope、本文・操作の配信にどの所有/同期が必要か。
- Q3: 現在設定の保存と受理済み変更をどう既存lease/IOへ結べるか。
- Q4: 各形式の隔離・フォーム/キー・MessageChannelは実browserで成立するか。
- Q5: 画面の開閉/確定/取り消し/キーボード/focusと有限予算の規範は何か。どこで分割するか。

## 判明した事実（変更前snapshot）
- F1: 実serverのScreenPortsはNoServicesへ委譲し、実機能はext.features/ext.panesだけ。Portsにはhandle/features/stopped/owned_panes/close_ownedがあり、featuresはmethods64/events8以内を検査する。NoServicesの既存display limit値は能力の説明でrenderer/serviceを有効にしない。根拠: `crates/server/src/runtime/extensions/control.rs:37`、`crates/extension-host/src/controller/ports.rs::Ports/NoServices/Features::validate`。
- F2: AuthorityはWeakなRegistry参照を持ち、with_run/with_pane/with_allowの同期closureを現在epoch/run/scope/allowのlock内で実行する。guard内にawait/再入callbackを置かない。外部grantを固定trueで代用する接点ではない。根拠: `controller/model.rs:875`以降、`controller/ports.rs`先頭。
- F3: Controller.owned_event(run_id,OwnedEvent)はrun mailboxへdroppable配送する。mailboxはrunごと32件/全体OUT_QUEUE_BYTESで、満杯はfalseとdrop通知。OwnedEventは現在display.action/display.closedだけを受け、閉鎖はpayloadを落とした固定metadataへ再構成する。送信直前もAuthorityで検査し、pane_closed/out_of_scopeだけはrunが生存すればpayloadなし通知を通す。根拠: `controller/runtime.rs:415`、`controller/ports.rs::OwnedEvent::from_value`、`controller/pump.rs:64/275`。
- F4: 停止cleanupはmailboxを外してPorts.stoppedを呼ぶ。scope確認は既存tickの最大2秒間隔でowned_panesを調べ、外れたpaneをclose_ownedする。回収は新service自身にも必要。ControllerをPorts側へstrong参照で保持するとController→Ports→Controllerのcycleになる。現在弱いevent/publication handleは公開されていない。根拠: `controller/runtime.rs::Shared::cleanup/tick`、`Controller/Shared`のArc所有。
- F5: domainの真実はHubのArc<RwLock<Arc<SessionDocument>>>。保存完了後に共有documentを書き換えwatchで公開する。extension Hostは別taskでwatchを読んでRegistry.publish_snapshotするため、現在HubとRegistryに同期的な同一publish点はない。表示の副作用/queued操作をdomain変更後に通さない設計では、この非同期の窓と古いsnapshotの再公開を明示的に解消する必要がある。根拠: `runtime/panes/hub.rs::State::publish`、`runtime/panes/mod.rs::Hub::current`、`runtime/extensions.rs::publish/run`。Registry.publish_checkedはscope変更でrevisionを進め、変わったfolderのroot bindingを無効化する（`controller/model.rs:619`）。
- F6: 実画面のConnectionGrantは同じsessionと生存WS leaseへ結び付く。HTTPの現在guardはhost/originとquery不在を検査し、POST editだけ128KiB、他は8KiB、body5秒/handler10秒。本文取得/操作にも実grantが必要で、frameの合い札はquery以外の方法が必要。根拠: `runtime/lifecycle.rs::ConnectionGrant`、`runtime/http.rs::valid_origin/admit`、`runtime/http/registrations.rs::edit_grant`。
- F7: WSはstate/PTY/入力/ACKの現在プロトコル。通常frame1MiB、PTY逆圧・3秒ACK・全体の公平選択を持つ。本文2MiB級をここへ無条件混載する機能はない。metadata通知と本文の有界読取を分け、現input/ACKを維持する接点が必要。根拠: `runtime/ws.rs::FRAME_BYTES/Subscription/run`、`web/src/client.ts::consume/http`。client.httpは既定64KiBの厳密JSON読取で、本文用には別のbounded UTF8読取が必要になる。
- F8: 現在のStateFilesはserver leaseと共有pool2/owned writerを持ち、auth.json/session.jsonをprivate stable FD/PreparedWriteで扱う。display設定/schema/actorは存在しない。新しい現在設定には通常保存/復元・unknown version拒否と実IO完了までの所有が必要。終了はTCP/WS→panes/extensions→auth/poolの実回収までShared/state leaseを保持する。根拠: `runtime/storage.rs::StateFiles/work/read/replace`、`runtime/transport.rs::run/wait_transport_resources`。
- F9: public assetは明示pathのinclude_bytesだけ。主画面CSPはdefault-src none、script-src self、frame-srcの許可はまだなく、動的な本文echo routeもない。専用の固定空frameと専用headerなら本文をpublic URLへ載せずchannelで渡せる候補になる。根拠: `runtime/assets.rs`、`web/vite.config.ts`（固定app.js/css、copyPublicDir false）。
- F10: VueのPaneViewはrunでkeyを固定したTerminalPaneとfit/input/focusの所有を持つ。Appのvisible集合・ResizeSchedulerとdialogのfocus世代を壊せない。RegistrationEditorは既知ID/累計有限poll・取り消し・current connection invalidationを実装済みだが、display/settingsの部品ではない。根拠: `web/src/components/PaneView.vue/PaneLayout.vue/RegistrationEditor.vue`、`web/src/App.vue/client.ts/resize.ts`。
- F11: 固定参照176b2025の機能はdisplay.set/close/list/features/send、run所有/project pane範囲、停止とscope変更で閉鎖、scriptの二条件。固定空frameにopaque sandbox/専用CSP/MessageChannelを用い、本文は後で渡す実装がある。旧handoffやunknown format fallbackをnativeへ移す根拠にはしない。根拠: 固定repo `docs/extensions.md:140`、`packages/server/src/extensions/ExtensionApi.ts`、`packages/web/src/display/framePage.ts`、`packages/server/src/http/HttpServer.ts:78`。固定repoはread-onlyでbuild/installしなかった。
- F12: native webの依存はVue/xtermだけで、Markdown parser/sanitizerは未導入。MarkedはHTML無害化を行わないと公式に明記し、DOMPurifyはHTML profile/allowlistを提供する一方、無害化後の加工で防御を壊し得ると注意する。調査時のupstream package.jsonはDOMPurify3.4.18・Marked18.2.0、いずれもESM入口を持つ。これはmain/master上の観測で、published版の確定は導入前にregistryで確認する。根拠: `web/package.json`、[Marked公式](https://marked.js.org/)、[DOMPurify公式](https://github.com/cure53/DOMPurify)、[DOMPurify package](https://raw.githubusercontent.com/cure53/DOMPurify/main/package.json)、[Marked package](https://raw.githubusercontent.com/markedjs/marked/master/package.json)。

## 隔離とUIの規範（root一次照合）
|規範/既存実装|開閉・操作・focusへの示唆|出典|
|Disclosure|native buttonのEnter/Spaceで開閉、aria-expandedと内容の対応を示す。modalにはしない。|[W3C APG Disclosure](https://www.w3.org/WAI/ARIA/apg/patterns/disclosure/)|
|Modal dialog|内部へfocus、Tab/Shift+Tabを内部へ、Escape/取り消し、閉じたら生存する起点へ戻す。|[W3C APG Dialog](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/)|
|現在のRegistrationEditor/App dialog|受理後の閉鎖は再送しない。接続変更は確認を無効化し、focus世代と生存要素を確認する。|F10のnative source|
|iframe sandbox|allow-same-originなしではopaque origin。allow-scriptsとsame-originの併用は防御を破り得る。属性を後から替えるだけでは既存文書の権限は取り消せない。|[WHATWG iframe](https://html.spec.whatwg.org/multipage/iframe-embed-object.html#attr-iframe-sandbox)|
|CSP|HTTP response headerが推奨。metaは先行内容に効かずsandbox/frame-ancestors等も指定できない。固定frameには専用headerと明示許可を用いる必要がある。|[W3C CSP3](https://www.w3.org/TR/CSP3/#policy-delivery)|
|postMessage|送り主/形式を検査し、濫用の頻度を抑える。秘密を不特定のtargetへ渡さない。opaque frameではbootstrapの送り主・合い札を限定し、その後は専用portで扱う設計が必要。|[WHATWG Messaging](https://html.spec.whatwg.org/multipage/web-messaging.html#security-postmsg)|

採用の判断はdesignへ送る。現在UIとAPGは基本的に一致する。面の折りたたみはDisclosure、server許可の変更は既存native dialogの通常操作へ合わせられる。作者scriptが主画面からfocusを奪う場合は別の防御/明示engageが必要で、通常buttonのfocusと同一視しない。

## 実browserの小試作
`research-frame-probe.cjs`は既存Playwright/Chromiumと専用127.0.0.1:0だけを使う。製品server/実state/資格情報は使用しない。bodyは試作用の固定formだけで、公開frameは固定空page。実行command/outputは`research-frame-without-forms.txt`と`research-frame-with-forms.txt`。

- fragmentの合い札＋初回load/readyの両方＋source window確認でMessageChannelを渡せた。iframeはorigin=null、parent DOM読取は拒否、CSPでfetch('/secret')は拒否されHTTP要求自体もなかった。
- 初回のallow-scriptsだけの試作はsubmitが発火せずTimeout（最初30秒、有限5秒へした再観測も同じ）。allow-formsをsandbox属性/headerへ加え、form-action noneとtrusted handlerのpreventDefaultを維持した場合はsubmitだけをportで返せた。前者exit1/後者exit0、raw証拠を保存した。
- これは技術的接点の試作であり、製品受入/他OS/全browser/正式資源測定ではない。scriptのCPU/heapをOSのように隔離したことも証明しない。自己navigationや重いscriptへの限界は、実装時に別途検査・明記する。

## 影響範囲 / 実現性・リスク
主に新display core/host弱参照接点、serverの現在設定/表示owner・HTTP/WS/固定frame、Vue renderer/clientとSDK例・検証。新しい共有状態・所有・権限の横断になる。概算36〜44製品file（tests/docs/assetを含む）で、単一のcoding sliceには大きい。model/権限producer→server/保存・transport→Vue/isolated frameの高結合境界で単層subtaskへ分ける候補がある。

本文・event・HTTP観測の同時保持、HTML DOMの膨張、遅いframe/拡張・設定IOのslotと回収、registry/domainの非同期窓、strong参照cycle、scriptのnavigation/focus・無限loopは主要リスク。encoded上限は任意scriptの実heap/CPUの保証ではない。既存mailbox/pool/transport budgetを再利用し、追加queueやpollを安易に増やさない。

## 実装アンカー
- A1: `crates/extension-host/src/controller/{ports.rs,runtime.rs,pump.rs,model.rs}` — 現在service/Authority/弱い参照/owned event/同期snapshot。必要な新producer seamはまだない。
- A2: `crates/server/src/runtime/panes/{mod.rs,hub.rs}` — authoritative documentと保存後publish。snapshot→拡張scopeの同期点を結べる箇所。
- A3: `crates/server/src/runtime/extensions.rs`（snapshot/publish/Host::start/own/run）と`extensions/control.rs::ScreenPorts` — 現在sourceの実結線と管理。readLog/no-publish、real grant、package verifierを維持する。
- A4: `crates/server/src/runtime/{storage.rs,mod.rs,transport.rs}` — state lease/pool/起動・終了。新prefs schema/owned writer/journalの詳細はdesignで決める。
- A5: `crates/server/src/runtime/http.rs`、`http/registrations.rs::edit_grant`、`lifecycle.rs::ConnectionGrant`、`ws.rs::run` — bounded input/actual screen、metadata配信と本文/操作の新route。
- A6: `crates/server/src/runtime/assets.rs`、`web/vite.config.ts`、`web/public/THIRD_PARTY_LICENSES.txt` — 固定frame/header/生成入口と依存license。
- A7: `web/src/{client.ts,protocol.ts,App.vue,resize.ts}`、`components/{PaneView.vue,PaneLayout.vue,RegistrationEditor.vue}` — strict client/同時表示・focus/通常dialog。新display parser/modelと部品は新規。
- A8: `crates/extension-sdk/examples/observer.rs`、`packages/extension-sdk/examples/observer.mjs`、`crates/server/tests/{extension_common/mod.rs,extension_packages.rs}` — 実SDK/実grant/実server試験の起点。固定fixtureを完成した業務機能の代用にしない。
- A9: `web/tests/{browser.spec.ts,extensions-browser.spec.ts,registrations-browser.spec.ts,harness.ts}`、`scripts/smoke`と`.aidev/config.yml` — served assets/実browser/既存21入口。新入口を恒久smokeへ含める。
- A10: 固定repo F11と`docs/display.md` — 機能調査の起点だけ。旧schema/default/unknown fallbackやhandoff専用処理を写さない。

## 実装時の注意
負対照中に他edit/build/reviewを重ねず、実rebuild/観測/bytes exact復元を記録する。`cargo fmt -- --check`を使いvendor targetをstageしない。元repo・固定repo・稼働環境は不変更。HTTP query拒否、PTYのglobal ACK/resize/focus、readLog無副作用、現在package verifier/設定編集の大きいbodyを壊さない。source/動的本文/操作の値をログやDebugへ流さない。

## designへの申し送り
現在機能を直接定義し、未知format/版は拒否する。まず現在domainとscopeの同期的なfence・弱いevent/publication接点・所有の向きを決める。本文は公開frame URLへ埋めず、専用の実画面読取とportを候補にする。scriptのpolicyは明示commit後に反映し、解除とqueued/active/Dropまで回収を所有する。親結合で実SDK/server/current grant/served Vueを検証し、子だけのunit結果で代弁しない。artifact/app/task/desktop routingと高度配置/CLI/TUIは後続へ残し、本T7全体はまだ完了にしない。
