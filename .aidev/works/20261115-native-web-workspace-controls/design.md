# 仕様: Webタブ・ペイン操作

## 概要 / 設計方針
既存の単一selected描画を維持し、typed構造操作とtab表示を接続する。Root Appがdialog intent/pending promiseを所有、tab表示は純粋component。空間同時表示は別leaf。確定前にサーバへ送らず、送信後のdialog閉鎖はcancelと扱わない。

## 対象範囲
web client/typed操作、App、純粋WorkspaceTabs component、TerminalPane初回focus選択、CSS、unit/browser、compiled dist、docs。Rust current APIは据置。

## 依拠する既存の事実
research F1〜F5: client.ts::select/clear/publish/http、App.vue::choose/confirm、TerminalPane.vue::apply/allowed、protocol.ts::object/uuid、domain::Edit/EditOutcome、browser.spec.ts fixture。UI一次資料のURLと比較はresearch UI規範に記録。

## インターフェース / データ構造
- `web/src/workspace.ts`: current WorkspaceEdit discriminated union（add_tab/split_pane/close_pane/close_tab/rename_tab/rename_pane/move_tab）とresponse parser。strict keys/UUID/true marker、成功ID重複を拒否。focus/zoom/ratio APIはこのUIでは呼ばない。
- close_tabのcurrent JSONには`expected_pane_ids`を必須のnullable UUID配列として追加する。UIは確認した配列を送り、明示global操作だけnullを使う。Rust domainが現在の完全な集合と比較し、差異はConflict/HTTP409。duplicate/nil/不正IDは拒否し、比較はPTY停止・保存の前に既存Hub actor上で行う。SessionDocument schemaは変更しない。
- `Client.refreshState()`: 既存WS state_readを通して現在の厳密documentを取得・公開し、mutationを再送しない。
- `Client.edit(edit)`: requireReady→単発HTTP POST /api/v1/workspace-operations→typed outcome検証。post中epochが変わったら現在UIへ自動適用せずoutcome_unknown、再送なし。status/stateを新しい結果だと推測しない。
- `WorkspaceTabs`: props tabs/active/disabled、emit select(tab_id)。tablistとtabbutton、roving focus、手動確定、左右循環/Home/End。選択とkeyboard focusのstyleを分離する。
- App: current workspace/tab/paneから選択を導出。root selectionRevisionで操作確定後の別選択を識別。dialogは開いた時の対象UUID/表示名をcapture（背景通知で対象をすり替えない）、確定時にcurrent stateへ存在確認。明示cwd/programは開いた時のpane記録を入力初期値にする。

## 振る舞いの詳細
- tabクリック/Space/Enterはそのtabの記録済focused pane（存在確認）を選択。矢印/Home/Endはfocusだけ。tab確定後はtab buttonへfocusを残しTabでpanelの操作へ進む。inactive tabの対応panelはhidden、active panelはRootの実端末領域。role/aria-controls/labelledby/selectedを一貫させる。
- App.choose(pane, focusTerminal=true)にfocus方針を指定し、TerminalPane初回applyもautoFocus=falseならfocusを奪わない。既存sidebar/作成後の初回paint focusは維持する。pane選択用native selectもselect自身へfocusを残す。
- タブ追加/右分割/下分割/タブ名変更/ペイン名変更/タブを閉じる/ペインを閉じるは明示button。前へ/後へは同workspaceの現在anchorへmove_tab（自身/端はdisabled）。現在1pane表示であることを表示する。
- add/splitはcwd/program form、renameは名称form（pane空白入力はnull、tab空文字は空文字）。closeは対象短ID/名称とtab全pane数、最後の場合workspaceも閉じる旨を示し、初期focusは取消。
- Esc/取消: 未送信なら変更なし。送信中なら「閉じる」でdialogだけ閉じ、Root pendingは完了まで保持。全mutationとdialog新規openをpending中disabled、TerminalPaneもpending/dialog中blocked。
- 成功後add/split: 同じselectionRevisionとreadyで、dialogが開いているか閉鎖後に別focusへ動いていない場合にだけ新paneを選ぶ。後から利用者が別paneを選んでいれば選択を奪わず完了通知。closeは現行items watchにより残存paneまたは空sessionへ。rename/reorderは選択を維持。dialogが閉じていれば再表示しない。
- close_tabは確認時pane IDsをcaptureする。確定時に既知の集合が変わっていれば要求を送らず、件数/IDsを更新して再確定を要求する。通知が遅れた場合もRustの集合条件で409となり、新しい端末を停止しない。409後はstate_readで再取得して確認を更新し、もう一度利用者が確定するまで再送しない。
- 外部state_changedで選択が消えた場合のみ後継へ。背景focus変更は追随しない。消えたdialog対象は送信前に失敗通知。遅い成功対象のstatusが404なら、同じ選択要求が最新のときだけ残存する直前pane/先頭paneへ1回だけ修復し、さらに404ならnullへ戻す。新IDを古い一覧だけで不存在と推測しない。request結果unknownは新しい一覧/再接続で確認させ、operationを再送しない。
- dialog閉鎖後: 未送信取消/renameはopenerが現存かつ有効なら戻す。reorder成功は選択tabへ戻し、HTTP応答後のWSによるkeyed DOM移動でも同じtabのfocusを維持する。add/split確定は同じselectionRevisionかつreadyで新paneを選択した場合だけ初回paint後に端末へ戻す。別選択済みならその操作focusを維持し、dialog閉鎖で復帰が必要なら現存openerかUIの後継へ戻す。非ready/結果不明なら新paneを推測せず、現存openerか再接続/ログイン等の利用可能なUIへ。closeは残存pane初回paint後または新規workspace buttonへ。新tabをkeyboard確定しただけでは端末へfocusを奪わない。
- 390px幅: tab行は横scroll（focus tabをscrollIntoView）、actionsはwrap、pane選択はnative select、viewport横overflowなし。dialog/操作キーはPTYへ漏らさない。

## ドメイン固有の考慮
現在UUID/current wireへ直接接続し、Node互換/初回移行なし。Rust serverのaccepted intentはcallerのdialogと独立。Frontend promiseをdialog component unmountに所有させない。

## エラー処理 / 異常系
invalid/malformed resultはprotocol_error、401/403/404等既存errorを可読表示、5xx/timeout/epoch変更は結果不明。失敗時は開いたdialog内部にfocusを維持する。閉鎖後のfocus復帰は同じselectionRevisionかつ利用者が別要素へfocusを移していない場合だけとし、それ以外は現在focusを維持する。失敗してもpendingを必ず解除し、閉じたdialogを開き直さない。開いているdialogにはerrorも表示する。auth_requiredへ移る場合はmodalを閉じ、pending promiseは完了まで保持する。受信stateは現在の厳密parserを通す。

## 受け入れ基準との対応
- AC1: actual browser fixtureの複数tab/paneをDOM role/selectedと各実PTY出力で確認、別HTTP focus変更を送り現在tab不変。
- AC2: browserの追加/右・下button→form入力/確定/取消を実行しDOM/実出力/保存pane数を確認。
- AC3: browser入力からrename/moveを確定、DOM名称/順序、外部から対象削除したdialogの拒否と通知。unitはstrict outcomeを検証。
- AC4: browserの確認対象/数量/取消→closeを実行し、残存pane出力と最後の空sessionを確認。
- AC5: unitの注入HTTPでshape/epoch失効/単発要求、browserの遅延HTTP replyとdialog閉鎖/別選択・不存在programでpending/結果通知/再送なしを観測。
- AC6: 関連unit/build/typecheck、actual browserとcompiled asset一致、committed外部smoke、fresh final/local task commit。未完了範囲をdocsへ記録。
- AC-I1: browserの各button→dialog→Escape/取消でDOM閉鎖/入力破棄、サーバ構造不変。
- AC-I2: browser form確定/取消と遅延replyの「閉じる」でaccepted promiseを保持、pending/通知をDOM観測。
- AC-I3: browser keyboard tab roving/manual activate、dialog Tab/Enter/Escape、順序/closeを通し、PTY frameに操作キーを漏らさない。
- AC-I4: browser activeElementをdialog初期/取消後/opener消失後/新pane初回paint後で確認。
- AC-I5: browser DOM寸法390px、dialog時のframe/IME隔離、既存keyboard/clipboard実browserを維持。
