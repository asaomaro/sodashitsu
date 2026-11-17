# 決定記録

## D1: current Vue consumerを八つの直列taskへ分解する
- 背景: 親の05境界はAppClient/accepted owner、main/追加ViewHost、selector/project/dialog/focusと親の実SDK結合入口。01〜04は独立review済み。
- 決定: current値/API、catalog所有、accepted操作所有、単独表示、選択確認dialog、App全結線、親試験入口、正式確認の順に進む。単層の既存子を再分割しない。T1〜T6は状態/protocol/所有/focusに関わる重要taskcheck、T7のテスト入口/文書だけはcrossへまとめる。T8はtest/reviewで消化する。
- 理由 / 代替案: backendのcurrent DTO、実ConnectionGrant、既存DisplayClient/FrameHost/DisplayFocusへ直接接続し、別台帳/ダミーgrant/旧readerを作らない。root実装/一次照合、重要taskcheck/cross/fresh final/修正再review、各task local commit、途中push無し。
- 影響: 子は単独Vue契約と既存browser回帰、親が実SDK/native Authority/API/CLI/servedVue全結合/全恒久smokeを受入。上位native全移行の未完scopeを維持。

## D2: T1はcurrent API値と実Clientの接続/本文所有を直結する
- 背景: generic protocol.parseJSONはouter duplicate keyを検出せず、display-frameのexact JSON checkerは64KiB/d8/n4096固定。catalog512KiBと既知結果/構成の現在型には別budgetが必要。
- 決定: apps.tsで現在のcatalog/宣言/instance/7構成variant/operation/PublicOperationsをstrict検査し、有限標準JSON grammar/decoded duplicate/UTF8/byte/depth/node検査を行う。公開操作paramsはraw入力を検証後そのままJSON object位置へ埋め込み、u64をNumberへ変換して再serializeしない。schema/result_jsonも元の文字列を保つ。
- 理由 / 代替案: backendのcurrent値を直接consumeし、旧reader/仮grant/Entry永続shadowを作らない。Clientは実welcomeから保持したconnectionをUI構成のread/change/knownだけへ付け、semanticはsessionのみ。epoch/current ID、単一JSON content-type/expected status/宣言・累積本文上限とcancelを確認する。generic HTTPの拒否bodyもcancelして所有を閉じる。
- 影響: apps9＋Client61=70selected unique（new15含む）、typecheck pass、7single-policy negativeの実Vitest transform/指定FAIL・AssertionError/bytes SHA exact復元→再70pass。HTTP/client fixtureはtransport契約でありreal server grantの受入と呼ばない。初回TS narrowing/targets型のcompile rawを保持して修正。追加探索2: 既存Client試験の実ファイル/fixture確認、producer実保存結果/Outcomeのアンカー補完。単独表示/owner/UI/実served結合は後続/親。

## D3: T2は一つのactual readを取り消した後もsettlementまで所有する
- 背景: visible/current catalogが必要だが、workspace/接続/Source変更時のreadを放棄して新しいreadを重ねると取得数/本文所有が上限を外れ、古い宣言で確認できてしまう。
- 決定: AppClientはcurrent catalog一つとread一つ、revision/実Client generation/workspace/visibleのstampを所有する。開始時刻はmonotonic clockで記録し、refresh/reconnect/切替でも実read開始2秒間隔を縮めない。取り消したreadはsettlementまで保持してから次へ進み、get時も実phase/generationを照合する。hidden/disposeにidle timerを残さず、disposeは全readをjoinする。
- 理由 / 代替案: body/宣言を別永続台帳へ複製せず、公開getterの現在値はtyped copyとして渡す。実host epoch内のrevision後退/別workspaceを拒否し、診断は固定reasonだけ。失効した結果は型clone前に捨てる。時計注入/transportは単独試験用契約で、productionは実Clientとperformance.nowを使う。
- 影響: fake clock/late transport契約8unique pass、5single-policy negativeの実Vitest transform/指定FAIL・AssertionError/exact SHA復元→再8pass、typecheck pass。追加探索0（累計2）。実visible条件とSourceのinvalidate呼出はT6、実HTTP/bodyの全結合は親へ残す。

## D4: T3はaccepted intentとread-only観測をdialog外で所有する
- 背景: dialog取消/再接続/認証変更でmutationを再送したり、受付後のHTTP失敗を未実行とすると実効果を誤る。親D4でruntimeのqueue受付後CallerGrant再検査を確認した。
- 決定: AppOperationsはcaller-known UUID/typed immutable intentを一度transportへ渡し、最大32記録/同時job32を所有する。自動結果readは各ID累計30回×2秒、その後manualのみ。実Client generationとlocal接続世代でlate responseを捨て、reconnectはreadだけ再開する。実record/実effectと、試行後の失敗によるunknownを区別し、HTTP codeだけでnoneにしない。
- 理由 / 代替案: 記録の結果domain/UUIDとconfig成功outcomeをintentへ照合。current recordはflatなtyped copyで返し、opaque JSONを表示更新のたびに再parseしない。logoutはprivate UI historyを消すが未完jobを実settlementまで追跡し、認証再開で32を超えるjobを作らない。disposeもread/送信をjoinし、server処理取消とは呼ばない。
- 影響: 単独transport/clock契約13unique、7single-policy negative/実Vitest transform/指定FAIL・AssertionError/bytes SHA exact復元→再13pass、typecheck pass。追加探索1（親D4の受付後Journal.getとCLI分類の横断producer照合）、累計3。実dialog寿命/visible/keyboard/served Vueは後続/親。CLIの同じ分類は親T6の未解決結合項目として維持。

## D5: app/viewの現在参照だけを既存frameへ投影する
- 背景: mainのdesktop/mobileと追加UUID32表示を通常面でも描画すると二重所有になる。
- 決定: app-viewsで実workspace/tab/pane/binding/key/run/nameとkindを照合し、未選択main名・全追加view名を通常面から除外する。inactive/unknown mainでは一般面も閉じ、既存DisplayFrame/FrameHost/DisplayFocusの一leaseを使う。閉じるボタンはbinding閉鎖要求をemitしdisplay dismissは発行しない。
- 理由 / 代替案: 本文やEntryのshadowを持たず、current catalogと永続bindingを消費するだけにする。7配置はCSS固定regionとし自由D&D/resizeを加えない。既知の不許可/停止/読み込み失敗は理由を示し、不明な未提供理由は推測しない。
- 影響: T4はpure projection 5unit/実DOM4契約試験と4selected negativeを追加。fake transportは認証受入と区別し、実SDK/API/servedVue結合は親T6へ残す。新fixtureと既存PlaywrightのtestMatch登録はT4 browser起動に必要な範囲で、追加探索0。

## D6: dialogは未送信選択と取り消せる公開操作一覧readだけを所有する
- 背景: 表示候補の現在版と実接続世代を確認し、modal取消で変更やaccepted ownerを失わない入口が必要。
- 決定: AppManagerはnamed native dialog、heading/Tab循環/確認cancel初期focus/生存opener復帰を持ち、Source/catalog/current選択/実epoch変化で未送信確認を破棄する。create/add/remove/move/project/公開操作をtyped intentとして一度だけ外部AppOperationsへ渡す。schema/resultをtextで示しraw paramsを保持する。公開操作一覧readは一つをsettlementまで所有し、取消とlate generation/target/runの照合を行う。
- 理由 / 代替案: AppClientはVue非依存ownerなので、compositionから明示revisionを渡して現在getterを再評価する。最初のDOM試験でこの反応性接続不足を検出し修正した。暗黙labelのselectはoption名がaccessible nameへ混ざるため明示for/idにした。accepted操作はdialog閉鎖時に捨てず、結果表示だけがreadonly known readを要求する。
- 影響: T4の4DOMにT5の7DOMを追加（合計11unique）。current確認/取消/実行/保持/u64/late read/モーダル境界/Source変化/invalid params/狭幅を確認。4selected negativeは実SFC再buildと指定Playwright expect失敗、exact SHA復元。最初のmodal境界negativeは構文失敗となり未計上、正しい単一境界除去へ直して実expect失敗を採用。追加探索0、累計3。実App compositionはT6、実SDK/authority結合は親へ残す。

## D7: pending公開操作readも現在stamp変更で失効する
- 背景: T5 R1で、一覧取得中のstamp変更が案内とcancelへ接続されないshouldを検出。
- 決定: pending readingもstamp watchへ含めてcancelし、実settlementまでone-read所有を保ったまま再選択を案内する。
- 理由 / 代替案: late結果を捨てるだけでは取得中の表示が残るため、利用者が見る現在状態も更新する。
- 影響: pending current epochのDOM回帰1と単一保護除去negativeを追加しexact SHA復元・positive/typecheck・R2ゼロ。T5新規8、T4込み12unique DOM、negative5（D6の件数から各1増加）。

## D8: App compositionはterminal購読とdisplay anchorを分離する
- 背景: appにはPTYがなく、tab-target viewはzoomで隠れたpaneをanchorに持てる。ordinary closeはapp状態変更をguardするため専用APIが必要。
- 決定: Appは実Client/AppClient/AppOperationsを所有し、visible app/view/selector/guarded closeだけcatalogを取得する。document hidden/切断/認証変更/disposeを接続し、Source publishで現在catalogを失効する。terminal購読/resizeはterminalだけ、display購読はvisible paneとtab-view anchorの和集合。main/view表示は既存ownerを共有し通常面から重複を除く。pane/tab閉鎖はcurrent source revision/実epochを確認してaccepted app構成ownerへ一送信する。
- 理由 / 代替案: workspace全削除には現在app providerが無いためapp/viewがある間はボタンを無効にし、先に閉じる案内を付ける。汎用削除へ迂回しない。view閉鎖は現在対象/epochを保持し、catalog取得後の生存dialogだけへ確認を渡す。create結果で別選択を奪わず新tabは既存タブ入口から選ぶ。幅観測前はmainをattachせず、初回狭幅で未選択desktopを取得しない。既存frame action結果も既存DisplayOperationsのreadonly表示を共用する。
- 影響: typecheck/build、全unit308 pass、単独42DOM pass、追加composed narrow1 pass、実NodeSDK→native server→実same-session grant→served Appのtab view/anchor hidden zoom/端末DOM同一/main無PTY/visible action/guarded closeがpass。現行全browser116を実行中（最終件数/合否はraw logで確定）。背景色/空regionの最小高さ/タブのterminalとapp件数も現在構成へ合わせた。追加探索1（domain AppCreateが空tab labelを生成する一次実装の補完）、累計4。親の実Rust/Node/CLI/restart全結合は未受入。

## D9: 空workspaceでもaccepted結果へ到達できる入口を残す
- 背景: T6 R1で最後のworkspace閉鎖後にアプリ/ビュー入口が無効になるshouldを検出。
- 決定: current workspaceの有無で入口を無効にせず、構成選択は現在catalogの範囲、既知結果表示/手動readはworkspace外のowner履歴として示す。実private current stateのappを閉じ、その後最後のterminalも閉じてから同じ操作IDをreadするDOM回帰を追加する。
- 理由 / 代替案: 最後の閉鎖の失敗/不明/回収失敗ほど、workspace消失後にも結果へ到達する必要がある。AppManagerの結果表示は既にcatalogの外なので認証/実ConnectionGrantの境界を変えない。
- 影響: 全browser初回116件中113pass、3failのraw保持。1件はlogin helperの広いstatus selector（新inactive statusにも一致）を.connectionへ限定し現在の理由表示を直接検証へ更新。残2件は古いrelease fixture binaryであり、現sourceをbuildし直して3fail＋real App compositionの計4件を再実行し全pass。productの再全体testは重複せず、追加修正/新入力に関係する試験だけ再検証する。narrow fixtureの初期publishは実subscription bound後のmicrotaskとし未購読通知の捨てを直した。

## D10: T6の五つの保護を実buildで反証する
- 背景: current compositionの購読/close/初期幅/無PTYとR1修正の有効性を確認する。
- 決定: guarded close、hidden anchor、空workspace履歴入口を各一保護だけ外してVueとnative embedded binaryを再build。初期幅選択とapp無terminalはSFC fixtureを再build。全5ケースが指定Playwright expectで失敗し、各caseとfinallyでsource/全dist assets/native binaryのbytes/SHAをexact復元する。
- 理由 / 代替案: 古いbinaryや構文失敗をnegative成功へ数えない。初期narrow fixtureのpositive未確認を検知した最初のdriverはbuild中に中断してexact復元し、0件としてraw/restorationを別保持した。positiveを修正確認した後の5ケースだけ採用する。
- 影響: negative5のraw/build/restorationを保持。現在sourceへ戻した後、対象4DOM＋typecheckを再実行中。正式unique browser116（再実行/negativeを足さない）、unit308、追加探索1/累計4。親の全結合matrixは引き続き未受入。

## D11: 恒久apps smokeは実SDK/CLI/served Vueをprivate stateで起動する
- 背景: T1〜T6の単独契約を親のactual Entry/Authority/session/SDK/API/CLI/配信Vue結合へ渡す、終了する入口が必要。
- 決定: 専用apps-integration.configとRust/Node各1シナリオを作り、実current登録、requires_project、main無PTY、可視increment、UI echo/u64、実session cookieだけを使うCLI list/call/known、pane/tab target、7配置への同一instance移動、通常保存/再起動/UUID、実停止/再開、guarded tab閉鎖を観測する。fake grant/ready/resultは使わない。恒久smoke --appsを追加し23本とする（config SHA739fb1a2bdf0997c29eca821604ac09f43b9c4e29bd8d33f3a68357bb4e730cf）。
- 理由 / 代替案: 最初の7view同時fixtureはmainと合わせpanel5となり現在のpane上限4を超えたため、2viewを使って同じinstanceを全配置へ動かす。再起動は通常sessionを保持するのでログイン入力を強要せず実.connectionを待つ。停止後に宣言titleを永続shadowへ残さない仕様どおり、inactive理由はUUIDのpaneから観測する。これらの初期fixture失敗raw/中断1も保持し、成功数へ数えない。
- 影響: actual Rust/Node各1、合計2unique pass（t7-integration-verified.log）。既存116browserと合わせ118、unit308は重複計上しない。新入口はapp値/実runtime、実SDK stdio2、CLI TLS、実2matrixをprivate state/portで検証する。T7は試験/文書/起動入口だけでproduct差分無し、凍結計画どおりtaskcheckに数えずcrossへ。親の全23smokeと受付後CLI4xxのeffect分類D4は未受入。追加探索0、累計4。

## D12: 非同期record.errorの固定理由を結果へ表示する
- 背景: fresh正式review R1で、configの非同期conflictが拒否/noneだけで理由を表示しないshouldを検出。
- 決定: review理由を先に記録しsent_back→test/coding承認取消→coding start。AppOperationStatusは現在serverの固定codeを利用者向け理由へ対応付け、未知codeは固定一般文へ落とす。actual effect/status/IDとauthor_errorは別に保ち、理由を未実行の保証へ変換しない。
- 理由 / 代替案: authorやHTTP本文を診断へ反映せず、固定コードだけを使う。Object.hasOwnでprototype名を理由として表示しない。actual非同期rejected config recordを渡すDOM回帰で修正前expect失敗を保存し、理由表示1保護の除去でも実SFC再build/指定expect失敗/exact SHA復元を確認した。
- 影響: 回帰1で子browser119/unit308=427unique、negative34へ更新。T5のtaskcheck上限2はリセットせず、正式review修正差分のR2へ渡す。primary consumer code/error名はruntime apps/control/worker/journalからrootが照合（追加探索1、累計5）。修正後browser15/build/typecheckとcommitted外部の変更面だけ再smokeし、変更のない全unit/SDK/CLIを理由なく再実行しない。

## D13: 遅いguarded閉鎖のSource更新で新しいfocusを奪わない
- 背景: 親の追加AC-I4検証で、実Node SDK/native APIによるapp閉鎖のstate_changedだけを保留し、利用者が元タブへfocusを移してから実frameを配信すると、items補修のchoose(next,true,false)が端末へfocusを奪う実DOM失敗を再現した。親にraw→test sent_back→05承認取消→coding start。原因が特定・再現済みなので親debug skipへ明示理由を記録した。
- 決定: app/viewを持つ旧tabの選択が消失した場合、現在の生存focusが旧paneの外へ既に移っていれば、論理選択/terminal購読を補修しても自動focusを要求しない。最後のworkspaceでのfocusUIも同じ保護を使う。旧pane内やbodyでの通常fallback、初回選択、通常terminalだけの従来flowは維持する。
- 理由 / 代替案: 実mutation/実state通知を偽成功や別WebSocket受信で置換せず、ブラウザの遅い通知と現在focusの所有を確かめる。現在caller/表示参照とaccepted operationは変更しない。PJのroot実装規約に従いrootが修正し、独立修正reviewへ渡す。
- 影響: 既存actual caseの入力を拡張したため固有427件のまま。修正前指定expect失敗、focus保護1つの除去によるVue/native実build・同expect失敗・source/全dist/native binary exact復元→actual case pass。negative35。重要T6/crossの上限はresetせず正式review修正R3へ。関連browser15/typecheckと、committed修正の恒久web/apps入口を再検証し、変更のない他21入口のGOは再利用する。追加探索0、累計5。
