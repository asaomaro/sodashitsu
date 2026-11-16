# 決定記録

## D1: 凍結したVue consumerを直列8taskで実装し、全SDK/API結合の受入は親で閉じる
- 背景: 01core/02runtime/03rendererはreview済み。04は親design/architectureでcurrent client/表示面/設定dialog/focusとSDK例・手順を所有する。子の下に再分割しない。
- 決定: full/autonomousでT1〜T7をrootが直列実装・重要taskcheck・local commitする。T8はtest/review/cross/fresh final/外部起動確認だけの確認taskで、coding承認時に未チェックでよい（task_checksへ加算しない）。途中push/PR無し、確認不要なら親統合へ自動前進。
- 検証境界: Client純粋protocol/transport、DisplayClientの所有とDOM部品はstrictな現在DTO/非権限fixtureで単独確認する。部品を実browserへmountし03のnative配信固定page/portを使っても、契約mockの本文/設定をactual server認可・保存の受入と称しない。実Rust/Node SDK→nativeAPI/current real grant/content/frame.ready→served Vueの全結合・既存全browser/全smokeは親T5で一度実行する。T7でその実行可能な入口を用意する。
- 影響: current native schemaへ直接接続し、alias/旧reader/Node初回引継ぎ/固定screen許可を置かない。script capabilityは実consumerのengage/focus防御と標準source対応が揃ってから広告し、未結線時を成功で隠さない。

## D2: 接続と本文/描画/操作結果のownerを分け、既存PTYの順序を保つ
- 背景: 現Clientは一つのphysical WS/epoch、ordered receive、PTY ACK/input/visible/run所有を持ち、httpはbounded JSON専用。新display eventでordered receive内のHTTP/WS replyを待つとACK期限/応答を自己阻害する。
- 決定: Clientが現在WS/実connection header/HTTP transportを所有し、DisplayClientが現在subscription/visible target/finite fetch2/frame generationを所有する。metadata反映または現portへのhandoff後にだけ即ACK、本文fetch/ready RPC/作者実行はordered receive外へ渡す。各subscription置換/phase/版/たたみ/closeでbody/port/旧callbackを失効させる。
- 操作: known operation IDを送信前に生成し、完全intentはローカルで固定する。accepted/不明後は結果readだけ、再送しない。設定の累計30回×2秒pollはdialog close/reopen/connection変化でもresetせず、閉じてもownerを保持。手動read/不明表示を用意する。上限32で未完了結果を黙って捨てない。
- 影響: bodyはraw UTF8/2MiBとid/version/byte headersを検査し、global2はreaderの実消費/取消まで保持する。TerminalPaneのrun key/ref/resize/IME入力所有を替えない。script bridgeの自己申告は認可に使わず、実親DOMのfocusとユーザーgestureを観測する。

## D3: 現在wireと操作結果を別のstrict consumer型として定義する
- 背景: 02のmetadata/epoch/subscriptionはUUID、data_jsonだけがnative exact integer文字列。settingsの実完了はuncertainでもerror/effect/cleanup/preferences結果を持ち、旧extension管理recordと異なる。
- 決定: new displays.tsに現在DTO/strict parser/target/intent→REST bodyを定義し、frame action parserの8KiB string fieldsを再利用する。mainの数値型を緩めずdata_jsonは文字列のまま。queued/running/中断unknownと実完了unknownを区別し、caller-known IDと現在kindへ結果を照合できる形にする。
- 検証: pure49件/typecheck成功、7保護（title scalar/duplicate target/data bytes/epoch UUID/実effect/caller-known ID/完了unknown）を個別変異→現物再transform指定FAILED/raw/exactSHA復元後49件成功。T1 delegated taskcheck指摘0。新DTOはまだClientへ結線せずT2で一度に接続する。
- 影響: unplanned_lookups=0。sourceは現在Rust model/types/view/delivery/journal/settings/mutationsと照合し、old schema/alias/default rescue無し。

## D4: transportは一度parse/同期handoff後ACKと実read取消までの2枠を所有する
- 背景: data eventのidはdisplay UUIDなので既存reply整数id判定より前にdisplay familyを区別する必要がある。単純に旧packet(raw)の前で再parseすると全PTYも二重parseになり、循環importでcodecを結ぶ必要もない。
- 決定: protocolのpacketValueを抽出し、Clientは一度だけbounded JSONをparseしてdisplay/既存familyの厳密検査へ分岐する。既存PTYのsafe integer/FRAME上限は維持。display consumerは同期booleanを返し、metadata適用/currentport handoff又は既知stale消費後trueのときだけcaptured subscription/messageへ即ACKする（HTTP/readyRPC/作者完了をawaitしない）。subscribe/frameは既存control queue32/80msを再利用する。
- 本文: Clientが全pane/新旧connection generationで実read/cancel ownerを2枠まで保持する。clearはabortだけで枠を戻さず、fetch結果/reader.cancel完了後に回収。raw UTF8/2MiB/Content-LengthとSoda byte/id/version/no-store/nosniffを照合し、epoch/phase/abortを受取前・chunkごと検査する。
- 操作: 同session cookie＋実welcome connection IDだけを使う。known ID/native intentを一度送信し、mutationのlate replyはunknown、readのlate replyはstale。結果ID/kind/実effectを照合し、再送しない。
- 検証: 新transport23＋旧protocol/client/T1=156 unique/typecheck成功。11保護（同期handoff、実2枠/実cancel待ち、旧readcontext、version/実byte/UTF8、connection header/late mutation/resultID、一度parse）を個別変異→現物再transform指定FAILED/exactSHA復元後156件成功。T2 delegated taskcheck指摘0。全て単独fakeEnv契約で、actual server認可/SDK/served Vue結合は親へ残す。
- 影響: unplanned_lookups=0。raw bodyはT3でvisible/current frameへ結び、close RPCのBusy/失敗でserver preparedを残さないため必要なら最新subscriptionを再登録する。resource再登録とauthor mutation replayを混同しない。T4以降でcurrent clientをmain bundle/実Vueへ結線する。

## D5: current view ownerは2 pipeline/直列resource/受信順commitとknown ID観測を所有する
- 背景: T3単独producerを作り、T2 Clientと組み合わせたvalid順序（reply直後にmetadata/dataが既にqueueにある）でmetadata消失とready前dataの2件を実FAILEDとして捕捉した。Promise完了後のstate commitではordered consumerの後続通知へ間に合わない。rawはt3-before-fix-reply-order.log/t3-before-fix-ready-reply-order.log。
- 決定: Client Pending.applyの同期receipt接点を追加し、subscribe ID/current epoch/revisionとready ACK→一renderを実reply受信中に確定する。HTTP/ready RPC/作者実行の完了をordered consumer内で待たず、body/blankが揃った現在slotだけをportへ渡す。wire/許可は変更しない。T2の当初想定より深いreply producer接点の変更をunplanned_lookups1として数える。
- 所有: DisplayClientはvisible/capability/subscription/世代/UUID renderer instance、最大2のbody→blank→ready/render pipelineを保持し、取消された実read/ready RPCが終わるまで枠を戻さない。本文はprivate slotだけ、parent retained bodyはpipeline2×2MiB以下でauthor port受付後に破棄する。pane/版/phase/たたみ/旧callbackをfenceし、同targetのready→closed→replacement readyを直列化する。close失敗は旧resource drain後に最新subscriptionを一度再登録し、author mutationを再送しない。
- 失敗: fetch/busyはlocal観測で他画面のfaceを閉じず、明示readonly retry可能。actual frame failed/navigation/timeoutは固定reportをknown IDで一度送り、同版を抑止する。server閉鎖結果/現在metadataの不在や新版が確認できれば履歴を回収。未確認failed版は最大64、超過は追加描画をfail closedする（任意scriptのhard OS heap/CPU保証ではない）。dismiss intentの送信だけで消去成功を発明せず、server metadataで閉鎖を反映する。
- 操作: DisplayOperationsはApp lifetime、immutable intent/caller-known UUID/最大32/未完了不evict。mutationを一度だけ送信し、累計30回×2秒result read、再接続やdialog reopenでresetしない。not_foundは未実行の証明ではなくknown IDを保持しmanual readへ。actual completed uncertain/effect/cleanupも保持する。
- 終了: current window/ports/body cancelを即開始し、同一dispose promiseで実pipeline/server RPCとunsubscribe結果までjoinする。独立consumerの解除失敗はrejectし、Appはphysical Clientも閉じる。operation storeのdisposeはUI観測停止だけでserver accepted IO取消ではない。
- 検証: manager14/operations11とreal Client+manager queued-reply1を追加し、旧protocol/client/T1/T2と合わせ182 unique/typecheck成功。17保護を一つずつ現物再transform→指定FAILED/raw/exact SHA復元し、復元後182件を再成功。T3 delegated taskcheckは指摘0。initial negativeの3ケースはfixture gateがassert失敗後に残ってcleanup timeoutも出たため原rawを保存し、dispose開始後にvalid fixture gateを必ず解放するteardownへ訂正、全17を再確認した（製品の成功stubではない）。単独契約でactual native API/SDK/served Vue全結合を代弁しない。

## D6: 静的Vue部品はterminal widgetと現在frame instanceを別々に所有する
- 背景: 表示面の本文/操作結果の更新でTerminalPaneや同版frameを再生成すると、端末の入力・IME・focusや作者の状態を失う。
- 決定: 既存TerminalPaneのrun key/refを維持し、その親の安定したterminal列と、右panel/上bandを分ける。面はface ID、実frameだけをownerのinstance UUIDでkeyにする。local collapseでrealmを閉じ、再表示はcurrent bodyを読み直す。題/owner/scope/run短縮IDとnative disclosure、明示dismiss、local body failureだけのreadonly retryを出す。dismiss送信だけでは面を消さない。
- 入力: blocked時は親の操作buttonを無効化し、frame containerをinertにしてaction callbackも拒否する。新set/版更新はfocusしない。script capabilityは引き続きfalse（T5未完了）。狭い分割も対象にするためviewportではなくpane containerの420px境界で縦並び/scrollへ切り替える。
- 結線: Appの実Client hooks→App lifetime DisplayClient→PaneView/FrameHost。metadata/frame RPC/dataはT2/T3の現在transportを使い、表示部品に成功stubや別認可を作らない。App終了はmanager joinとphysical Client disposeをともに開始する。購読失敗は固定UI文言で知らせる。
- 検証: 新4 browserはreal Vue/FrameHost/DisplayClientと現在native固定pageを通す部品契約。transportは明示fakeで、actual native認可/SDK/served App全結合を代弁しない。現物Vue/TS/CSSを試験毎にViteでcompileし、実DOM/keyboard/iframe/入力要素同一性/位置を確認する。既存protocol/owner/transport98件とtypecheck/build成功。8保護を個別変異→現物compile→指定FAILED→exact byte/SHA復元。最初のdisclosure負対照が通ったrawを保存し、expanded=trueの初期/再表示検査を加え、全8を再実施した。これは製品変更ではなく試験の不足の訂正。
- 影響: unplanned_lookups=0。配信app assetsはbuild済み、現在Rust binaryを再build。scriptのengage/focus/cooldownは次T5、設定はT6、全結合は親へ残す。terminal入力/IMEの全既存browserは親統合で一度実行する。

- D6追記（T4 R1後）: 独立点検で120px paneの端末切り落としと、狭幅panel無しでも220pxへ縮む2件を受けた。terminal列min-height0、has-display-panels付きの狭幅だけ縦積み/fixed高へ最小修正。新2browserは変更前実FAILED、個別修正巻戻し各FAILED/exact SHA復元。T4は6browser/10負対照となる。既存8負対照のSHAは修正前の当該version、追加2は修正後CSSのSHAで各actual compileを記録する。

## D7: script focusは実DOMと現在gesture/lifetimeで所有し、pane cooldownを有界保持する
- 背景: 作者bridgeの申告をfocus認可にせず、初期未engage/明示操作/Escape/旧callback/hidden/blockedを実DOMで制御する必要がある。opaque子間の移動では親通知だけに頼れず、parent iframeへ戻すだけでは静的フォームの入力位置が戻らない実FAILEDも捕捉した。
- 決定: App lifetime DisplayFocusをprovideし、script FrameHostごとのleaseで明示trusted gesture後だけengageする。初期overlay/inert/tab-1、current entry/世代/visible/blockedのmicrotask fence、parent actual activeElementによる無断移動の復帰、trusted Escape時だけlive head復帰を実装。実IntersectionObserverで画面外の面を非engage/非監視にし、phase/版/closeの既存owner回収でfocus leaseも閉じる。
- 監視: parent focus/blurの通知と、子ウィンドウがactual focusを持つ間だけ最大1個/250msの補助timerを使う。面がない/親要素へ戻った/非表示なら連続timerを持たず、disposeでlistener/timerを回収。parent通知を抑えたfixtureでもactual child Window.focus→以前のstatic Windowへの復帰を実DOMで確認する。作者messageをfocus根拠にしない。
- 予算: monotonic clockでpaneごと60秒3回→script閉鎖/5分cooldown。版/faceの差し替えで解除せず、履歴64pane/各最大3記録、満杯なら未確認履歴をevictせず5分の追加script拒否へfail closed。期限後の新setを受けられる。硬いOS heap/CPU上限ではない。
- 追加接点: actual static childの入力位置復帰にmountStaticがrootの最後のfocused elementを保持し、そのwindowがactual focusを取り戻してbodyを向いている時だけnative focusで戻す。新render/旧閉鎖でfocusせず、closeで参照/listenerを消す。親側では旧frameの不在/新版をfenceする。T5の当初想定より深いstatic側focus producerを探索したためunplanned_lookups1を追加（子累計2）。wire/許可/新protocolは追加しない。
- 能力: current focus/engage consumerが揃ったのでAppはstandard reviver source対応時だけscript_html能力を広告する。serverの拡張allowと現在preferences既定falseの二条件は維持し、client能力だけではscriptを許可しない。
- 検証: policy3新unit＋旧manager14/static7=24、現在Vue部品11＋関連旧static frame3=14browser/typecheck/build/native release成功。10個のpolicy/gesture/actual DOM/Escape/viewport/hidden/fallback保護は個別source変異→actual transform/fixture compile→指定FAILED/exact SHA復元。静的child入力位置復帰の1保護はfixed pageとrelease native binaryを実際に両状態でrebuild→指定FAILED→全dist/source exact復元/rebuild。合計11成功負対照。blockedの単独disengage判定を外した試行は他のinert/actual DOM防御により通ったため、rawをt5-redundant-blocked-guard.logへ保存し成功負対照に数えない。復元後14browser/typecheck再成功。
- 境界: 全て部品契約/現在public frameを使用し、actual SDK/API認可/served App全結合やOS最小化を受入済みにしない。hidden信号はfixture制御、inertを意図的に外した実DOMguard試験はその前提を明記。正式親統合とT6設定は未完了。

## D8: 表示設定と全known IDの結果をnative dialog/共有statusへ接続する
- 背景: settingsは現在版/値の確認後だけ一度送信する。表示面が消えた後もaccepted IDと結果の観測を失わず、設定の保存と実際のeffect/回収失敗/不明を混同できない。
- 決定: App header「表示設定」/managementOpenへnative dialogを結線し、現在preferencesのstrict read→checkbox→確認→確定だけを許す。取り消し/Escape/close/phase変更で未確定内容を捨て、read generation/actual client epochで遅い応答を拒否する。submit時にも現在epoch/版/確認値を照合。結果が届くまで待ってから送信を繰り返す方式にはしない。
- 所有: accepted intentは既存App lifetime DisplayOperationsに任せ、dialog closeでdispose/再送/照会回数resetをしない。全最大32件のface/settings結果をdialogから観測でき、面が消えてもknown ID/actual resultを保持する。累計30回×2秒後はmanual readonly resultだけ。manual read失敗もcatchしてUIへ表示する。
- 表示: DisplayOperationStatusを共有し、status/effect/記録されたpreferences/変更有無/cleanup/error/known ID/自動照会回数を落とさない。action enqueuedは実行完了と呼ばない。resultにpreferencesがあるだけで保存成功とせず、effect appliedの時だけ「保存した」、none/unknownなら「結果に記録された」とする。新nativeプロファイルのrejected/unknownを使い、修正前2named FAILEDと条件巻戻しnegativeを保存した。
- 入力: heading初期focus、Tab/Shift+Tabの内部循環、取り消し後の確認入口/close時の生存opener復帰。key/paste/wheelの通知をdialog境界で止め、AppのmanagementOpenでPTY/display入力を止める。source/confirmが消えた時だけlive headingへ戻し、遅いIOで現在のfocusを奪わない。
- 追加接点: T4 Surfaceの既存inline結果表示を共有statusへ接続し、late readonly readの例外も固定UIへ扱う。当初T6アンカーより広いSurface接点を扱ったためunplanned_lookups1を追加（子累計3）。新source/SDK/wire/認可は増やさない。
- 検証: 新13＋旧UI11=24 browser、current Vue typecheck/build成功。14保護（確認/epoch/read lifetime/accepted owner/no replay/actual effect/cleanup/enqueued/key/paste/wheel/readonly result/cumulative30/保存label）を個別変異→実Vue/TS/CSS compile→指定FAILED→exact SHA復元し、復元後24成功。単独fixtureの初期errorにnative journalに無いoutcome_unknownを置いた1試行はstrict codecで拒否されたためrawを保存し、fixtureを現在persistence_failedへ訂正した。製品parserのalias/fallbackは作っていない。
- 境界: controlled contract transport/native public frameを使う。controlled paste/wheel通知の境界試験はactual OS clipboard/PTY漏れの証明ではなく、actual current connection grant/SDK/served App結合と既存全browserは親へ残す。実OS/正式資源/残native全体を完了扱いしない。

- D8追記（T6 R1後）: 独立点検でepoch不一致後のfocusと中間幅header clippingの2shouldを受けた。submit/ask前の確認破棄時だけlive headingへ戻す世代付き処理を加え、headerを常時wrapへ最小修正。元の24にserved headerとask前epochの2回帰を加え26 browser成功。served headerは隔離serverのactual App/login/現在settings read/開閉だけを確認し、SDK/作者renderer全結合を代弁しない。変更前3named FAILED、各保護巻戻し3追加negativeを記録し合計17成功負対照。headerはVue/main assetsとrelease nativeをmutant/restore両方でrebuildし、全dist/source exact復元後、追加3browser成功。既存14のmanifestはR1前の各source、追加3はR1修正後の各sourceのSHAとして区別する。

## D9: 現在SDK通知の不一致を直し、実作者の結合入口を親へ用意する
- 背景: 実stdioの表示例を接続すると、現在hostのdisplay.closed（paneId/displayId/version/name/reason/at）を両SDKの古いpaneId/name/reason/at限定codecが拒否した。action側も対象/operationId/shape/dataの検査が不足していた。現在host ports.rs/core wire/typesをrootが直読し、両SDKの変更前4テスト中3件ずつのnamed FAILEDを保存した。
- 決定: 古い通知形式は廃止し、現在closed/actionのexact keys/UUID/name/action/at/理由列挙/string map64項目・key64scalar/data8KiBを検査する。大きな値もoutbound符号化へ回す前に拒否し、host入力の違反をProtocolとして扱う。旧shape/alias/固定成功/fallbackは作らない。T7の当初アンカーより深い両SDK codecを探索したためunplanned_lookups1（子累計4）とAC1対応を追加した。
- 例: Rust/Nodeとも現在ext.panesから最初のpaneを選び、静的panel/band・action・現在features確認・script set・実作者起動後のsend・closeを扱う。old closedのid/versionで新しいscript targetを消さない。Rust u64/Node BigIntを標準JSON整数で送り、queuedは実行完了と呼ばない。禁止中は作者の静的表示を更新し、実処理を画面で観測できるようにした。
- 単独検証: Rust SDK全30、Node SDK全43（既存native JSON codec interop含む）、両実processのstdio/SDK表示例2=75 unique成功。現在通知の新8テストは両全体suiteに含む。12保護（両言語の現在closed形/operation UUID/JSON data bytes/理由/target UUID、両例のversion寿命）を個別変異→actual cargo/Node load・必要なexample rebuild→指定FAILED→exact SHA復元。復元後、新8 unitと例2を成功させた。既存単独suiteの再実行分を重複加算しない。
- 親入口: real Rust/Node SDK→actual server/current browser connection/body/server ready→served Vue/actual author JSのE2E3件を追加した。static/script・u64・変更時のrealm/focus保持・reconnect・policy off/明示new set・registration allow・actual PTY入力前後/設定中の非漏洩を観測する。childはtypecheck/discoveryまでで実行せず、親が既存全browserと一度まとめて実行する。
- 恒久smoke: 既存21本は残し22本目--displayを追加。現在core/server display単独と実例のfake peer契約を担当し、actual renderer/author全結合は--webが担当する。--webはcurrent Rust表示例をbuildし明示SODA_TEST_DISPLAY_BINで渡す。Node24以上が現在SDKの前提で、実行バイナリを選ぶ（手元system Node20の救済/polyfillはしない）。source build/stdin例/syntax/discoveryの範囲を超える新smoke全実行は親へ残す。
- 文書: 新display.mdに現在UI/SDK、camel入力とsnake metadata、二条件/既定false、readonly結果観測、予算、安全の限界を記述。READMEの古いVue未実装記述を現在状態へ直し、両SDK手順からリンク。高度配置/CLI/TUI/他OS/正式資源/残T7以降は未完了を維持する。

- D9追記（T7 R1後）: 親向けpolicy確認を、今回UIへ発行されたsettings操作IDの行の「完了」「反映済み」「値」へ限定し、過去の同値履歴で保存を完了扱いしない。test helperをdisplay-policy.tsへ分離し、旧同値成功行＋遅い新行のcontrolled DOM回帰1件を追加。ID条件を外して旧行へ戻す1変異は指定FAILED、exact復元後成功。これによりT7単独はSDK75＋helper1=76 unique、成功負対照13。実SDK/Native/served Vue E2E3は引き続き親実行まで保留。DOM上限の説明も静的sanitizeだけと明記し、任意scriptのDOM/CPU/heap上限とはしない。今回の修正はhelper/試験/文書だけで、SDK product sourceはR1から不変更。

## D10: crossで捕捉したlocal開閉の版更新リセットを追加修正T9で解消する
- 背景: T7 SDK例は同じ面へのsetで本文versionを更新する。T3のlocal開閉mapがbody target key（id/version）を使っていたため、T4 UIでは利用者の選択が作者の初期collapsedに戻り、閉じた面もbody/frameを作り直すcross不整合を受けた。
- 決定: 現在面の寿命を表すUUID idにlocal選択を結び、body/RPC/portのversion fenceと別にする。明示選択だけをoverrideとし、現在面集合から消えれば回収、新idなら作者の初期値へ戻す。max64の有限mapは維持する。
- 影響: 同じ凍結scopeの実装欠陥修正であり新feature/旧互換/再分割ではない。T9をcoding修正として追加しACと既知アンカーを明記、T8確認はT9へ依存。重要taskcheck/local commit後にcross R2を行う。親のactual SDK/served Vue結合と正式資源/他OS/残nativeは未完了を維持する。

## D11: 親のslow consumer統合退行をT10で修正する
- 背景: 初回外部全22smokeは16入口成功後、web100件で98pass/2fail。既存のblocked terminal tail/hidden statusのpane_unsubscribeが送信されない。display controlが従来の「送信＋reply完了」直列tailを占有するため、遅い受信でdisplay replyが止まるとPTY回収要求を送れない。
- 決定: 共通80ms送信ペースと32queued+inflight保留上限は維持し、display2種だけ送信完了後にtailを解放する。request/replyの所有・5秒timeout/no replay/epoch・同期applyは維持する。非display controlの旧順序は維持。新queue/無限並列/固定成功を導入しない。
- 差し戻し: 親testのrawを保存してsent_back、04のreview/test/codingを逆順unapproveしてcoding再開。T10を同凍結scope内のintegration欠陥修正として追加。crossは既に上限2回を消化した記録を維持し、T10独立taskcheckとfresh final修正再review/親統合最終reviewで横断影響を確認する。AC/未検証範囲は拡大しない。
- 再検証: shared Client変更のためbrowser全100を再実行する。全22のうち不変更Rust処理の既成功16入口は生出力を再利用し、未成功web以後の6入口を新committed外部worktreeで受入する。理由なく全22を再実行しない。
