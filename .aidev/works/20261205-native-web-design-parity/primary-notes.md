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
