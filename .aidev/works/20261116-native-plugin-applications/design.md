# 仕様: native plugin app / instance / semantic operation

## 概要 / 現在の事実
current domain/Hubをapp/view紐付けの唯一の真実にし、admitted extension runが公開する操作を明示対象へ一度配送する。純粋型→実所有/IO/authority→SDK/CLI→Vueを結線する。旧schema/alias/初回handoffを作らない。

依拠する事実はresearch F1〜F16（各実ファイル/シンボルへ索引）。とくに全Pane/addedがPTYという現状F1〜F3、Sourceの同期publish順F4、project_dir未接続F5、current Entry/Desiredと公開catalogの差F6/F7、display専用Ports/OwnedEventの制限F8/F9、SDKのgeneric eventとCLIのnetwork範囲F10/F11、Vueのterminal仮定F12を変更する。以下の型/予算/APIは変更後の仕様であり既存挙動の断定ではない。

## 対象 / 境界
main app tab/pane・追加viewの現在設定、project設定、公開app操作、基本Vue導線と実sodactl、Rust/Node例を対象にする。自由D&D/floatの任意位置保存/自由resize、TUI/desktop、artifact/task/desktop業務providerは上位へ残す。登録にある配置7種は決められた枠として対応し、未提供を別配置に置換しない。Entryのassistant/terminal表示宣言は値を保つがassistant自動実行/TUI実renderを広告しない。

## domain / 正規の保存
- `Workspace`に必須nullable `project_dir`。未設定null、設定時はnative絶対path/4096UTF8 byte以内/制御文字無し。cwdとは別であり、requires_projectはnullを拒否する。現formatのoptional状態であり旧missing fieldのreaderを足さない。
- `Pane`はid/nullable labelと必須`content`。contentはstrict tagged object `{kind:"terminal",cwd,shell}` または `{kind:"app",binding}`。app bindingは新UUID `id` とbounded opaque `extension_key`。主表示の名前/title/mobile等は現在のadmitted MainViewから読む。空shellやfallback terminalを置かない。
- `Tab`に必須`views:[]`。各instanceはUUID id、extension_key、宣言view_id、`target:"tab"|"pane"`、実anchor `pane_id`、配置enumを持つ。表示名はidのhyphen無し32hexで決め、宣言idの64byteと混同しない。Entryをコピーしたshadow catalogは保存しない。
- 既存UUIDは再採番せず、new instanceはUUIDを新規生成。全entity IDの重複/nil/不正shape/unknown versionを拒否する。current file read/writeと全fixture/DTOを新型へ同時更新し、旧cwd/shell直下を推測しない。
- viewはtabあたり8、全体64。主appも既存pane64制限へ含む。viewのanchorは同じtabの実paneだけ。tab targetの情報はtab全体、pane targetは指定paneで固定。tab targetのanchorが閉じれば同tabの生存paneへ同じview instanceを置き直し、pane targetは対象pane閉鎖時に削除。tabごと閉鎖なら全view回収。accept済callの古いanchorを新anchorへ差し替えない。
- main appの分割は通常terminalの追加として明示cwd/shellを指定できる。既存appのcontentを暗黙変換しない。rename/layout/zoom/closeの通常操作は両kindへ適用する。appだけのpaneはPTY Slot/Handleを作らず、直接PTY APIに使うとnot_found/invalid_inputとして拒否する。

## current source / Hub / 通常IO
Hubが純粋plan→必要なterminalだけspawn→removed terminalだけ実回収→現在domainを通常保存→同期Source公開→slots反映を所有する。app追加/削除やview編集で生存terminalのrun/widgetを再作成しない。main appだけの通常復元はUUID/bindingを読み、PTYを採用/起動しない。

Sourceにcoherentなdocument revisionを持たせ、初期1・publish毎にchecked increment、JS safe integer上限到達なら変更前に拒否。revisionとArcを同じread lockで読む。writeは従来同様Hubのみ、Registry→Source document→service modelの順とpublishing fenceを守り、watchはguard外。scope_snapshotは明示project_dir/全pane content/UUID view binding・生成display名/target/placementを現在値として出す。authorへの通常追加/削除通知を偽の主画面成功で代替しない。

app構成intentはcaller-known UUID、実ConnectionGrant、source_revision、workspace/tab/pane、run UUID/decl digestと選択参照を固定する。enqueue後もworkerの選択確定点でgrant/現在run/宣言/Source revisionを検査する。未確定なら取消/epoch変更で送らない。確定後はowned保存を完了し得る。並行run停止後に保存済bindingがinactiveになる場合も、実保存を未実行と偽らず現在UIに停止を表示する。bindingは実runを起動する権限ではなく、実配送は後述の現在guardを毎回要求する。IO結果がactual replacement後のcleanup失敗なら保存済効果/不明を落とさず、caller dropでも保存/cleanupを回収する。必要なactual write reportは通常domain保存の所有として実装し、migration codeにしない。

## admitted宣言 / catalog / router
admitted RunContextへEntryのmain/view宣言とregistration digestをimmutableに渡す。App Brokerが実features/handleで実contextを知り、32runまで保持する。Controller登録の将来候補を実active runへ合成しない。停止/失効時はそのrunの操作定義/queued event/結果待ちを回収し、persistent binding自体は削除しない。

catalogは現在Sourceのrevisionと、そのworkspaceから実Authorityで使える現在run/宣言、現在bindingとactive/inactive理由を返す。最大32run、1run16view、encoded512KiB。超過はbusy、勝手に一覧を切り詰めない。actual ConnectionGrantを添えたread/構成mutationにより、server再起動後のrevision再利用を古い接続から許さない。UIはclient epochも確認する。

利用者が選べるのはrunning/current run/宣言が存在し、project scope/rootとrequires_project/targets/placementsを満たす候補だけ。確定時に同じdigest/run/revisionで再確認し、変化時はconflictと現在値の再readを要求する。未承認/無効なEntryを起動しない。既存bindingはcurrent runと現在同じ宣言があれば通常restartでactiveへ戻り、欠落・別scope・requires_project不成立ならinactive理由を示す。

ScreenPortsはdisplay/appのtyped routerになる。既存display features・stopped/close_owned/owned_panesと実is_screenを維持し、app methodだけをApp Brokerへ渡す。自己循環を避けControllerLinkはWeak、Sourceも現在の単一ownerを維持する。new pure `crates/apps` はdomain/protocol/value/limitsを扱いhost/serverへ依存しない。

## 公開操作 / event / 値
- extension methodsは`app.register`（strict operations配列）と`app.result`。eventは`app.call`。既存helloの8event予算に現在7+app.callで収める。
- 登録はrunごと、最大32operation。nameはASCII英数/`_.:-`1..64、重複禁止。descriptionは1..500 Unicode scalar/2000byte、制御文字/bidi制御無し。input_schemaはobject、各16KiB/全schema合計64KiB、登録全体128KiB/depth8/nodes4096。意味の解釈/入力検証は作者、serverは名前・型・上限と公開有無を検査する。
- app.callはUUID call_id、operation、params（object/encoded64KiB/depth8/nodes4096）、固定target（workspace/tab/pane/instance UUID、extension key、run UUIDと登録版）を持つ。targetはserverが現在bindingから作り、callerのowner/run入力を信じない。app.resultはcall_id/okとbounded result/error。result全体256KiB/depth16/nodes16384、作者errorは最大500scalar/2000byte、表示は文字列としてのみ扱う。
- SDKの当該event DTOはRust/Node同じ現shape/UUID/予算を個別strict検査する。Nodeは通常実Node>=24、Rustは別process。64bit整数はRust serde Value/Node exact JSON codecで保持する。HTTP結果の作者値は`result_json`のraw JSON文字列として返し、Vue/CLIで勝手にNumberへ潰さない。入力もnative bounded JSONでparseし旧JS number正規化をしない。
- 主/追加bindingが同一paneに複数あれば別instance。操作対象は実instanceへ一意に固定する。CLIのpane/tab/workspaceで複数instanceならIDを示して拒否し、`--instance`で絞る。display setの存在だけでは操作対象にしない。

## accepted callの寿命 / 最終配送
call journalは同sessionのknown operation UUIDとimmutable intentに固定し、同ID別intentをconflict、同intentは既知記録だけで再配送しない。queued+running/unknownを含み32、terminal保持5分、未終端をevictしない。作者値は最大256KiB×32のencoded budget、OS heap保証ではない。各sessionの送信20/s、1runの未終端8、deadlineは受付から30秒。過負荷は送信/保存前に非破壊拒否する。

状態はqueued→running→succeeded/rejected/uncertain、実effectはnone/enqueued/unknown。succeededは作者のok返答、作者ok falseはrejectedだがeffectはenqueuedで実行済部分があり得る。timeout/停止/target変化/接続断後に未実行と決めつけない。queued transport受付、実process stdin queueへの送信、作者完了を区別し、結果にdelivery段階を含める。

host OwnedEvent/ScopeMetaはDisplayとAppCallのtyped targetを持つ。AppCallのqueue受付後も最終transportの直前にRegistry→Source→App Modelでrun/操作登録版/instance/anchorと固定targetを検査し、各送信試行内でsend closureを最大一回呼ぶ。実try_send成功は当該eventの寿命で一回だけとし、その場でenqueuedを記録してqueueから外す。Fullは何もenqueueしていないので、有限queueに同じimmutable eventを保持し、既存pumpの進行待ちを使って受付から30秒のdeadlineまで再試行できる。再試行毎に同じ固定targetをRegistry→Source→App Modelで再検査し、現在の別targetへ置換しない。deadline/登録版/targetが失効すれば成功送信前に破棄する。Stale/Closedは未送信か不明の実記録で終端化する。作者の早い返答が最終send記録を追い越せない順序をmodelで保証する。現在のdisplay.action/closed経路を汎用JSON無検査へ緩めない。

app.resultは当該current run/同じcall_id/操作登録版/同じ固定binding/anchorにだけ適用する。古い結果・別run・二回目・閉じたtargetは拒否し、現在の別callへ転用しない。登録置換は公開versionを更新し、未送信callはstaleで終端、送信済callは古い登録版のまま当該結果だけを処理し、終端まで対応を保持する。登録置換だけで送信済処理を再送/取消したと偽らない。

accepted配送/deadline/journalはApp Broker ownerでcaller HTTP/CLI/dialog取消から独立。停止時もqueued/drop/active/timeout taskをjoinし、終端不明とcleanupを残す。弱いControllerLinkの破棄で未回収を成功扱いしない。

## API / CLI / UI owner
- UI readは`POST /api/v1/apps/catalog`、構成変更は`POST /api/v1/apps/change`、known結果は`POST /api/v1/apps/operation`。cookie/sessionと同sessionの実Soda-Connection-Id、bounded body、Host/Origin/query拒否を既存規範で守る。changeはcreate main app / add/remove/move view / set projectを厳密variantとし期待source_revisionを持つ。構成journalはcallsと別domainだが同じ32枠の上限へ数え、actual保存/effect/cleanupを返す。
- semantic一覧は`POST /api/v1/plugin-operations/list`、呼出は`.../call`、known結果は`.../operation`。current authenticated sessionを要求するがscreenであると仮定しない。CLIはSODA_SESSION/current TLSを使い実ConnectionGrantを捏造しない。callはknown UUIDを一度だけ送り202を受け、失われても同IDのreadのみ。ネットワーク障害でも生成したIDをJSON結果/エラーに含める。pane.sockへ追加しない。
- `sodactl plugin operations KEY (--pane|--tab|--workspace|--instance) UUID_PREFIX --url URL [--ca-file ABS]`、`plugin call KEY OP ... --params JSON [--operation-id UUID]`、`plugin operation UUID --url URL`を加える。各targetは一つ、一意な4文字以上のprefix、body/params budgetを事前検査。ローカルpackage管理は既存入口のまま。CLIはJSONのみ、任意schemaをshellへ評価しない。
- Vue AppClientがvisible/current workspace catalogを最大1実read/2秒、epoch/visibility/取消/実body回収で所有する。dialogが無くてもvisible appの状態は更新する。操作ownerはdialogの外にknown ID/immutable intentを最大32保持し、累計30回×2秒で結果だけ自動read、その後は手動readのみ。既存DisplayOperationsと二重mutation/異種journal混同をしない。

## Vue表示 / 操作 / focus
headerに「アプリ/ビュー」。native modal dialogで現在workspace/対象/明示projectを示し、main appを新tabへ開くか、宣言追加viewのtarget/配置をradio/selectで選ぶ。project変更も現在値/新値→確認→一確定。候補無し/許可待ち/停止/対象不一致は理由を表示する。構成変更の明示確認はキャンセルを初期focusとし、閉じる/Escapeは未送信選択だけを捨てる。late成功時に既に別tab/paneへ移った利用者を元へ戻さない。

terminal Client.viewへ渡すのは実terminal paneだけ、DisplayClient.viewへは表示に必要な実anchor paneを含める。app primaryには現在run/主display名（狭幅で宣言mobile名があればそれ）と完全一致する面だけを一つmountし、一般panel/bandから重複除外する。対応面未提供/format-kind不適合/停止/禁止を本文として表示し、TerminalPaneへ落とさない。選ばれていない面にはrendererをattachしないので本文fetch/readyを始めない。作者の表示名が別owner/scope/runなら採用しない。

追加viewもUUID instance由来display名/現在anchor/owner runに一致する面だけを一度mountする。panel placementはleft/right/top/bottom/float、bandはband-top/band-bottomへ。kind不一致は理由付き未提供。floatはpane/tab内の固定枠で表示し、このworkでは自由移動/resizeを提供しない。tab targetはtab領域、pane targetは指定pane領域に置く。追加/削除/配置変更は明示操作で、作者setでは位置を変更しない。

主表示/追加viewのFrameHost/DisplayClient/DisplayFocusは既存actual資源ownerを使い、二重attach/本文保持/frame ready偽装を作らない。main app閉鎖はpane/tabの実閉鎖、追加view閉鎖はinstance removeとする。消したbindingの作者faceは現在Source同期/共通回収経路で閉じ、closed表示を古いeventで復活させない。既存一般displayのlocal disclosureとdismissは維持する。

APG/HTML dialogとPJ規範はresearch UI表の一次資料を採用。初期heading/内部Tab循環/確認cancel/生存opener復帰、back時の元選択control、epoch/current宣言変更時はlive headingへ世代付き復帰。modal/表示内のkey/wheel/pasteはPTYへ漏らさず、scriptは従来のtrusted engage/cooldown/Escapeだけ。未engaged/hidden/版変更/回収のlate focusを許さない。

## 検証 / 手順 / 残範囲
pure現在DTO/domain/limitsと所有IO/Source/publication/最終send/登録置換/返答/期限を子で検証。親は実Rust/Node SDKとprivate state/実認証API/current grant/実CLI/served Vueでapp作成/追加/操作/保存再起動/停止/回収/無PTYと既存全browser/恒久smokeを検証する。負対照は一保護/実build/指定FAILED/exact復元、parallel edit/build/reviewを重ねない。各重要task/cross/fresh finalと修正再reviewを省かない。新app入口を恒久smokeへ追加し、全体testを理由なく二重に流さない。

## 受け入れ基準との対応
- AC1: real catalog/現在decl・scope/project/target/配置とconflictの入力で確認する。
- AC2: real保存/再起動とHub/Registry/Doc、実PID/FD・instance UUID/current bindings、旧run/別scope/late IOで確認する。
- AC3: served Vue main/追加/停止/禁止・現在本文と既存terminal/displayで確認する。
- AC4: real Rust/Node app.register/call/result、認証APIと実CLIの対象解決/未公開/偽resultで確認する。
- AC5: actual caller drop/切断/期限/停止/target変更/登録置換・早い/遅いresult、known ID/no replay/実effectで確認する。
- AC6: selected encoded byte/node/depth/数/queue/rate/保持と実slow peer・ログの非漏洩で確認する。
- AC7: 子単独と親全結合、negative/exact/committed外部smoke/独立点検/手順と残nativeを入力に判定する。
- AC-I1: app/view selector/取消/実追加と閉鎖を実DOMで確認する。
- AC-I2: current版確認・変化・一確定/結果不明の入力で確認する。
- AC-I3: real keyboardのみで入口→選択→確定/取消→結果→戻るを通す。
- AC-I4: 実DOM focus/世代/生存opener/late結果で確認する。
- AC-I5: real PTY/IME/paste/wheel/複数pane/zoom/狭幅を用い既存所有を確認する。
