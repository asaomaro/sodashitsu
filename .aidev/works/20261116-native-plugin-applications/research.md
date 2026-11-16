# 調査: native plugin app / instance / semantic operation

調査snapshot: native製品caa32ef（表示family受入直後）。固定Node参考 `/workspaces/sodashitsu-main-live-assistant-agents` @176b20258b2082fa92b70abebc07e08e3023caefは読み取りのみ。rootが一次実装/仕様を直読し、独立contextへ外部照合を委譲しない。

## 調査の問い
- Q1: 現在domain/保存/Hubでapp paneと追加view、明示projectの真実を置けるか。
- Q2: 実登録/実runとscopeの現在性、公開操作の最終配送/返答までの所有をどこで守るか。
- Q3: SDK/CLI/API/Vueの現在の欠けた接点と出力先の型は何か。
- Q4: 開閉/確認/取消/keyboard/focusの規範と分割規模は何か。

## 判明した事実
- F1: native `domain/model.rs::Workspace`はcwd/group/active tab/tabsだけでproject_dirを持たず、`Pane`は必須id/label/cwd/shellで全てterminal。`validate.rs::snapshot`はpaneのcwd/shellを常に検査し、UUID/葉/選択の対応も検査する。app/view bindingは未提供（model.rs:23/79、validate.rs:55/89）。
- F2: `domain/operations.rs::Edit`は現在のadd/split/close/focus/rename/move/resize/zoom。`SessionDocument::plan`は純粋な候補document/added/removedを返す。`runtime/panes/topology.rs::State::edit`はadded全てをlaunchし、削除の実回収・保存・同期公開後にslotsを反映する。appを足すだけでは不要なPTYを起動するのでconsumerも分岐が必要（operations.rs:39/267、topology.rs:7/31/58）。
- F3: `panes/hub.rs::State`は起動時に全paneのSlotを作る。`launch`は常にpane.shell/cwdでowner::start。通常保存はState::publish→StateFiles::save_domain→Source::publishであり、保存後scope公開失敗はclients.faultにする（hub.rs:142/173/190）。Hub::callはauth検査/try_send後、workerがJobを所有しcaller受信側取消でJobを消さない（panes/mod.rs::Hub::call/State::job）。
- F4: `Source`はHubだけが更新し、Registryへ先に同期scope公開してから現在documentを書き換え、watch通知はguard外。with_currentはArc identityとpublishing中を検査。lock順/通知を逆転できない（panes/source.rs:35/60/91）。
- F5: `scope_snapshot`はworkspace.project_dirを固定Noneで送り、pane.valueにはid/workspaceId/tabId/label/cwd/shellだけを載せる。host modelは既に`Workspace.project_dir:Option`、`Folder.explicit_project`とpathを持ち、未設定cwdと明示projectを区別してscope変更/RootBindingを検査する。domain/UI側の明示project設定が欠ける（source.rs:121、host/controller/model.rs::Folder::new/workspace_in_scope/scope_changed）。これは通常の任意project状態であり旧形式readerではない。
- F6: 現在EntryにはMainView（title/display/mobile_display/terminal_display/requires_project）とView（id/title/placements/targets/assistant/requires_project/terminal）があり検査される。main_view()/views()で参照できる。実行/allow/digestは同じ現在Entryから得る（host/registration/mod.rs:184/206/Entry::new/main_view/views、wire.rs）。
- F7: Controller::registration(s)は現在Desiredを読み、snapshot()は実run状態を返す。ただしserver Host::viewの公開catalogは管理状態/run/digestだけでmain/view宣言を公開しない。別々に読んだdecl/runを同一snapshotと仮定しないこと（controller/runtime.rs:347/356/440、server/runtime/extensions.rs:223）。
- F8: ScreenPortsは現在display Brokerだけへhandle/features/stopped/owned_panes/close_owned/send_owned_actionを委譲し、is_screenだけ実Clientsを読む。generic app routerは未提供（runtime/extensions/control.rs:38）。RunContextはadmitted Desiredからid/scope/root/allow/tag/Authorityを持つがmain/view宣言を保持しない（host/controller/ports.rs::RunContext::new）。
- F9: host OwnedEventは実際にはdisplay.action/closedだけをstrictに構築しdisplay Targetを持つ。pumpの最終送信はAuthority guardの下でsend_owned_actionを呼び、そのclosureが実transportへ一回送る。単にapp.callという汎用JSONをmailboxへ足すだけではapp instanceの最終delivery fenceが無い（ports.rs:219、pump.rs::send_front/ScopeMeta::Owned）。既存display経路は壊さず型として拡張する必要がある。
- F10: Rust/Node SDKは一般event名を受け、現在はdisplay通知だけを個別strict検査する。app.callの個別DTO/検査は無く、generic Event.valueで見える。hello events上限は8（NoServices5+display2=現在7）で、新event数も予算確認が必要（extension-sdk/src/codec.rs:180/425、packages/extension-sdk/src/wire.mjs::decodeHostLine、host/controller/ports.rs::Features::validate）。
- F11: CLIはreqwestでcurrent session/token、verified TLS/loopback HTTPとbounded responseを扱い、plugin入口はpack/install等のlocal package管理へ先にdispatchする。WebSocket依存は無い。semantic operationを足す際はローカル管理とnetwork操作を明示分けする（sodactl/src/{main.rs:154,plugin.rs,client.rs::endpoint/run}、Cargo.toml）。
- F12: Vue strict document parserとPane型はcwd/shell必須、Client.viewは与えられたvisible全paneをterminalとしてstatus/subscription/paintを所有する。PaneViewは必ずTerminalPaneまたは「端末停止」表示を置く。app追加はdomain/APIだけでは使えずtyped document/visible terminal filtering/主内容とfocusも結線が必要（web/src/protocol.ts:47/267、client.ts::view/reconcile、components/PaneView.vue、App.vue::choose/visible/watch）。
- F13: 基本displayはalready current connection/subscription/id/version、frame ready実reply→一render、known ID/read-only観測、global2 pipelineを所有する。app paneでも別の固定成功adapterにせず同じactual DisplayClient/FrameHostへ接続できるが、主表示の選択はauthorの任意setとapp所有を混同できない（display-client.ts、display-operations.ts、display-focus.ts、components/DisplaySurface.vue）。
- F14: 固定参考NodeのPluginOperationsはapp.register/result、runごとの宣言、明示的なplugin/views attachmentを持つ一意pane選択、callIdでのapp.call/返答、30秒/32pendingを扱う。作者がinputSchemaの意味を検証し、serverは公開名/対象/サイズを検査する。停止/target変更後の結果を未実行とはしない（参考extensions/PluginOperations.ts:15/34/90/121/163、protocol/pluginOperations.ts、docs/plugin-cli.md）。旧key/shape/defaultをnativeへ救済する要件は無い。
- F15: 固定参考のtab.create/add_viewは現在宣言・running/scope/project/target/placementを確定時に検査し、view instanceのID/target/placementを保存する。移動にも現在定義の検査がある（参考surface/methods/tab.ts:22/86/128、protocol/model.ts::PluginTab/TabView）。nativeにapp associationの真実はまだ無く、displayがあるだけをattachmentにしない。
- F16: artifact.openも固定参考ではpaneのplugin/views associationを確認する。後続artifact/task/desktopの対象判定にも今回の実紐付けが必要（参考extensions/ExtensionHost.ts:1044/1052）。ただし本workはその業務providerを実装済みにしない。

## UI規範の照合（rootによる一次確認）
| パターン | 開閉/確定/取消 | keyboard/focus |
|---|---|---|
| [WAI-ARIA APG modal dialog](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/) | 背面inert、見える閉じる、Escapeで閉じる | 内部初期focus、Tab循環、生存openerまたは妥当な次操作へ戻す |
| [HTML dialog / Mozilla docs](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/dialog) | showModalでmodal、button/cancelを明示 | native dialog自体へtabindexを置かず、内部controlを初期対象にする |
| PJ RegistrationEditor.vue | draft→現在版確認→確定、取消は未送信を破棄 | native dialog/世代付きfocus、accepted結果はdialog外ownerへ保持 |
| PJ DisplaySettings.vue | 現version確認、閉じてもaccepted操作を再送しない | heading初期focus、確認取消先、epoch変更でlive heading復帰 |
今回も明示確認を伴うnative dialogを基準にできる。radio/selectでapp/配置/対象を選び、候補が変われば未確定intentを破棄する規範をdesignで具体化する。既存選択/入力をlate完了で奪わない事情はPJの世代付き復帰を引き継ぐ。外部spec/依存のAPI照合はrootが実施する。

## 影響範囲 / 実現性
現在domain/model/plan/validateと保存fixture、Hub slots/launch/edit/scope、実controller context/event/Ports、app broker/API/journal/実run停止、SDKとCLI、Vue DTO/Clientのterminal対象選別/main view/追加view/selectorに波及する。現在Entry/Authority/Source/owned Jobがあるため実装可能だが、単一service adapterだけでは満たせない。数十fileを超える見込みなのでdesign/architecture後に単層のproducer→runtime→SDK/CLI→Vueなどの境界を検討する。四子に切るかはtasksで決め、ここでは凍結しない。

## 実装アンカー
- A1: domain/src/{model.rs,validate.rs,operations.rs,lib.rs}とtests — 現在schema/pure topology/UUID、workspace project/app/viewの現在型の追加起点。
- A2: server/src/runtime/panes/{hub.rs,topology.rs,mod.rs,source.rs,snapshot.rs} — owned mutation/save/publish/PTY kind分岐/current metadata。
- A3: extension-host/src/registration/{mod.rs,wire.rs}、controller/{runtime.rs,model.rs,ports.rs,pump.rs} — admitted宣言/current Authority/型付きowned event/最終transport。
- A4: server/src/runtime/extensions{.rs,/control.rs}とnew app service — currentrouter/catalog/停止・view紐付け。new service fileはdesignで命名する。
- A5: runtime/{http.rs,http/displays.rs,http/registrations.rs,lifecycle.rs} — strict session/actual ConnectionGrant/有界body/known mutation結果。display固有schemaを汎用app成功へ流用しない。
- A6: runtime/displays/{journal.rs,ports.rs,mutations.rs}、storage.rs — accepted intent/owned result/read-only観測の規範。独立app結果か共通型かはdesign。
- A7: extension-sdk/src/{codec.rs,session.rs,lib.rs}とexamples/display.rs、packages/extension-sdk/src/{wire.mjs,session.mjs}とexamples/display.mjs — current app event/実SDKの共通処理例。
- A8: sodactl/src/{main.rs,plugin.rs,client.rs} — network plugin operations/callとcurrent session/TLS/JSON/UUID短縮の入口。
- A9: web/src/{protocol.ts,client.ts,App.vue,workspace.ts,style.css}、components/{PaneView,PaneLayout,DisplaySurface,DisplayFrame,RegistrationEditor,DisplaySettings}.vue — strict content kind・terminal対象・main/追加viewとselector/確認/focus。
- A10: server/tests/{extension_common/mod.rs,extension_sdk.rs,node_extension_sdk.rs,topology.rs}、web/tests/{fixtures.ts,harness.ts,browser.spec.ts,display-browser.spec.ts}、scripts/smoke/.aidev/config.yml — 実Rust/Node/認可/CLI/Vue/保存/無PTYと既存回帰、恒久入口。
- A11: 固定参考PluginOperations.ts/tab.ts/pluginOperations.ts/model.ts/docs/plugin-cli.md — 通常機能の照合だけ。旧schema/defaultやquirkを復元しない。

## 実装時の注意
元repo/固定参考/稼働state/credentialsへ書かず、private fixtureだけで実test。負対照中は他edit/build/review無し、実build/指定FAILED/元source・必要distのexact復元。vendor targetはstageしない、fmt -- --checkを使う。Registry→Source doc→service modelの順と通知guard外を保持し、accepted Job/期限/cleanupはcaller取消で消さない。current Entryのoptional/defaultと旧readerを分ける。Node26実pathを使い/usr/bin/node20へ新SDKを対応させない。

## designへの申し送り
pane内容/明示project/view instanceを現在domainの型として定義し、main appだけの補助PTYを避ける。scope/decl/targetが確定後に変わる場合の現在性と通常restartを明示する。app.callのqueue受付と実送信・作者完了を区別し、現在bindingを最終transport/返答まで守るtyped eventが必要。known ID/不明/late結果と有限予算を決める。CLIを実画面に偽装せず認証境界を定め、large integerをHTTP/VueのNumberへ潰すかどうかも値契約として決める。子単独で未結合を隠さず親が実SDK/API/CLI/served Vueを受入する。UI全機能/残provider/正式資源/他OSをこのleafで完了扱いしない。
