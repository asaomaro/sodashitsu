# 構造: current app binding / run operations / actual consumers

## 概要
current domain/Sourceが保存済みbinding、App Brokerが実runの宣言/公開操作/accepted call、Hubが保存とPTYを所有する。Entryと現在runとdomainを別台帳で再定義しない。既存構造の根拠はresearch F1〜F13とdesign冒頭。以下は変更後の構造。

図の矢印は利用/参照の向き、点線はWeak参照を表す。crate依存は直後の本文で定義する。

```mermaid
flowchart TD
 Pure[apps strict values/limits] --> Domain[domain current content/project/view]
 Hub[Hub owned jobs/IO] --> Domain
 Hub --> Source[Source coherent revision/document]
 Source --> Registry[Authority Registry]
 Host[controller admitted run] --> Ports[typed display/app Ports]
 Ports --> App[App Broker context/operations/journal]
 Ports --> Display[existing Display Broker]
 App -. Weak ControllerLink .-> Host
 App --> Hub
 API[authenticated API] --> App
 CLI[sodactl current session] --> API
 Vue[Vue selector/current app state] --> API
 Vue --> Frames[DisplayClient/FrameHost/DisplayFocus]
 Frames --> Display
```
apps pure crateはdomain/protocol/serdeだけへ依存する。host→apps、server→apps/host/domain/persist、SDK→apps/protocol、domainからhost/apps/serverへ逆依存しない。domain側の永続AppBinding/ViewInstance型はdomainで定義し、appsはそれを使う。

## 単一の真実 / データ境界
| 真実 | 所有 | 寿命/失効 |
|---|---|---|
| workspace project/content/main binding/追加view | SessionDocument、Hubだけ更新 | current schema通常保存/復元、UUID保持 |
| document+source revision | Sourceの同じRwLock | initial1、checked increment、安全整数以内 |
| 実run/permission | Registry/Authority | admission〜失効、run UUIDを再利用しない |
| admitted宣言 | immutable RunContext | actual Entry main/views/digestを実runへ固定 |
| 公開operation定義/版 | App Model、runごと | app.register置換/停止。送信済callの旧版対応は終端まで保持 |
| app call/controlのintent/result | App journal | same session+known ID、pending32/終端5分 |
| 本文/port/renderer | existing display/FrameHost owners | subscription/id/version/instance/実回収 |
| GUI選択/確認/focus | AppClient/selector | client epoch/世代/実target、accepted IDはdialog外 |

永続bindingはopaque extension keyとmain/view参照/target/placementだけ。実run/digest/operation定義/titleをshadow保存しない。追加viewの生成display名はinstance UUIDの32hex。現在Entryだけがtitle/requires_project/宣言配置の根拠で、現在runが欠落ならinactive。

app登録応答は現在`key/version/changed`を返す。作者は`app.register`（操作無しなら空配列）で実keyを得てext.panes内の自分のbindingと比較し、key計算/旧式hash推測やhelloの互換aliasを要しない。helloの既存必須shapeは変えずapp.callを8個目のeventとして広告する。ext.panesは既存id/workspaceId/tabIdと新しいcurrent content/project/view metadataを持つ。新app.call/登録/結果とHTTPはdesignのstrict snake_case契約を使い、旧camel aliasを追加しない。

## 初期化 / 接続の向き
Hub/Source→App Broker→ScreenPorts/Controller→弱いlink一度bind→Source.bind_scope→listenerの順で結ぶ。App BrokerはHubのhandleを所有する。Hubへ渡すapp admission tokenはWeak<App Broker>と実Authority/実grant/期待Source値だけを持ち、HubからApp Broker/Controllerへ恒久strong参照を持たせない。Sourceは従来同様weak ControllerLinkを持つ。

App Brokerはfeatures/handleの実admitted contextを登録し、hostの未承認候補をactiveにしない。contextはrun最大32/immutable宣言の有界clone。catalogはcurrent SourceとAuthorityを同じ順序で照合し、Context/Digestの一貫性無しにController.registrationsとsnapshotを合成しない。

## lock / IO / publication
基本順はRegistry guard→Source document read→App Model→Journalの短い更新。grant検査は現在のClient/Auth規範と同じleaf確認で行う。Journalを持ったままRegistry/Sourceへ入り直さない。notification/ControllerLink queue/hub submit/await/作者callbackはguard外。最終transportだけ既存pumpのtrusted同期closureで実sendを一回試す。

app構成workerは固定intentをHubへ送る。Hubが実grant/現在decl/run/期待revision/targetを検査して選択確定し、純粋planを作りowned保存を開始する。保存中にcaller/dialogが消えてもJobは残る。runの並行停止後も合法に受理済みのbinding保存が完了し得るが、bindingから拡張を起動せずinactiveを表示する。Domainの保存actual reportはcaller待機channelとは別に所有し、replacement/cleanup後のerrorを「未変更」に変えない。保存済current documentはSourceへ同期公開し、公開不能はfaultして古い権限を使い続けない。

Source.publishは現在のpublishing fenceとRegistry先行/Doc後/通知guard外を維持する。新project設定の変更はhost Folder.explicit_project/pathへ反映し、既存RootBindingのscope変更検知を使う。古いwatch snapshotから再公開しない。

## 型と純粋計画
- domain `PaneContent::Terminal{cwd,shell}` / `App{binding}`、`Workspace.project_dir`、`Tab.views`。現strict schema一つで、missing旧shapeの救済無し。app/Viewの新UUIDもentity重複検査へ含む。
- `Edit`はapp作成/追加view/remove/move/set_projectの純粋計画を持つが、actual declarative permissionはserver admissionが検査する。new main appは同workspaceへ新tab/paneを作る。remove view/close app/set projectは停止中でも実runを要求せず現在対象/grant/revisionで許可する。add/moveは現在の許可済宣言を要求する。
- 追加viewのpane targetは指定paneへ固定。tab targetは同tabのanchor paneで実displayを持ち、情報対象はtab全体。anchor pane閉鎖時は同tab生存paneへ同じview entityを置き直し、受理済callの固定targetは旧anchorのままstaleにする。virtual paneや隠れたshellを作らない。
- Hubのslots/launch/preflight/PTY観測はterminalだけ。domain全pane64制限とview別予算は純粋planで検査し、slots数を全domain pane数の代わりにしない。app paneのPTY要求は拒否し、通常復元にPID adoptionを入れない。

## typed owned event / call state
`OwnedEvent`とpump `ScopeMeta`はDisplay{target,reason}とAppCall{call_id,instance,固定anchor,操作版}を区別する。現在display専用validator/closureは維持。AppCall queue受付は実sendではない。各try_send試行はRegistry→Source→App Modelで固定targetとqueued callの現在性を検査し、同試行中のclosureは一回だけ。Fullは未送信なので同eventのまま現pumpの進行待ちでdeadline内再試行、成功したenqueueはevent寿命で一回だけ、terminal/stale/deadlineなら再送しない。

App journalのrunning recordとApp Model pendingは同じcall_id/immutable target/公開版を参照し、重複した結果真実を持たない。send成功記録と作者resultの順序を短いmodel更新で守り、enqueueを確認せずauthor返答を成功にしない。作者resultはcurrent runとcall固定版/targetへ照合する。公開定義置換は未送信をstaleで終端、既送信はそのcallの旧版だけを保持し、current定義への照合で誤拒否しない。二回目/別run/期限後の結果は既存の別callへ転用しない。

同sessionの呼出は一度mutation、known IDのread-only観測。受付30秒期限と1run8/全体32、20/s、terminal5分。送信前拒否はeffect none、成功enqueue後はenqueuedでauthor完了とは別、timeout/停止等はactual delivery段階を保持してuncertainにする。作者失敗も送信済の部分効果を否定しない。result_jsonを文字列で持ちu64をNumberへ丸めない。

## grant / endpoint / CLI境界
UI catalog/changeは実same-session ConnectionGrantを要求し、期待source revisionはその接続内の現在値として扱う。UIのchange known-ID readも同session。semantic list/call/result readは認証済sessionのCallerGrantを使い、author extensionのAuthorityと別に保持する。CallerGrantはAuthService/Secret（redacted）とserver lifecycleを実検査し、`screen`やbool固定値から作らない。API/CLIのsessionが失効すれば未送信は最終sendで拒否、既送信の実処理取消と呼ばない。

APIはcookieまたは現在のCLI bearer/session方式、Host/Origin/TLS・query拒否・bounded JSONを既存方式で統一する。config変更のためだけにCLIをWS画面として登録しない。CLI plugin local管理とnetwork operationを明示dispatchし、UUIDprefix/params bytes/response bytesを検査、call UUIDをnetwork errorにも残し結果をJSON出力する。pane.sockを広げない。

## Vue consumer / 資源とfocus
AppClientはSource revisionと現在run/descriptor/bindingを読む有界state owner。catalog readは実1件/2秒、visible appまたはselectorの間だけ。JSON body/cancel/epochを実回収し、旧resultで新画面を上書きしない。操作ownerはaccepted IDをdialog外へ保持し、32枠・累計30回×2秒・後manual read/no replayを守る。

App.vueはterminal visible setをClientへ、実display anchor setをDisplayClientへ渡す。PaneViewはterminalだけTerminalPane、appはAppPrimaryへ分岐する。AppPrimaryはcatalogのactual owner runと宣言名で選び、選択面をgeneral panelsから除外する。追加ViewHostもUUID名/actual owner/anchorで選び一度mountする。未選択面にrendererをattachせず、既存DisplayClientのrenderer必須pumpを使う。

main appを閉じるのはpane/tab閉鎖、追加viewはinstance remove。stop/禁止/未提供は理由付き空状態。7配置の固定枠をtargetに置き、floatは領域内の固定枠で自由D&D/resizeを広告しない。枠のlayer/サイズ/狭幅stackはterminalの最小とclose到達を優先し、作者setで配置を上書きしない。

modalはAPG/HTML native dialog、heading初期focus→radio/select→確認cancel→一確定。取消/Escapeは未送信だけ破棄、epoch/decl変化でheadingへ戻す。live opener/新しい選択世代を優先し、late app作成でtab/focusを奪わない。scriptのtrusted engage/cooldown、static native form、既存terminal keyboard/paste/IMEは現在のownerを共有する。

## 終了 / 観測 / 検証境界
server stopは新admissionを閉じ、未送信/送信済を実段階で終端化し、App Brokerの期限/queue/drop/Hub accepted IOをjoinする。Controller stopと弱いlink解放後にactor leaseを落とす。通常body/params/result/title/key内pathはDebug/logへ出さずID/固定reason/byteだけ。caller readがnot_foundでも未実行の証明にしない。

designの12ACをproducer→runtime→SDK/CLI→Vueへ割り当てる候補。子のtestは単独契約、親がcurrent SDK/native API/実CLI/served Vueを通す。親codingは作らず、全子review後に統合test/reviewへ進む。taskcheck/cross/fresh final/修正再reviewとtaskごとのlocal commit、committed独立target外部smokeを維持する。ABIか新Entry shapeの推測互換を作らない。
