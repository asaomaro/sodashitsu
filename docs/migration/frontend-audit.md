# 既存Vueと再構成Webの解析・採否（2026-12-05）

基準は固定TS `176b20258b2082fa92b70abebc07e08e3023caef`。参照元はread-only、Rustは`01c7aea5`と停止中のworkspace-organization T2未コミット差分。稼働TS repoのHEADは`27d6075`（2026-10-18）で、固定参照`176b2025`（2026-11-13）の祖先だった。多数の未コミット変更もあるため、この作業ブランチへ基準を戻したり無断コピー・変更はしない。固定参照を維持し、その後の追加差分は最終一致の前に別に照合する。

## 結論と採否
既存Vueの機能範囲が広く、配色・画面構成だけを再構成側へ写す方法では欠落を再発明することになる。**既存の画面・表示状態・操作制御を採用し、同じ責務の再構成UIは接続置換後に廃止する。** Rustのdomain/保存/PTY/認証と、必要な現行APIの保護を残す。全領域で既存の安全性が優れると断定したものではなく、双方の制御を照合した判断である。

以下は静的解析。実機・全ブラウザ・全APIの受入結果ではない。根拠のTSパスは`packages/web/src/`、nativeパスは`web/src/`からの相対。未発見は記載したWeb経路の検索結果であり、全製品の機能不存在を意味しない。

|利用単位|既存Vueと制御の根拠|再構成Webで確認した範囲・差|採用・接続方針|
|---|---|---|---|
|主画面と設定|App.vue::template、screens/screens.ts::SCREENS、SettingsDialog.vue|App/WorkspaceSessionの折返しheaderと個別dialog。既存の7主画面・共通設定と異なる|既存shell・設定・画面切替を採用|
|配色/様式/起動|theme/ThemeController.ts、styles/uiStyle.css、main.ts|style.cssの固定暗色/紫。端末snapshotの配色はUIテーマではない|既存token/CSS/適用制御を採用。新規native設定へ保存|
|sidebarとgroup/worktree|Sidebar.vue、store/sidebarTree.ts、client-core workspaceGrouping/sidebarLayout|group/workspace/tab/pane一覧。agents区画/代表repo表示と異なる|既存sidebar/計算を採用。nativeモデルにない情報は接続・APIを補う|
|tab/pane操作とD&D|TabBar.vue::onTabPointer*、PaneFrame.vue、actions/ActionDispatcher.ts::movePaneToEdge/movePaneToTab|WorkspaceTabsはclick/roving key。別途transfer/arrangement管理dialog。splitter/graph/file dragは別機能|既存D&D/メニューを採用。native変更の受理/結果不明制御は保持|
|mobile/入力補助|mobile/MobileShell.vue、ExtraKeys.vue、useVisualViewport.ts、TouchScroll.ts|狭幅のpicker/折返しheader。追加キー/専用viewport等の正例なし|既存mobile/キー処理を採用|
|端末/IME/画像/リンク|term/TerminalRegistry.ts、useTerminalSurface.ts、QueryFilter/MouseBridge/FileTransfer、components/TerminalPane.vue|native terminal.ts/TerminalPaneはRust cell/frame確定と幅/画像を扱う。sourceはraw output/snapshotのsinkでwireが異なる|既存host/focus/入力・周辺操作を採り、native描画確定/所有を接続。どちらのrendererも無条件に削除しない|
|会話本文/要約|ConversationWindow.vue::load/show/cached/generate|ConversationSummaryは要約あり。Webの送信メッセージ本文一覧は未発見|既存会話画面を採用。native要約run/connection/cancelを保持し本文APIも接続|
|履歴/再開|dashboard/PastSessions.vue、actions::agent.resume|PastSessions/agent-historyあり。generation/project/selection/resume対象の照合を持つ|既存履歴画面へnativeの再開・所有を接続|
|メモ/ToDo|SessionToolsWindow.vue::dirty/save/sessionKey|SessionTools/session-toolsはwatch・版・セッション固定・不明保存を持つ。remote非対応|既存画面/未保存保護を採用、native版/unknownを失わない|
|サブエージェント|SubagentListDialog.vue、SubagentList.vue、ChildConversationWindow、store/subagents|GraphPaneCardは件数。nativeWeb一覧/子会話UIの正例は未発見|既存一覧/会話/利用状況を採用。native報告・履歴APIを接続|
|利用状況/資源|dashboard/*、usage/UsageController.ts、resources/ResourceMonitorView.vue|nativeWebにdashboard/resources画面未発見。backend/CLIの有無と別|既存画面/可視時購読を採用。未接続値を架空表示しない|
|予約|schedule/ScheduleView.vue::refresh/save/run/remove|ScheduleManagerはnative計算・操作・履歴に接続|既存画面へnative予約制御を接続|
|質問/成果物|ask/AskController.ts::hydrate/resetForMachineSwitch、AskDialog.vue::onSubmit/onViewKey、third_party/ask-form|PaneQuestions/QuestionScreen/成果物iframeは独自画面/描画。nativeはrun失効・応答制御あり|既存ask-formと枠を採用。native質問購読/応答へ接続。成果物からの確定禁止等を維持|
|通知/履歴|notify/NotificationController.ts、NotificationHistoryDialog/Toast/Bell|notification-delivery/history/summaryとWorkspaceNotifications。既存の導線/表示と異なる|既存通知表示・重複抑止/共有判断へnative通知を接続|
|拡張承認/管理|ExtensionSettings.vue、ExtensionApprovalDialog.vue::decide/startDelay、extensions/ExtensionController.ts|ExtensionManager/RegistrationEditor。native SHA256/digestと操作記録/承認storeあり|既存設定/承認を採用。表示したdigest・待ち・安全側focus、native保存の結果分類を維持|
|表示面/アプリ|display/DisplayController.ts、DisplaySurface/Float/Tray/TabViews/PluginView|DisplayClient/Operations、AppManager/ViewHost、native current frame/ackとoperationIDを追う|既存の配置/折畳/float/モバイル/外観を採用。nativeframe/permit/unknownを接続|
|ファイル/Git|WorkspaceView.vue::call/beforeUnload、store/workspaceTools.ts、GitHistoryGraph.vue|WorkspaceFiles/GitとFileClient/Operations。scope/project/run照合とsaved/rejected/unknownあり|既存ツール画面・draft保護を採用。nativeの版/結果照会とscopeを維持|
|接続/SSH/切替|MachineHeader/Rows、ConnectionsScreen、MachineSwitcher/Wiring/Connection/StoreAdapter|App/MachineManager/OperatorRequestsはscope/保護/復旧がある|既存接続画面へnative通常接続/権限/所有を接続。接続前の値を別機器へ混ぜない|
|遠隔Web preview|WebPreview.vue::watch/disable/open/reset、store/nativePreviews/ViewerTabView|PreviewViewer/client::preview_*は候補/offer/実helper/current scopeを扱う|既存viewer導線を採用。nativehelperの承認・offer/期限を維持|
|遠隔desktop/ファイル/clipboard|RemoteDesktopWindow.vue、DesktopFiles.vue、desktop/input/mediaReceiver等|nativeWebでremote desktop画面は未発見。AgentTerminalWindowは別機能|既存画面を採用する対象。native remote desktop APIの不足を独立に埋め、端末窓で代用しない|

## 比較で判明した保護と除外
- 既存Appは非表示主画面も寸法を維持し`inert`にする。0x0計測によるPTY縮小を防ぐ。既存mobileはpinchによる寸法変動とソフトキーボードを区別する。
- 既存askは世代とclosedIdsで遅れて読み終えた質問を復活させない。成果物を読めない時に見ずに回答させず、iframeからの「決定」通知だけでは送信しない。
- 既存拡張承認は表示したdigestと待ちを用いる。native保存/送信のunknownを、UI移設で自動再送へ変えない。
- native file/display操作は送信前失敗/拒否/不明/確定を区別し、受理済み操作を画面closeで失わない。端末と非同期focusは接続/選択/pane/run/paintを確認する。sourceの画面が優位でもこの保護を無条件には削除しない。
- 既存NativeTabView.vue::migrateの旧共有tab→viewer移行、prefs旧key移送、旧wireのfallback等はそのまま復活させない。旧保存互換の禁止と、現役Vue画面の採用を混同しない。
- source Connectionのraw OUTPUT/SNAPSHOTとnative cell/frame契約は違う。既存TSサーバやNode常駐を残す必要はない。フロントのビルド時Nodeと製品runtimeも区別する。

## 独自画面の残存候補（利用者選択待ち）
1. **規約・スキルの参照**（WorkInspection）：実際のPJ/ユーザー設定から参照候補・出所・本文を読める。既存GUIで対応画面を確認できず、エージェントが読める資料の確認に価値がある。read-onlyだが秘密の誤表示や接続先の取り違えを防ぐ必要がある。既存のツール導線と外観へ統合する候補。
2. **Rust/Node拡張の登録・編集**（RegistrationEditor）：既存GUIは設定済み拡張の一覧/承認/入切等が中心で、native拡張の登録をGUIから行う価値がある。ただしraw JSONは利用負担と実行設定の危険があり、上級者向け設定内に集約する候補。承認操作とは分離する。

WorkspaceOrganization、PaneArrangementDialog、PaneTransferDialog、独立MachineManager/ExtensionManager/DisplaySettings/AppManager、AgentObservationの独自画面構成は既存の機能・導線と重複する。画面構成を廃止する対象であり、必要な処理の削除許可とは同一ではない。候補の承認がなくても既存機能の再利用と接続の作業は進められる。

## 証拠と限界
既存のテーマ/viewport/tab順/group/sidebar/key制御6files172単体と、会話/質問/承認/通知/表示面/ファイル/利用状況の7files168単体はPASS（計13files340件）。T2〜T8の現行API接続・不具合継承・独立点検およびT7配布入口切替後、`pnpm --dir web build`・`pnpm --dir web test`（153files/1282件）とコミット済み別worktree（`68589688`）の正式smoke（埋め込み静的資産20経路HTTP200・非許可5経路404・固定TS`176b2025`との同条件画素比較`desktop-login` 0px / `mobile-login` 揺れ許容内・実ログイン/実PTY入出力/画面切替寸法維持/設定/再読込再接続/モバイル表示、`pageErrors: 0`・旧HTTP 0）を確認済み（詳細と残差＝他OS・実OS画面共有・実VSCode CDP・実vendor自然発火・48shot一括比較は `.aidev/works/20261205-native-web-design-parity/test-result.md` を参照）。

受入率82.71%のうち主要4行の寄与は4.64ppだが、廃棄工数/確定取消額ではない（workのprogress-impact.md）。解析だけで加点しない。
