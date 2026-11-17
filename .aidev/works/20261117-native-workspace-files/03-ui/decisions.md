# 決定記録

## D1: 受入済みcurrent file APIへVueを直接結ぶ
- 背景: 02-runtimeは実認証/Source/journal/HTTP/owned IOと外部committed smoke/fresh finalを受理済み。
- 決定: 親の凍結scopeどおり、5taskでstrict transport/readonly owner/document-save owner/native modal/actual DOM検証を直列実装する。rootが実装し独立contextは点検だけ。
- 理由 / 代替案: 初回移行/Node API alias/新しいPJ設定保存やGUI grantを作らず、actual current値と既存AppManagerを使う。単層子なので再splitしない。
- 影響: 重要T1〜T4をtaskcheck、T5がdoc/test-onlyならcrossに集約。JS拡張Node/Python音声/上位残機能の扱いは変更しない。ユーザー確認不要のautonomous方針を継承する。

## D2: 標準JSON grammarを共有し、fileごとの上限と不確定保存を明示する
- 背景: 既存appJSONは標準grammar/decoded duplicate keys/有限depth-node-byteを検査し、Client.httpはbounded stream/fatal UTF8/取消を所有する。
- 決定: fileJSONは既存のpure appJSONへsmall3/64・large6/20000を明示して委譲し、新しい同機能parserを複製しない。既存app既定は変更しない。HTTPのfinite error decoderはfile観測でのみ指定し、他のendpointの既定処理を維持する。
- 理由 / 代替案: API間のgrammar差や無制限error読込を避ける。saveの5xx/失われた応答/不正成功DTOはeffectを断定できないのでoutcome_unknownにし、既知文書IDのstatusへ委ねる。read replyはWebCryptoのSHA256で実bytesとversionを検査し、その非同期完了後もconnection世代を確認する。
- 影響: 新Files codec/Client6methodsとscoped testsだけをT1に追加。公開APIのGUI grantは作らずsession-only。未接続UIなのでbundle/served DOMの受入はT4/T5へ残す。scope/document ownerはT2/T3で実装する。

## D3: 各native publicationを観測し、実readonly jobは一つだけ所有する
- 背景: Vue watchのbatchだけでPJ文字列を比べると、同一batch中のA→B→Aを見落とす。取消を送った直後に新IOを無制限に起こすと、取消未完了のrequestが積み重なる。
- 決定: FileClient.observeを各native state publicationへ接続する契約を作り、PJ/選択/可視性/接続世代のlocal generationを進める。T4でAppのstate hookから呼び、Vue watchだけに依存しない。owned promiseは一つ、待ちintentは最新一つで置換し、旧promiseの実settlement後にだけ次を開始する。
- 理由 / 代替案: 一般focusや他PJの変更ではscopeを捨てず、PJのABAは必ず記録する。read cancelは表示採用を直ちに止めるがdisposeも実promiseを回収するまで待つ。idle pollingや大きな履歴cacheを持たない。
- 影響: source hook/dirty draftとの実結線はT4、document leaseはT3でgenerationへ固定する。readonly ownerはdraftを破棄したりDOM focusを動かさない。Scope再取得はview変更か明示refresh/操作だけ、失敗時の自動再試行は無し。

## D4: draftと最後の既知保存結果を分け、曖昧な送信を再実行しない
- 背景: PJ変更やdialog閉鎖でdraftの表示先が変わっても、送信済みの文書IDと結果を失わせてはならない。新しいreadが遅れた間の編集も保護する必要がある。
- 決定: current document/draft一つとlast save record一つを別に持ち、read intentは編集revision/leaseで照合する。既知保存はmanual statusだけで確認し、同IDへ再送しない。明示的な文書破棄でもlast resultは残し、未確定の結果追跡を終了する場合は別の明示操作にする。
- 理由 / 代替案: 無制限history/別保存台帳を作らず、UI世代変更でaccepted結果を新文書へ誤適用しない。送信前hash中の取消と送信後unknownを区別する。saved後のreadbackは一度だけで、外部更新時はdraftを保持し明示選択まで再保存を止める。
- 影響: T3はDOM無しのowner、T4でdirty確認・結果追跡終了確認・focusを接続する。serverのaccepted IOや認証契約は変えない。入力破棄/結果追跡終了を保存取消や成功と表示しない。

## D5: dialogの状態はRoot ownerに保持し、確認中も元の入力要素を保持する
- 背景: 接続/PJの各publicationをVue batch前に観測し、dialogの閉鎖や認証画面への切替でもaccepted保存結果を保持する必要がある。初回DOM検証でv-ifによる確認画面切替が元openerを破棄する問題を検出した。
- 決定: RootがFileClient/FileOperationsを所有しraw state hookでobserve/sync、selection/visibility/phaseも同期する。確認中のmain内容はv-show/inertで隠し、取消後は同じ元controlへ戻す。閉鎖確認と結果追跡終了は別にし、追跡終了をサーバ取消と表示しない。
- 理由 / 代替案: dialog内ownerを破棄して未確定結果を失う方法や、frame用FocusLeaseへの登録は使わない。native modalと既存managementOpenを通してPTY入力境界を守り、結果の遅い到着ではfocusを動かさない。通常のフォルダ移動は編集中本文を破棄せず、文書置換/refresh/closeだけdirty確認する。
- 影響: UI単独fixtureの証拠とactual API/FS受入を分離し、T5でcurrentPJ設定→実API→served App/実ファイルへ結合する。保存baseline保持はT3、beforeunloadの確認はRootに置く。他OS/性能/上位残機能は未完了のまま。

## D6: IME・検索行・保存IDをnative dialogに明示する
- 背景: T4独立点検R1が変換中の未確定入力、検索の行指定、unknown時の対象ID表示に不足を検出した。
- 決定: compositionの保存/退出guardを追加し、検索行移動はcurrent read採用後のDOM valueで行う。CRLFのtextarea正規化を考慮し、非同期結果でfocusを奪わない。known document IDを結果に表示し、dirty確認取消は元textareaへ戻す。
- 理由 / 代替案: IME中にショートカットを通常保存と解釈せず、単にpathだけを開いて行番号を無視しない。serverのID/receiptを別UUIDに置き換えず、実値を表示する。
- 影響: T4にDOM3case/7新logical negativeを追加。T1〜T3/serverの契約や新規利用向け方針は変更しない。

## D7: 実HTTP待機中も操作起点を保持し、T5へ修正の独立点検を加える
- 背景: T5実FS/API/served Appの初回で、focused検索結果buttonを通信中disabledにするとbrowserがfocusを外す不具合を検出した。高速fake transportではDOMの無効化が同じbatchにまとまり見えなかった。
- 決定: readonly操作のbuttonはaria-disabledで待機状態を示し、既存readable/current guardで操作を拒否しつつ、同じDOMとfocusを保持する。refreshも待機中は明示guardで拒否する。T5はtest/doc-onlyからproduct修正を含むtaskとなったため独立taskcheckを追加する。
- 理由 / 代替案: 非同期結果で別inputへfocusを動かして復旧する方法は採らない。DOMの現在focusを保持し、新しい要求を増やさない。実FS/API結合の検証はRoot実装を修正する根拠でありfake ready/権限は作らない。
- 影響: 修正前のdisabledへの変異はactual bundle/server rebuild/実browser named failureで再確認する。beforeunload試験のnavigation取消後に未成立navigationを待ち続けた問題と、保存結果が未確定の再表示でも一覧buttonをenabledと仮定した問題はtest側だけ修正する。
