# 仕様: 同一タブの複数端末

## 概要 / 設計方針
single WSを多重化しvisible集合とactive入力先を分離する。serverは全体で1件の端末transactionをACKまで所有し、最大64購読をround-robin配信する。paneごとWSやNode rendererを追加しない。current semantic wireの形、domain保存形式は変更しない。既存single専用内部APIは置換する。

## 対象範囲
server runtime/ws.rsとlive test、web client/protocol/App/TerminalPane、新規PaneLayout/PaneView/resize scheduler、関連unit/browser/docs。30product files未満。

## 依拠する既存の事実
`research.md` F1–F6の出所に依拠する。特にWS subscribeは現状display後reply、modelは1個、query20/秒、transaction16MiB、native64pane、Layout right/down/ratio/zoom。UIは同文書の3一次資料をroot照合済み。既存current resize_split/zoom_paneを使い新APIは不要。

## インターフェース / データ構造
- Client `view(panes: UUID[], active: UUID|null): Promise<void>`: 同時可視集合（重複なし最大64）と入力先。activeはvisible内/null。呼出直後active切替・未送信旧入力破棄・不要entryをdraining化。visible変更なしのactive変更は購読を作り直さない。
- Client `statuses: Map<UUID,PaneStatus>`、Hooks `status(pane,status|null)`、`render(snapshot):Promise<boolean>`。render falseはcomponent破棄/visible世代失効を表す。hidden frameはunsubscribeまでdrainしACKしない。activeだけreadyを確認してinput。resize(pane,…)は可視・status・CID/runで固定。stopPane(pane)とstartPane(pane)も明示対象。
- entry `{model,status,subscribed,draining,generation,painted}`。status HTTPは最大2並列で取得し各replyの世代を照合。subscribe/unsubscribeは順次paced controlで最大32queueを超えない。reconcileはlatest viewへ収束し古いcontinuationを捨てる。
- TerminalModelは`retainedBytes`を公開。共有64MiBの論理payload budget（text UTF16長×2、cells数×8、行/ID/headerの保守的加算、pending freshも含む）を各apply後に照合。actual JS heap/PSS上限とは主張しない。1model最大16MiB transactionは維持。hidden modelをclear/delete。
- Resize schedulerは全体2request並列・paneごと最新だけcoalesce、visible上限64。開始時にpane/runを捕捉し、hidden/世代変更の未送信resizeを捨てる。受理済みHTTPは結果を観測し別paneへ再送しない。失敗通知にはJobに捕捉したpane/runを渡し、現在ownerの世代照合で抑止しない。

## 配信 / lifecycle
1. server subscribeはobserve成功後entryを登録しreplyする。初回も通常round-robin schedulerが送る。全体1in-flightがある間ほかを送らない。ACKはexact pane/run/sequence、3秒期限維持。ACK前のunsubscribeはその待ちを解除する。次開始indexを更新し連続出力paneが他を飢餓にしない。state/input/replyは待たせない。
2. Appはcurrent tabからzoom時1pane、それ以外layoutの全paneを算出して先にmount。PaneViewはstatus通知でTerminalPaneをmountし、renderはnextTick後に対応pane/runの実refへ渡す。write完了後true。消えたrefを描画済みと偽らない。
3. Clientはmodel.commit→共有budget→render完了→同epoch/entry確認→painted true→ACK。描画未完了は入力不可。begin/rowsでreadyを落とす必要はないが初回/新runはpaint前不可。unknown/壊れframeは全体protocol_error、全入力停止。
4. view変更で除外paneは即draining、ordered処理済みACKとunsubscribeのsocket順を維持。遅いpaintはfalse/世代照合で無視。tab/zoom解除は新snapshotを購読、PTYを止めない。clearは全model/status/resize jobsを捨てview希望だけ保持しreconnect後再取得する。

## レイアウト / 操作
- PaneLayoutはnative treeを再帰的に座標へ射影し、同じDOM親のUUID keyed leafとseparatorで描画する。rightは左右、downは上下。各leaf PaneViewに見出しbutton・状態・入力先印。mouse/focusinはそのpaneをactiveにし、背景出力は無関係。selectorは入力先選択のまま全paneを表示。
- 最小leaf幅180px/高120px、深いtreeは外側scrollで到達可。390pxで操作欄を失わずzoomで1paneを使える。pane幅/高さから各terminalをfit。比率は各branchの割当寸法へ反映しmin-size時の実寸拘束を許す。
- separatorはfocusable role separator、orientation/value/name/controls（first subtree DOM ID）。pointerdownでcapture、moveはpreview、pointerupで1回resize_split保存。Escape/pointercancelはpreview取消。矢印は2%刻みpreview、Home/Endは5/95%、Enterで1回確定、Escape/blurで取消。保存pending中は二重操作禁止。remote ratio変更/対象消失はpreview取消、replyはfocusを動かさない。既存ratioが5–95外でも表示を勝手に保存し直さず、編集時のみ5–95へ制限。
- 選択paneの専用「拡大」「分割表示に戻す」buttonでzoom_pane保存、対象UUID固定。操作結果で端末へfocusを強制しない。native zoom buttonはpendingでfocusが外れた場合、同selection/focus intentのままなら元buttonへ戻す。別UI focusや選択は奪わない（D8）。既存create/rename/close modalと確認集合照合は維持する。
- ローカル選択をdomainのfocus-only変更で更新しない。remote zoomでactiveがhiddenなら、visible zoom paneを選択し通知しautoFocus false、未送信旧入力を破棄。新しい端末に勝手にキーを流さずexplicit textarea focusが必要。local選択hidden paneは必要ならzoom解除を単発要求し成功/反映後選ぶ（失敗時は元可視状態）。

## フォーカス / 異常系
AppはselectionRequest/user revisionに加えfocus revisionをcaptureする。status/paint/HTTP完了後、同選択かつ同focus intentのときだけterminal.focusする。ユーザーが別button/tabへ移動したらautoFocusを抑止し、再入focusしない。TerminalPaneの初回自動focusは削除しAppだけが所有する。各paneのtextarea tabIndexはactive/paint済みだけ0、他は-1。inactive pane mouse/focusで先にactive選択。CtrlShiftMでUIへ、端末TabはPTY。modal/pending時全pane入力停止。

status404は対象entryをerrorとして表示し、最新domainを読む。not_runningは明示起動button。受理済みmutationのoutcome_unknownを成功表示/自動再送しない。observation_limit/aggregate超過は可読noticeと全入力停止。認証失効/再接続は現行owner fenceを維持。

## ドメイン固有の考慮
UUID/current-only、accepted intent、run/CID、Origin/cookie、close確認集合を維持。hiddenでPTY終了しない。native parserが唯一の端末応答所有者。正式リソース比較/3OSは親T11/T12に残す。

## 受け入れ基準との対応
- AC1: current document.layout入力→recursive DOM、実PTY markerと寸法でright/down/nestedを確認。
- AC2: fixture9/32/64pane→同WS subscriptions/round-robin/ACK、unit上限65とqueue/cache budgetを確認。
- AC3: pane DOMのfocus/key/paste→active entry/run照合、既存IME/history/mouse/mode/browser試験をscopeして維持。
- AC4: separator pointer/key→preview→current resize_split、zoom button→zoom_pane、通常保存と取消を確認。
- AC5: state_changed/tab/zoom/start/reconnect→view diff→unsubscribe/model解放、新runのみ入力。
- AC6: injected broken/held frames、slow render、budget超過、auth失効とclose確認raceを実fixture/unitで確認。
- AC7: unit/type/build/browserとcommitted external smoke、fresh final、task commits、親T6残scopeを記録。
- AC-I1: 見出し/selector/terminal focus入力→visible active印、background updateで不変。
- AC-I2: pointer/keyboardイベント→preview取消/単発確定、zoom対象button。
- AC-I3: manual tab/selector/header/separator/buttonの実keyboard経路、UIキーがPTYへ出ない。
- AC-I4: held status/paint中の別focus/selection→intent照合、hidden旧入力の破棄。
- AC-I5: 390px/desktop viewport→scroll/min-size/zoom、split枠キーの非転送を実DOM/screenshot確認。
