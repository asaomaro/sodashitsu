# root一次照合（2026-12-05、静的解析の第一段階）

## 基準と変更保護
- 固定TS参照 /workspaces/sodashitsu-main-live-assistant-agents HEAD176b20258b2082fa92b70abebc07e08e3023caef はclean/read-only。稼働repo /workspaces/sodashitsu HEAD27d6075002bd5b10408aaab3e61d6f1cd7fda3db は多数の未コミット変更があり、暗黙にコピー/checkout/変更しない。最新版未コミット機能の取り込み判断と固定baseline比較を混同しない。
- Rust HEAD01c7aea5、workspace-organization T2は未検証WIPとして保持。新旧productを消去する操作は未実施。
- 以下はrootがTS実装を直接読んだ事実とRust内部棚卸しの照合。実行していない機能をPASSと呼ばない。全機能解析完了ではない。

## 確認した差（既存TS > 再構成Webの機能範囲）
1. TS App.vue:75-142 と screens/screens.ts::SCREENS は端末/グラフ/状況/予約/資源/履歴/外部接続の主画面、Sidebar、SystemFooter、共通dialogを構成する。Rust App.vue::template/WorkspaceSession.vue::template は折り返すheaderから個別dialogを開く別構成。色だけで一致しない。
2. TS theme/ThemeController.ts::start/apply/applyUiStyle と main.ts はuiTokens、配色、OS明暗追従、起動時控え、端末配色の適用と共有設定を制御する。styles/uiStyle.css と docs/ui-style.md はclassic/modernを定義する。Rust style.css:2は暗色/紫固定、DisplaySettings.vueは表示面の配置/許可であり共通設定と同等ではない。terminal.tsのthemeは端末snapshot配色でUIテーマ切替ではない。
3. TS SettingsDialog.vue::script/template は通知・テーマ・表示・端末・連携・キー、拡張/ログイン/desktop等の設定とサイドメニューを持つ。先頭コメントだけでなくimport/実装を確認。Rust DisplaySettings/個別notification設定ではこの範囲を満たさない。
4. TS mobile/MobileShell.vueは選択pane単一表示、PanePicker/ExtraKeys/TouchScroll/visual viewport/表示panel sheetを統合。ExtraKeys.vueは修飾oneshot/lock/長押し/現在prefix、useVisualViewport.tsはpinch scaleを除いた高さを購読する。Rust WorkspaceSession:2128+style.cssのmobile-pickerはselect+新規とheader縮小/折返し。これをmobile全機能の代替と見なせない。
5. TS TabBar.vue::onTabPointerDown/Move/Up/cancelTabDrag はthreshold/edge auto-scroll/順序/取消/捕捉喪失/接続・対象割込みを持ち、pane drop targetも描画。ActionDispatcher.ts::movePaneToEdge/movePaneToTab/movePaneToNewTab/swapWithFocusedは結果後の選択を制御。Rust WorkspaceTabs.vueはclick+roving key、WorkspaceSessionは専用transfer/arrangement dialog。PaneLayoutのseparator dragやgraph/display/file dropがあることをtab/pane D&D同等の証拠にしない。
6. TS App.vueは非表示主画面をvisibility:hidden+inertでサイズ維持する。非表示の0x0からPTYを1x1へ縮めないという実装上の理由がある。Rustの遅延応答/入力所有/復帰の独自保護も別にあるため、既存UIの採用時に片方を無条件に削除しない。
7. TS Sidebar.vueはspaces/agents区画・設定行・Git/worktree代表・手動groupを扱い、client-core workspaceGrouping/sidebarLayoutとstore/settingsへ依存。Rust sidebarはgroup/workspace/tab/pane列挙で、この表現を同等としない。APIにはrepository代表項目とnative workspaceのモデル差が残る。
8. TS DashboardView/AgentUsageReport/PaneInfoView/Subagent* と ResourcesScreen/ResourceMonitorView がある。Rust Webの全ファイル名/usage/dashboard検索と現行App/WorkspaceSessionの描画に対応画面は未発見。native backend/CLIの機能有無とは分ける。
9. TS LoginView.vueはtoken/OTP/TOTP・失敗理由・rate limit・接続待ちの制御をConnection/LoginResultと連携。Rust LoginView.vueはbusy/error+token emitのみ。API側に対応しない認証方式を見た目だけ追加してはいけない。

## API接続差（単純コピーで起動同等にはならない）
TS client-core net/Connection.ts::login/request/handleMessageは/api/login,/api/session,/wsとMethodName/ParamsOf/ResultOfおよびbinary sinkを使う。Rust web/src/client.ts::login/http/connect/requestは/api/v1/login,/api/v1/session,/api/v1/ws、snake_case requestとterminal_begin/rows/commitの独自描画契約を使う。domain snapshot、入力所有/runと観測・結果不明の契約も異なる。既存表示/制御を活かして通常の製品接続を調整する設計が必要で、旧stateを読む移行機能とは別問題。

## 既存テストと外観検証
TS docs/verification.md:1127の比較手順とscripts/ui-style-compare.mjsは同一機械の44shot、暗/明、動的PTY文字のみ非表示、fonts ready/caret/animation制御を使う。既存sourceの実部品を基準にし、Rust側から作ったmock画面を期待画像にしない。0px差基準と描画揺れの扱いを記録する。TS現行UI全体とnative serverの組合せでの実行は未実施。

## 判断（root）
- 上記の機能欠落だけで、少なくともshell/sidebar/settings/theme/mobile/tab-pane操作の領域は既存Vueを採る根拠がある。再構成版にCSSを足して埋め直す方針は採らない。重複する再構成UIは接続置換後に廃止する。
- すべての実装で既存が安全・高品質だという断定ではない。Rust backend/terminal画面契約/受領・不明/権限の独自制約は個別に照合し維持する。機能の広さ・対象試験・欠落を根拠に選び、テスト件数を品質点に換算しない。
- 独自画面候補はWorkInspection（規約/スキルread-only）とRegistrationEditor（Rust/Node登録の明示編集）の2つ。既存画面の代替ではなく追加価値を説明できる。後者のraw JSON/確認の負担と実行設定権限は高く、上級者向け設定に集約する場合だけ候補。候補未承認のまま新規作成/本採用しない。
- WorkspaceOrganization、PaneArrangementDialog、PaneTransferDialog、独立DisplaySettings/ExtensionManager/MachineManager/AppManager、AgentObservationをそのまま独自画面として残さない。機能/必要な保護は既存のsidebar/menu/settings/connections/pane infoへ接続する。元からTSにある予約/履歴/グラフ/通知/質問は独自新機能候補に数えない。

## まだ必要な比較
会話本文/過去セッション/要約/ToDo/サブエージェント、拡張承認/配布/SDK/表示面、遠隔desktop/Web preview、通知/ask/成果物、file/Git、full terminal modes/画像/IME、各API/stateと失効/接続先選択。上の不足例が見つかっただけで全解析完了としない。輸送層接続の薄い実証前に一括コピー/一括削除しない。

## T3 既存Vueの作成・設定の追加照合
rootは固定TS `ActionDispatcher.ts:867–887,932–951,1330–1355`、`client-core/src/prefs/load.ts:87–154`、`store/view.ts:77–143`、`store/settings.ts:1–110` を一次確認。作成はfollow/home/current/pathをsourceの設定から構成し、shellは要求しない。followの元paneはworkspace作成時は現在焦点、split時は分割対象。旧PrefsSyncのlocal seedだけでなくview.tsのprefsMigrated関数も除去対象。通常のlocal設定保存は新native専用keyにし、旧keyを読まない。
rootはRust `domain/operations.rs:39,79,597` のFocusPaneと保存更新、`http.rs::workspace_input/operate`、`panes/graph_worktrees.rs::Target::directory`、`owner::Handle::directory_probe/directory_hint`、`runtime::Config`、`bin/soda/launch.rs::open` を確認。既存native workspace APIは明示cwd/shell必須でWebのstartup defaults契約が欠けている。保存cwdとlive cwdを混同しない。
Sol mediumによる内部API棚卸しで、settings汎用共有値/OTP/worktree観測の不足、編成・D&Dには現役native APIと保護の流用余地を確認。旧互換廃止を理由にこれら既存画面の機能を消さない。端末作成は新しい管理画面を追加せず、同機器内でpolicyを解決する単一current intentを追加する。

### T3 terminal-launch契約
通常cookieとSoda-Connection-Idのgrantを使うPOST `/api/v1/terminal-launch`。intentはcreate_workspace/add_tab(workspace_id)/split_pane(pane_id,direction,ratio)。cwdはhome/current/path(path)/follow(source:nullまたは{pane_id,run_id:UUID|null,running:boolean})。sourceは実観測済み状態だけ。split元同一、addtab所属一致、観測後restart/消滅/移動を拒否。応答201は作成UUIDとsplit_id、cwd_fallback。
サーバ起動時の実cwd/home/shellを保持し、followは同run foreground→OSC7→保存cwdを由来分離して解決。bounded I/O後に同run/grantを再照合し、既存のplan/apply/create保存・PTY回収へ渡す。指定path等が使えないfallbackはspawn前に確定、SpawnFailed後の別場所再起動はしない。受理後のspawn/saveをHTTP待ち取消で失わない。失われた応答を盲目再送しない。
追加対象はprotocol/terminal_launch.rs、runtime/http/terminal_launch.rs、panes/terminal_launch.rsと登録箇所。既存Worktrees.operationsとdirectory/LocationSourceの可視性をpanes内で最小拡張し、既存bounded poolを再利用。共有config/新汎用frameworkは作らない。frontendは途中READYで固定し、backend契約実装後に結線・まとめて対象検証する。

## T3 共有設定の値域照合
rootが固定原典のprotocol/theme.ts、commands.ts、display.ts、client-core/keyPrefs.ts::serializeKeyPrefs、keys/bindings.ts/navigateKeys.ts、sidebar/rowLayout.ts、tabbar/tabBarRight.ts、theme/uiTokens.ts/themeOverrides.tsを直読。19テーマのうち実装で不足していたassistant2種を修正依頼し反映。ACTIONS/NAVIGATEの全IDを原典から抽出してDTOと比較しmissing/extra双方0、CSS20キー・固定row token・命令ID正規表現・float含むdockの型を確認。旧SharedPrefsはunknown保持/版混在を目的とするため採用せず、新規documentの厳密な許可値にする。

## T3 項目単位編成の原典照合
rootは固定原典 `server/src/session/SessionModel.ts:523-622` と `client-core/src/workspace/workspaceGrouping.ts:47-205`、`web/src/actions/ActionDispatcher.ts:630-662,1568-1602`、PaneFrame:594-655を直読。グループ作成は指定workspaceの項目全体を一度に所属させu直前へ挿入、所属変更も全項目を行先末尾、解除はu末尾。項目moveは同containerのbefore/null末尾、自己・異container不可。worktree代表は取得済代表優先、repo項目は本体先頭/他は既存順、非代表は単独。固定UIが必要とする順序・membershipの動作であり新管理画面を作る理由にはしない。

組織段階の既存未完了CLI/TUI/custom WorkspaceOrganization WIPはcommit対象から除外する。現在の検証binaryは保全WIPも含むため、正式smokeではコミット済みsourceのみの別worktreeを使う。nullable target追随は未完了WIPのみに存在する呼出側であり、そのWIPと共に保全する。

追加認証+worktree作成段階の実soda SHA256: f145de8288cb062aa11ad9678e7866fc796369629e8aee4b07a173dbf794d0c5。同じ既存release targetを使用。作業treeには保全中のCLI/TUI WIPがあるため、正式smokeはコミット済み別worktreeで行い、今回のbinaryをクリーンcheckoutの検証済みと誤記しない。
