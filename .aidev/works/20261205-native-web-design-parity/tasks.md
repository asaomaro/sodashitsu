# タスク：既存 Vue の採用と現行 Rust API への接続

## 実装方針

[design.md](design.md) と [architecture.md](architecture.md) に従い、固定 TS `176b20258b2082fa92b70abebc07e08e3023caef` の既存 Vue・関連制御を採用する。初回に実端末までの入口を作り、後続は利用者が操作を完結できる単位で接続する。取り込むファイルは対象機能の画面・制御・スタイル・関連試験をビルドできる依存の範囲に絞る。現行 API に不足する機能は対応タスクで契約を照合し、実際に動く API を補う。

## 作業順序と依存関係

8タスクを同じ work に置き、検証済みの段階ごとにコミットする。共通の起動点、接続・store・端末境界と配布入口を順次接続するため、各段階は候補ビルド上で確認できても単独で製品切替を完了できない。共通境界と最終検証を一つの work で管理し、親子 work へ分割しない。作業順は下の `依存:` に従う。

## リスク／留意点

- 現行配布の入口と動いている経路を維持し、採用した経路の実動作・保護・外観が揃ってから切り替える。架空の結果、旧 wire への fallback、旧設定・旧共有 tab の初回移行、TS Web サーバーを製品へ入れない。
- native の要求 ID、受領・拒否・不明・取消、版・許可、機器・接続・run・描画世代、入力所有を確認して接続する。UI の遅延応答除外と、受領済み要求の結果追跡をそれぞれ維持する。
- WorkInspection と RegistrationEditor は利用者判断待ち。候補の記録を T1 で揃え、利用者判断の反映は T7 で行う。既存経路の作業は先行できる。

## テスト方針

- タスクでは変更に対応する既存試験と限定ブラウザ検証を使う。T1 の記録は `cross`、T2〜T6 の接続・所有・状態・保存・権限の変更はタスクごとの独立点検に掛ける。T7 は切替と資産の依存・入口を対象に検証し、`cross` はタスク間の契約を確認する。
- 正式な一式は test 工程でコミット済み別 worktree の smoke にまとめ、タスク内で同じ一式を繰り返さない。隔離データで GUI の操作・保存・端末入力と寸法を観測し、固定基準との同条件画像を期待・実測・差分で残す。独立最終レビューと修正差分の再レビューは review 工程で行う。
- 固定参照は `TS`、Rust ワークスペースは `native` と表記する。対象欄は照合と実装の起点を示し、個別の要求・通知・失敗区分は各利用経路の接続時に確定する。

## タスク

- [x] T1: 採否・固定参照・既存検証の証拠を確定する
      対象: `docs/migration/frontend-audit.md:5`、同`:41`、work `test-result.md:3`、同`:13`、同`:19`、同`:22`。根拠は research の採否・隔離ビルド・baseline の節。
      依存: なし
      AC: AC1, AC6
      検証: 既取得の20利用単位の比較、固定 HEAD、既存単体、source build と隔離ブラウザのログイン表示の証拠・限界を照合して記録する。候補2件は既存代替とコストを記載し、採用状況を明示する。文書のため個別の独立点検は `cross` へまとめる。

- [x] T2: 既存 Vue をビルドし、通常認証から実端末と再接続までを結ぶ
      対象: TS `packages/web/src/App.vue::template`、`packages/client-core/src/net/ports.ts::ConnectionPort`、`packages/web/src/store/StoreAdapter.ts::applySnapshot`、`packages/web/src/term/TerminalRegistry.ts`、native `web/src/client.ts:335`／`Client.start`／`Hooks`、`web/src/terminal.ts`。根拠は design の接続・端末節と現行ログインの一次照合。
      依存: T1
      AC: AC2, AC4, AC5, AC-I4, AC-I5
      留意: 既存 LoginView は `port.login` 成功後に `port.connect` を呼び、現行 `Client.login` は認証後に `start` まで行う。認証処理と `start` を分けて既存の呼び出し契約を保ち、採用 Vue には `port.login` で認証、`port.connect` で `start` を割り当てる。ネストした現行 `Document` から画面用 `SessionSnapshot` へ投影する際は、実際の接続 ID とサイズ所有を使い、既存の flat 構造に合わせてドメイン ID や所有権を新設しない。run と pane 個別の描画確定は現行端末経路で照合する。
      検証: 参照パスと取り込み差分を記録し、Rust が配布する候補で通常ログイン、workspace/tab/pane 選択、確定フレーム表示、実 PTY の入力往復、切断後の再接続を確認する。旧フレーム・入力先・フォーカスの失効を観測し、接続と所有を独立点検する。

      実績: 候補の通常認証/2workspace・split pane選択/実PTY入出力/resize/再接続を確認。T2限定gate完了、Rust埋込配布・全画素一致はD8/D10によりT7/testへ集約。独立点検R1/R2修正済み、R2修正の再点検はfresh finalへ継承。

- [x] T3: 作業場所の編成、設定、モバイルと端末操作を既存導線で成立させる
      対象: TS `packages/web/src/components/Sidebar.vue`、`packages/web/src/components/TabBar.vue::onTabPointerDown`、`packages/web/src/actions/ActionDispatcher.ts::movePaneToTab`、`packages/web/src/theme/ThemeController.ts::applyUiStyle`、`packages/web/src/mobile/MobileShell.vue`／`ExtraKeys.vue`、native `web/src/components/WorkspaceSession.vue::template`。根拠は監査表の shell・設定・端末と design の編成範囲。
      依存: T2
      AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      追加対象: `crates/protocol/src/terminal_launch.rs`、`crates/server/src/runtime/http/terminal_launch.rs`、`panes/terminal_launch.rs` と登録/起動部、`panes/graph_worktrees.rs`の既存bounded観測共有。primary-notesのT3契約を参照。
      独自コマンドの追加対象: `protocol/src/custom_commands.rs`、`runtime/custom_commands.rs`、`panes/custom_commands{,_popup}.rs`、domain内部split/close、既存WS/ownerと採用CommandPopup/KeySettings/現行Client FIFO。契約は`t3-custom-commands.md`。
      設定・入力の追加対象: `runtime/terminal_theme.rs`、`lifecycle.rs`、`ws.rs`、`panes/owner.rs`と通常起動/購読・成功resizeの既存接点、採用`KeyInputController`のsettings解放。契約と一次照合は`t3-settings-completion.md`／`t3-terminal-file-input.md`。画面の色だけでPTY問い合わせ・設定復帰後IMEを同等と判定しない。
      検証: worktree/group と tab/pane の編成・D&D、設定の適用と保存、残りの認証導線、モバイルの選択・キー/IME/タッチ/追加キー、非表示時の寸法と復帰を確認する。組織・設定の状態、認証と入力所有を独立点検する。

      中間実績: terminal-launch current APIと既存Vue作成3経路、保存focus/rename/tab-close接続、旧prefs初回移行除去を候補で検証。共有設定の保存/通知/CASと現在選択対象のpane/tab/workspace閉鎖を追加で実接続検証。項目単位のグループ作成/所属/並べ替え、実Git本体/linkedのatomic所属、ペインD&D、mobile追加キー/実入力/fit/desktop復帰を候補で追加検証。非表示対象/関連worktree一括、OTP/TOTP/追加ログイン設定とworktree専用一覧/既存・新規branch作成も実接続検証。worktree削除・関連一括/非選択閉鎖、端末画像/ファイル・入力モード、設定復帰後IMEとPTYテーマ問い合わせも実接続検証。独自commands 3種と外観/キー設定の残代表を追加で実接続検証。正式T3taskcheck R1/R2の指摘3件を修正し負対照/正例を確認。R2修正の独立再確認はround上限を維持してfresh finalへ継承。T3は隔離Linux候補の限定完了であり、配布入口/正式別worktree smoke/全画素と実機の範囲はT7/testへ継承する。

- [x] T4: エージェントと作業管理を既存画面へ接続する
      D106追加対象: `crates/server/src/runtime/machines/graph_proof.rs`、`panes/graph_jobs.rs`、`panes/graph_delivery/`、`crates/domain/src/graph_links.rs`、採用`LinkPanel.vue`、現行`NativeGraph`と関連試験。通常TriggerのB↔C・同B別paneを既存予約/履歴で検証し、重要境界は独立点検する。
      対象: TS `packages/web/src/screens/screens.ts::SCREENS` と監査表の `ConversationWindow.vue::load/show/cached/generate`、`SessionToolsWindow.vue::dirty/save/sessionKey`、`ScheduleView.vue::refresh/save/run/remove`。関連する native の入口は `web/src/components/WorkspaceSession.vue::template` と監査表の機能別処理。
      依存: T3
      AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4
      遠隔グラフの追加対象: domain `graph_links`/trigger/layout、protocolの専用graph agent wire、machines role/Metadataの需要共有、server bridge/Hub/graph delivery/通常WS、採用Checklist/RekeyPicker/graph storeとcandidate native-graph/Client。D102に従いA所有の登録・配置・通常done/blocked両方向・停止・再接続・選び直しを同じ利用単位で実装する。保存/入力/物理接続/観測の所有はT4独立点検に含め、未対応remote監督/承認代理は明示拒否の残差とする。
      予約の追加対象: 採用 `schedule/ScheduleView.vue`、現行 `web/src/schedules.ts::ScheduleController`、`Client::{scheduleHttp,watchSchedules,unwatchSchedules}` と候補connection adapter。元画面と既存controllerを使い、結果不明を保持する。
      中間実績: 既存予約画面からcurrent ScheduleControllerへ接続し、command予約作成/編集/有効切替/実行/履歴/削除と画面離脱・別browser変更の復帰反映を候補で検証。agent対象投影/desktop reminder/他T4利用単位と正式T4taskcheckは未了。
      追加実績: 既存GraphCanvas/LinkPanelの配置保存、線追加/編集/停止/再開/削除、全体履歴と別接続反映を候補で検証。公開実行回数・停止理由をdomain/CLI/TUI/Webで整合させ、read starvationとoffscreen上限通知を修正して対象単体を確認。agent起動/端末窓・残T4経路と正式taskcheckは未了。
      追加実績: 既存グラフのフォームからshell/名前付きagent2件を連続追加し、実Bound/UUID/名前とargv各1回をブラウザで検証。監督線だけの再試行は起動1回の回帰/負対照を確認。本文decoderの対象単体6件もPASS、本文・要約/メモのUIは後続。
      子会話の追加対象: protocol child_transcript、agent-usageの既存Record/Claude locatorと子用整形、server Broker/Hubのreport_revision・active所属/既存WS conversation経路、採用ChildConversationWindow/Graph viewerとtyped native reader。D46とprivate child-transcript設計・原典算法抜粋を参照。
      子個別usageの追加対象: protocol child_usage、agent-usageの数値accumulator/継続reader、既存ChildSelections/Broker/Reports Trackerとws publication、Client/native-child-usage、既存SubagentUsagePanel/ChildWindow/PaneInfo。D48/D49とroot一次写しを参照。最大4MiB/queryで512MiBまで数値だけ継続集計し、本文取得や親合算に依存しない。
      forkの追加対象: 既存採用AgentForkDialog/ActionDispatcher/agentFork store、現行Client fork methodsと候補owner。preview token/branch revisionと実run、閉鎖後の受領済操作追跡を維持する。通知可否はnativeの既存safe_path判定をプレビューでも共有する。
      fork自動命名の追加対象: ws agent_fork/readiness、既存Names Starts/通常名前観測、関連fork/name tests、management-client/sodactl/TUI/Webのstrict unavailable理由。D51、private t4-fork-names-design.mdと原典候補式を参照。候補/予約を確定表示せず、全量write後の実ordinary観測でのみBoundする。
      Codex子の追加対象: agent-usageの専用fold/streamとsource/codex_children、既存Broker/親report世代と通常WSの選択、既存子一覧/正式履歴/本文/usage画面。D53とroot一次写しを参照。完全EOF前のprefixやlaunch metadataを現在状態として使わず、正式な親子関係と終端を確認する。T4内で接続・対象検証を継続し、基礎読取りだけでチェックしない。
      資源の追加対象: `protocol/src/resource_monitor.rs`、`server/runtime/resource_monitor` と通常WS/Shared/shutdown、Hubの実active root読取り、PTY owned rootの読み取り専用identity、既存採用ResourceMonitor/SystemFooter/formatterとClient。root原典SystemResources/ResourceProcesses・UIを照合し、実測の欠測と単位を維持する。操作/入力proofの寿命を広げない。
      アカウント利用枠の追加対象: `agent-usage/src/source/codex_accounts.rs`、`protocol/src/agent_usage_{accounts,report}.rs`、`statusline_wrap.rs`、serverの既存Broker/Hub・agent_integrations・通常WS、`sodactl/src/statusline_run.rs`、既存Dashboard/Settings/usage storeとtyped native adapter。D62/D63を参照。pane無しCodex取得、実Claude peer報告、元表示を維持する設定導入/解除を同じ利用単位で確認し、未取得や結果不明を偽らない。
      分析生成の追加対象: 既存`UsageAnalytics/AgentUsageReport`、protocolの厳密な分析文書・引用検証、agent-usageのverified末尾抜粋、既存SummaryService/Executor/Hub spawnと通常WS。D66に従い画面を増やさず、明示生成・選択条件・最大12件の資料と取消所有を接続する。対象単体とfake CLIによる限定ブラウザ検証を行い、権限・枠共有はT4独立点検へ含める。
      自動要約の追加対象: 既存要約設定checkboxと共有SavedSettings/Store、Claude親hook/peer proof、Hubの確定完了と既存SummaryService。D67に従い明示opt-inと同prompt/run/reportを確認し、既存生成・保存・排他を再用する。設定共有・off時0回・確定完了時1回・重複と古いprompt/会話の退役を対象検証し、内部scopeと保存の変更をT4独立点検へ含める。
      Copilot履歴の追加対象: `protocol/agent_history`、既存agent-usageのhistory/Copilot locator/本文射影、tasksの固定resume argv、management-client厳密decode、採用PastSessionsと既存typed adapter。D69に従いcore Engineを拡張せず、混在一覧・検索・記録の再検証と単一実起動を同じT4で確認する。
      検証: グラフ、会話本文・要約、履歴再開、メモ/ToDo、サブエージェント、利用状況・資源、予約を実データへ結び、可視時の購読、対象切替、編集と取消・競合・不明結果を確認する。run・選択・保存と権限を独立点検する。

- [x] T5: 質問、通知、拡張、表示面とワークスペースツールを既存導線に戻す
      対象: 監査表の TS `AskController.ts::hydrate/resetForMachineSwitch`、`AskDialog.vue::onSubmit/onViewKey`、`ExtensionApprovalDialog.vue::decide/startDelay`、`WorkspaceView.vue::call/beforeUnload`、`DisplayController.ts`、native `web/src/client.ts::Hooks`。根拠は監査表の質問からファイル/Git までと design の異常系。
      依存: T3
      AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      拡張管理の追加対象: `extension-host/controller/{runtime,reconcile,actions}`・既存trust/ApprovalStore、serverの既存extensions/control/journalとHTTP、採用ExtensionSettings/ApprovalDialog/controller/store。D74とroot一次照合を参照。一覧では最小metadataだけを投影し、全文はcandidate取得時に読む。保存Record全体をロック下で条件照合する削除と受領済み操作の追跡を同じ管理導線へ接続する。パッケージは既存設定枠の後続接続とし、旧形式を導入しない。
      パッケージの追加対象: `extension-package/managed`の既存workerとCheckedSource/monitor、hostの既存登録binding/WriteTicketとserver管理queue/journal/HTTP、採用PluginPackages/設定/controller。D75に従い実FDと配置する同bytesのdigestを照合し、無効導入→明示有効化→project承認を分ける。配置と登録の保存結果、受領後の照会、元の承認取消導線を同じ利用単位で確認する。面数/view定義は表示面・アプリの接続範囲で補う。
      表示面の追加対象: 採用DisplayController/store/面配置とcurrent DisplayClient/FrameHost/DisplayOperations、native-composition/main。D76に従い実metadata/versionで通常面を接続し、原典main・perspective・埋め込みの未了を分ける。
      アプリの追加対象: domainのapp作成/Tab保存、既存apps ConfigChange/Hub/terminal_launchと現在Web codec、採用NameDialog/TabViews/PluginView/TabWorkspace/mobile。D77に従い実workerと永続表示切替、lastworker閉鎖、typed catalog/receiptと実bindingを同じ利用単位で接続する。
      workspace閉鎖の追加対象: `runtime/http/web_management`、`panes/workspace_management/topology`と採用`native-management`。D80に従い実normal grant・revision・slot/Git集合を確認し、対象scopeのapp/viewだけを既存applyで閉じる。既存確認の背景UUID・既定off・cancelと結果不明を検証する。
      標準開発/ファイルGitの追加対象: current apps config固定builtin、既存files/Git ownerと採用NameDialog/TabViews/PluginView/WorkspaceView/display union。D81に従い原典の4種tab-only配置と見た目、current FileOperationsの版・単送信・結果照会、実Git graph文字列を既存SVGへ結ぶ。
      配色/最大化の追加対象: 原典themeVars/固定CSSとcurrent frame protocol/bridge/renderer/Host/NativeFrame/DisplayFocus。D82に従い同一iframeのlive配色、実ユーザー操作でのpopoverと復帰、失効/非表示のcleanup、text空白を検証する。
      検証: 質問/成果物、通知/履歴、拡張承認/管理、表示面/アプリ、ファイル/Git を接続する。回答の単送信と隔離、表示した digest と確認待ち、frame/ack・permit、ファイルの版と結果照会を確認し、所有・権限と保存結果を独立点検する。

- [x] T6: 機器接続と遠隔 Web・desktop を既存導線へ接続する
      対象: 監査表の TS `ConnectionsScreen`／`MachineSwitcher`、`WebPreview.vue::watch/disable/open/reset`、`RemoteDesktopWindow.vue`／`DesktopFiles.vue`、native `web/src/client.ts::Client`、`web/src/components/PreviewViewer.vue`。根拠は監査表の接続・遠隔3行。
      依存: T3
      AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4, AC-I5
      接続管理の追加対象: 採用ConnectionsScreen/injection/native-main、candidate native-machinesと既存MachineClient/MachineOperations、rootのmachineMonitor。D86のroot login・実revision・receipt・catalog失効と遅い応答を限定単体/実SSH候補GUIで確認。原典のレイアウトを保ち、第三欄はnativeが要求する状態フォルダと明示する。
      切替/previewの追加対象: 既存MachineSwitcher/machines/Sidebar、Client退役・editor realm・native-machine-switchとroot normal observer、既存viewerTabs/WebPreviewと現PreviewViewer/共有WebPreferences。D87–D91のroot所有・checked scope・受理済み結果保持とcatalog保存を同じT6で接続する。desktop/vscodeのcatalog種類だけを表示機能の完成と数えない。
      Linux desktopの追加対象: 原典RemoteDesktopWindow/DesktopSettings/Portal helper、current ChildGroup・保存writer・専用machine mux/source fenceと採用native desktop port。D97のdefault-off policy、実peer許可、受領済みCASの所有、単一sourceのdrain、入力解除とJPEGを同じT6で接続する。依存不足・未許可・実helper終了は成功に偽装しない。実OS画素/入力、clipboard/files、他OSと正式T6全体点検は対象限定検査と分けて未了を維持する。
      CDPの追加対象: 原典DesktopCdpView/Devices/Relay/Peer、外部vscode-desktop companionと既存device/relay/E2E、current auth/persist/machine mux/物理fence。D99のBでの招待・任意登録→Aから選択/閲覧/明示操作/fit/停止/forgetとsource/owner失効を同じT6で結ぶ。外部clientはcore Node依存にせず、Windows/WSL自動起動と実VSCode確認を残差として記録する。
      検証: 機器/SSH と切替、実 helper の preview、遠隔 desktop の映像・操作・ファイル/clipboard を結ぶ。許可された接続先、offer/期限、失効、機器をまたぐ値・入力・フォーカスの隔離を確認し、権限・所有・接続の寿命を独立点検する。

- [x] T7: 配布入口を切り替え、重複を整理し、正式検証を準備する
      対象: native `web/src/App.vue::template`、`web/src/components/WorkspaceSession.vue::template`、`web/vite.config.ts`、TS `scripts/ui-style-compare.mjs`、比較手順 `design.md`「検証と画素比較」。
      依存: T4, T5, T6, T8
      AC: AC3, AC4, AC6, AC7
      検証: 先行で動作と保護を確認した経路を通常の配布入口に集約し、参照が外れた再構成 UI・制御・試験・静的資産を整理する。候補の利用者判断を配布範囲へ反映する。実際の静的配布と旧入口の除去を確認し、正式 smoke と全画像比較の fixture・実行手順を揃える。正式な全ケース確認は test 工程で一度行う。

      実績: `web/index.html`・`web/src/main.ts`・`web/vite.config.ts`・`web/tsconfig.json` を採用 Vue（`mountNativeApp`）へ切替（`#soda-native-agent=...` の `AgentTerminalWindow` は維持、旧 `web/src/style.css` のグローバル混入を遮断）。未参照の再構成 UI 29件と `web/candidate-dist/` を整理し、保全 WIP 2件（`WorkspaceSession.vue`/`WorkspaceOrganization.vue`）と利用者判断待ち候補 2件（`WorkInspection.vue`/`RegistrationEditor.vue`、未マウント）を維持。`crates/server/src/runtime/assets.rs` と `http.rs` に `/theme-boot.js`・`/logo.svg`・`/assets/microphoneWorklet.js`・`/fonts/nerd-symbols/SymbolsNerdFontMono-Regular.ttf` を埋め込み登録。`pnpm --dir web build`（`vue-tsc` + Vite 単一 `assets/app.js` + `assets/app.css` + `build-display`）、`pnpm --dir web test` 153files/1282件 PASS、`cross` 独立点検 R1（`http.rs` ルート登録漏れ Must 1件）修正→R2 `CHECK: ok` / `FINDINGS: 0`。正式 smoke・画素比較は test 工程のコミット済み別 worktree で実施。

- [x] T8: 再構成版で有効な不具合修正を既存Vueへ継承する（利用者追補）
      対象: TS/採用 `term/fileLinks.ts::findPathCandidates`、`display/dockDrag.ts::createDockDrag`、`components/WorkspaceView.vue::read/save`、`components/ConversationWindow.vue::watch/close`、再構成 `web/src/terminal-file-links.ts`／`PaneView.vue`／`WorkspaceFiles.vue`／`ConversationSummary.vue`、対応する既存回帰試験。
      依存: T1
      AC: AC8, AC1, AC-I3, AC-I4, AC-I5
      検証: rootが原典と再構成の実装・証拠を比較し、候補を再現して採否を記録。修正前失敗/修正後成功、draft/IME/保存単送信、ドラッグのkeydown/paste/keyup、focus所有の代表操作を限定確認する。入力・下書き状態・所有を扱うため独立taskcheck対象。画像/通知のnative固有条件は後続接続taskにも維持し、未検証を旧Vueのバグと数えない。T3と異なるファイルに限定する限り並行できる。

      T8実績: 数字パス2unit、ブラウザ8件の正例と修正前失敗を確認。独立R1の保存中再読込1指摘を修正しR2 findings0。正式work全体の配布・全画素比較は後続T7/test、最終独立reviewは継続。

## T4 継続チェックポイント：会話・Tools・履歴・要約設定
既存会話/Tools/履歴/要約設定から実current APIへ接続し、本文ページング、メモCRUD/ToDo、旧source成功ACK、実child新tabへの履歴再開、共有CAS設定の解除/復元、要約生成/増分更新/再構築/取消、連続設定変更の最後のdraft保持を隔離候補で確認した。paneなしモデル候補は既存Catalog brokerを使用。限定証拠はtest-result末尾。T4は未完了のまま：全AgentInfo/既読・通知、グラフ端末窓、サブエージェント、利用状況・資源、agent予約対象と正式taskcheckを継続。候補接続のみのため全体受入率は変更しない。

T4グラフ端末窓の中間実績: 既存窓/Host/Clientの単一view合成を結線し、候補の2窓実paint/ACK、pin、実gripによる縮小/移動、A/B入力分離、close、base復帰と続く実入力を検証。復帰時fitの有効入力欠落を修正前unit失敗/修正後同browserで確認。3窓上限・再接続/pin復帰・別tab等の残代表、AgentInfo/利用状況等と正式T4taskcheckは未了。旧attach wireは送信しない。

T4表示状態の中間実績: 受理済owner観測のsince/完了回/共有既読をcurrent WSから既存Vueへ接続。core71/protocol2・server metadata・実2WS/PTYと候補GUIでworking→idle/対象seenを確認。鮮度だけの再描画を抑制。サブエージェント/利用状況・資源/名前/残代表と正式T4taskcheckは未了。全体受入率とT4チェックは変更しない。

T4利用状況の中間実績: 既存集計の実時刻/子file数のnullable provenanceを補い、既存dashboard/pane情報へ結線。core92/protocol2、Web owner6/decoder3/既存Client195+新規1とtype/build、実Claude記録の14→23追記/同run会話切替時の旧数値退役を候補で検証。検出した既存Rust ToDoのidentity分類を負対照/修正後通常並列92件で修正。account/analysis/resources、他providerGUI、subagents等と正式T4taskcheckは未了。

T4資源の中間実績: Linuxの実server/owned PTY採取・共有cache・既存ResourceMonitor/SystemFooterをcurrent APIへ接続。protocol実1件、Web decoder4/Client197、server metadata、実2WSとGUIで値・対象PID・pause/manual/離脱・footer非表示の取得停止を確認。欠測はnull、desktop報告は未取得。正式T4taskcheck・他OS/remote・配布と全体受入は未了。

T4 forkの中間実績: 既存ダイアログから同じ場所/新worktreeへcurrent preview/start/statusを接続。表示観測の単一run競合と確定computedの短絡を実GUIで検出・修正し、実child入力まで確認。受領済操作は閉鎖後も継続し結果不明を再送しない。子命名/notice送信・残代表と正式T4taskcheckは未了。

T4稼働中の子の中間実績: 実初回受領時刻と既存HTTP一覧を既存Sidebar/PaneInfo/Graphへ投影。protocol200/Web owner1・decoder3/type/buildと、実2子の開始/重複/停止/known0/親clear旧行退役を候補GUIで確認。子本文/履歴/usage/送信・他provider・正式T4taskcheckは未了。

T4 agent予約の追加実績: 13ef1598候補の既存GUIで実agent対象に予約作成→手動実行→送信済み履歴→実PTYの指示1回を確認。入力待ちは正式hookと実composerの両方を使用。先のagent対象投影/GUI未了をこの限定経路で解消。desktop reminder/他T4経路/正式taskcheckは継続。

T4子会話・名前の中間実績: 通常WSの実親世代から発行する子選択と安全なJSONL読取を、既存ChildConversationWindow/graph窓へ接続。Source4/protocol2、Web211とtype/build、実CLI/Sidebar/graph/追記/子Stop後の継続/親clear旧本文退役を確認。表示名は同fresh instanceの確定名だけを表示し、修正前失敗/修正後の持続・変更・解除を実GUIで確認。正式履歴/個別usage/送信・残provider・T4全体点検/正式配布受入は未了。

T4子個別usageの中間実績: 子専用の数値と継続走査を既存利用状況欄へ接続。protocol219＋追加overflow1、数値/source4、Web207＋折畳みowner4、実serverの送信前Stop/継続許可未付与と既存本文Stop継続2件、実GUIで本文不要の子数値/重複除外/停止後追記/折畳み再展開/親clearを確認。親の合計・架空cost/modelを流用しない。正式他provider履歴・送信・fork自動命名等とT4全体点検は未了、全体受入率据置き。

T4fork名前/通知の中間実績: 既存Names予約と通常fresh観測へ自動命名を接続。候補/予約2unitとreceipt不明時の解放を実serverで確認、同じ親から2fork/実名worker-fork・-2/各実起動1回とSidebarをGUIで確認。観測Busy周期によるtimeoutを同fixtureの修正前失敗/修正後成功で確認。実worktreeのfirst notice on→sent→本文1回を実PTY/primary描画で確認。閉鎖run清掃1行はmetadataまで、正式clean smokeへ継承。残provider/正式子履歴/送信/アカウント等とT4全体点検は継続。

T4 Codex子一覧/正式履歴の中間実績: 原典の正式lifecycleとbounded stream、実親ファイル継続scan、現行通常WSの同report cache/pagingを既存Sidebar/履歴UIへ接続。pure/source11・protocol2・server3・Web217実試験とtype/build、実GUIで2子/別親除外/終了履歴/再指示退役/未完EOF/親clearを確認。初回GUIの1字欠けは同速度の診断再実行で非再現、入力coalesce/上限の残代表をT3/T7へ継承。本文/個別usage/現在turn/control等と正式T4点検は未了。全体受入率据置き。

T4 Codex子の本文/usageの接続中: 現行child selectionと同じWS/64枠にactive/formal・用途別のnative選択を追加。既存子窓/履歴/usageへexact ReportRef/entryを渡し、原典の正式child headerと数値を読む。D55–D57、private selected設計と実装案を参照。source・protocol・対象server4件、Web213件/type/buildと実GUIで本文/独立数値/Stop後継続/正式entry/親clearを確認。通常入力・Kittyの実Client ACK待ち欠落を負対照で確認し、同owner結合の修正後と最終bundle GUIで成功。現在turn/control・他残代表・T4全体点検は未了。全体受入率は据置き。

T4 Codex現在turn/送信の中間実績: current子fileのmodel/effortと実daemonのidle/working/unknownを既存UIへ接続し、turn走査枠を全親共通64へ是正。原典controller23ケースを再利用し、実GUIで子start/steer各1回・acceptedとdraft消去、親の実9項目checked送信・全量PTY1回・親clear退役を通常binで確認。Codex/Copilotの親利用量も既存dashboard/paneで実追記・会話切替退役を確認。対象server試験の追加検証とT4全体の独立点検は継続。アカウント枠/利用分析・追加providerの子・graph別tab残代表、T5/T6/T7は未了。候補確認のため全体受入率は据置き。

T4グラフ別tabの追加実績: 原典同様に窓を開いたpaneへtab選択が移ることを維持し、実A窓のACK/出力、close後にBを選び直した新ACK/自然focus/実出力と両方向の入力分離を候補GUIで確認。hidden/意図的な遅延frame注入は別の残確認として保持し、元のtabへ自動復帰する新仕様は追加しない。

T4送信の追加検証: 最終通常server試験で子direct/共有上限/用途別選択/名前保護14件と、親checkedの実full1回・同run clear直前失効/非送信およびproject一致2件が成功。親試験の不正なPTY root actor起動だけを修正し、製品のforeground保護は維持。T4残対応へ継続し、正式全体点検/配布受入は未了。


T4アカウント利用枠の中間実績: pane無しCodex枠の0/追記/記録時点を既存Dashboardへ接続。Claudeは既存Settingsから元statusLine表示を保つ導入→実前面peer報告→既存AccountCard→解除で元CRLF bytes復元まで候補GUI確認。Source/protocol/CLI/persist/Webと実server対象20件を確認。離脱後の不要照会停止と256KiB書込み上限を修正し、別件11WIPを含めずチェックポイント化する。cost/分析/残provider、正式taskcheck/配布受入は未完了のまま。

T4アカウントコストの中間実績: 原典の既存card/比較画面を保ち、Claudeの明示cost-state・現行weeklyデータと実statusline報告を単一sessionへ合成。Source8/protocol・CLI/Web対象試験、実serverの合流/取消/世代/部分走査、実GUIの14ドル・model10/unknown4・session1を確認。新規試験の共有エラー期待値を訂正して最終1件も成功。別件11WIPを除いてチェックポイント化。期間分析/残provider/T4全体点検と配布受入は未了、全体受入率据置き。

T4継続中（D65）: 既存UsageInsightsPanelの概要/比較/親子・ツールとCSV/JSONを対象に、原典の数値投影・累計/明示照合・要求時索引を接続する。Source/算術、SQLite数値索引/strict WS、既存Vueの3責務に限定し、保存・取消・所有の点検はT4全体へまとめる。新規画面・NodeDB互換・独自DB基盤は追加しない。

T4期間・ツール分析の中間実績: 既存の概要/比較/親子・ツールへ要求時の数値索引を接続。3providerの重複/明示・累計照合、同じsessionの書換え/追記、保持床、既存の名前と条件/CSV・JSONを維持。Source11、protocol1、persist commit9、Web対象14、実server7、最終通常binとbundleの実GUIで305/前期間100/分類推定と実行推定の分離/filter130/追記145/late collecting reply退役/再入327を確認。reportタブへ条件を渡す既存制御も復元。生成APIと実入力、SQLFULL/hot journal/受理後取消の専用境界、追加provider/remote、正式T4独立点検/配布は未了。候補確認なので全体受入率・T4チェックは据置き、同じT4の残へ継続。

T4自動要約の中間実績（D67/D68）: 既存checkboxをサーバー共有設定と既存生成・保存へ接続。Claudeの同prompt/実前面の完了からブラウザなし生成を確認し、重複・古いStop・off時0回、生成中offの実子孫終了とcache保持、12連続turnの生成起動を実GUIで確認。実ownerの観測開始前Busyで完了を失う問題を修正前GUI失敗/修正後同fixture成功で確認し、元期限内の混雑再試行を追加。server対象9件、protocol2/新CLI1・既存Codex CLI2、Web対象4と型・bundleを確認。別件11WIPを含めずチェックポイント化し、残provider・T4全体点検・正式配布の受入と全体進捗は継続する。

T4 Copilot履歴の中間実績（D69/D70）: 既存の履歴画面と通常cache/record確認/launchを拡張し、混在一覧と検索・削除後拒否・固定argv/cwdの単一実PTY再開を候補GUIで確認。protocol/Source/header/Copilot/tasks/management-clientの対象試験、Web7件・型・bundle、server metadataが成功。重複する新WS試験は追加せずGUIへ集約。Copilotの現会話/親usageと履歴の候補経路は接続できたが、追加provider・要約runner/fork/子・正式T4全体点検と配布受入は継続する。

T5着手（D71）: 既存AskDialog/AskViewer/AskControllerとcurrent QuestionPort/Client control lane、question-artifact-frame/bootstrapを結ぶ。回答の受理/取消/不明、Other・optional single・補足、媒体chunkと表示完了、iframe非確定を限定単体と実GUIで確認する。T4残対応を完了扱いせず、正式T5点検は利用単位全体の接続後に行う。

T5質問の中間実績（D71）: 既存フォームからcurrent APIへ接続し、39対象試験・型/bundle/通常bin・実GUIの6形式/画像音声/Other/optional single/補足/大きい成果物/HTML隔離/表示失敗と再接続取消を確認。iframeからの確定は防止し、送信直前scopeと既知ACK/不明を区別する。通知・拡張・表示面・ファイル/Git、正式T5全体点検と配布受入は未了、全体進捗は据置き。

T5通知の追加対象（D72）: 既存NotificationController/storeとToast/Bell/History/WorkSummary、native notifications/Client/inboxとcompositionへ接続。通常socketの全workspace通知、共有defer/resolved、要約需要、prepare/confirmの移動・描画所有を確認する。既存workspace専用経路と別件11WIPは保持する。

T5通知の中間実績（D72/D73）: 原典のベル/トースト/履歴/案内/音とOS口を維持してcurrent inboxへ接続。46対象単体・候補/所有型/bundle、二browserの共有判断/削除後focus、要約off退役、共有zoom非変更、toastと履歴modalの別workspace移動→実run描画・自動focus・PTY入力を確認。送信済み判断の既知receiptを失う問題と、一時renderer/非active描画の不足を修正前の失敗・修正後成功で確認。拡張/表示面/ファイルGitと正式T5全体点検・配布は未了、全体受入率は据置き。

T5アプリ継続の残確認: アプリ/追加viewを含むworkspace全体の閉鎖・関連worktree一括閉鎖は、通常topologyのprotected比較で拒否される。D77の保護closeはtab/paneのみのため、current閉鎖計画の権限/結果所有へ接続する必要があり未受入。main直操作/prefix、mount、標準file/Gitと合わせT5全体完了前に対応する。

T5アプリの中間実績（D77/D78）: 実Appと独立workerの同時作成・永続perspective・lastworker閉鎖を実装。domain/apps192・server対象170・Web対象61単体とcandidate型/bundle、実Node SDK/既存NameDialog/TabViewsによる作成・worker継続・hidden入力resize防止・再接続・tabview維持/移動/削除・保護tab閉鎖を確認。原典7画面のCSS維持、normal画面の余分な結果行を抑えた。pending結果/canonical catalogの待機漏れと配置読取を実GUIで検出修正。上記workspace全体閉鎖、main direct/prefix/mount、標準file/Git、正式T5点検と配布の保留は維持する。

T5メイン直操作の追加対象（D79）: current display-frame protocol/bridge/script/host・NativeFrame/DisplayFocus、採用PluginView/DisplaySurface/DisplayFrame、原典PrefixRelay/relayFocusとTerminalPane。メインの文字/Esc、許可prefixと禁止操作、actual焦点と版失効、app→terminalの入力漏れなし、ordinary維持を対象試験と実GUIで確認する。

T5 D81/D82限定確認: 拡張なし標準開発tab・ファイル/実Git・placement remount下書きと保存、sameiframe theme/viewport/restore、static text/CSPを実GUIで確認。T5全体の独立点検/terminal mount/desktop provider/正式配布は未了のためチェックは据置き。

T5 terminal mount追加対象（D83、依存D79/D82）: fixedframe protocol/bridge/script/host、採用EmbeddedTerminal/DisplayFrame・native composition/Client/DisplayFocus/resize/graph lifecycle、既存PTY owner/WS grid lease。ACは原典同workspace/readonly実grid/interactive/clip/mobile/cleanupを既存試験と実PTYで確認。状態/入力/所有に関わるためT5全接続後taskcheck対象へ含める。

T5 scriptリンク追加対象（D84）: 原典にあるtrusted HTTP(S) anchorの親委譲を現在の同Port/Frameへ接続。別タブ/opener無しとcurrent/engagement/activationの拒否を対象検証し、T5状態/権限点検に含める。

T5接続完了（D83–D85）: 既存端末mountの実run/共有ACK・grid所有と再接続、実リンクのpopup/opener/Referer、配色/最大化の退行、実配信CSPを候補GUIで確認。独立点検の保存待機1件は修正前失敗/修正後同fixture成功で是正。修正差分の独立再確認をfresh finalへ継承。T6/T7と正式配布受入・全体進捗率は完了扱いしない。

T6接続管理の中間実績（D86）: owner/既存MachineOperations9件とcandidate型/build、既存接続画面の実OpenSSH→native bridge→実Bへの登録/無効/有効/削除4操作、離脱後の同operation照会、実logout後receipt破棄を確認。機器切替・遠隔preview/desktopとT6全体点検は継続し、候補の限定実績として全体進捗率は据置き。

T6切替の中間実績（D87–D90）: Client/realm/概要/投影/切替の対象試験とcandidate型/build、実SSH A/Bの同UUID端末往復・paint/入力分離・B選択中のroot管理画面・root logout/reloginを確認。実物理更新とdraft/保存、遠隔preview/desktop、T6全体点検・正式配布受入は継続。D91閲覧catalogのprotocol/Web対象試験成功だけで画面接続済みとは扱わない。

T6追加実績（D90–D94）: 同scopeの実SSH物理更新・旧socket解放/新入力とlocal下書き往復、root共有viewer catalogの対象契約/所有試験、既存プレビュー画面の実local/SSH helper・HTTP/WS・2browser同期・改名/並替/同iframe文書保持を確認。原典のpopover時機の不具合は修正前GUI失敗/同fixture修正後成功で是正。previewのCLI/hidden/失効/再起動等の残代表、desktop/CDP/outbound producer、T6全体点検・正式配布は引き続き未完了。

T6追加実績（D95）: 実Bペインのsodactl要求を既存previewへ表示し、別画面/別workspace中の待機と復帰時だけのaccept、物理再接続後のfresh helper/CLI open、削除後のunwatch/viewers空を確認。原典由来の再接続時閲覧選択喪失を修正前単体失敗/同試験と同GUI成功で修正。desktop/CDP/outbound・正式T6点検と配布受入は未完了のまま。

T4残対応（D96）: Copilot現在会話の手動要約/更新/再構築/cacheを、原典と既存runner/記録読取を再用して接続する。対象はagent-usage Source summary、server summary record/jobs/storageと元cache参照点、Web agent-summary decoder/ConversationWindowと対応試験。入力元と実行側IDを区別し、同FD header/cursor/保存時の原典照合・古い表示退役を確認する。T4全体taskcheckで状態/保存/権限を点検、ACはT4既存AC2/AC4/AC5/AC-I1/AC-I2/AC-I4へ対応する。

T4追加実績（D96）: Copilot現在会話から既存要約画面の生成/増分更新/再構築/cacheを接続。Source9・Web17・server29対象試験と型/bundle/通常bin、実GUIの各1回生成・cache非生成・同run会話切替後の旧結果退役/新本文だけの生成を確認。ヘッダー/右クリックに残ったCopilot除外も解除し、原典template/CSSを維持。外部モデル品質、Copilot自動/通知要約、追加provider/遠隔・正式T4全体点検/配布受入は未了のまま。

T6 CDP候補の追加実績（D99–D101）: 原典DesktopCdpViewと外部companionを専用Rust lane/current hash registryへ接続。実Chromium/実SSHで招待・登録、B一覧から接続、画素、閲覧時の非入力、明示操作・日本語DOM・fit・停止・再接続・解除と正常終了を候補で確認。停止時の共有mux退役通知競合と、初回status失敗時のlease保持を負対照で再現し修正。protocol1件・Web21件/型/build・server一意34件を確認し、実VSCode/Windows/WSL自動起動、T6全体taskcheck・正式配布受入を完了とはしない。全体進捗率は据置き。

T4遠隔グラフの中間実績（D102–D104/デバッグD1）: 既存GraphCanvasからA所有のBノード登録/配置保存、done・blocked各両方向の実PTY1回、停止中の非送信、物理再接続後の非再送と新規送信、Bのpane消失後の同機器rekeyと線/位置保持を通常binで確認。新capabilityのWeb受入漏れを負対照付きで修正し、B workspaceの実選択DOMとA所有graph保持も確認。正式T4全体点検/T7埋込配布・全画素比較、両側remoteの線/remote監督・承認代理等は未了。候補確認のためT4チェックと全体受入率は据置き。

## T4 D106 限定接続チェックポイント
両遠隔の通常Trigger（別B/C、同B別pane）を既存GraphAgent/Tail/予約/履歴へ接続し、84domain/24Web/22serverと採用Vueの実SSH client・PTYで確認した。再接続baseline・新規completion、無関係pane非入力、既存A↔Bの退行確認を含む。T4全体は未完了のまま、remote監督・承認代理と全体点検を継続する。詳細はtest-result D106。

D107のT4追加対象: domain `graph_links/supervision.rs`、server `graph_delivery.rs`・`graph_delivery/{supervision,authority,remote_pair}.rs`・`graph_jobs.rs`、採用LinkPanelとNativeGraph。遠隔監督の構成・失効・履歴と回数不変を既存試験と限定実PTYで検証する。遠隔Approvalは次の残差として拒否を維持。

D108のT4追加対象: domain `graph_links.rs`/`graph_links/message.rs`/tests、server `graph_delivery.rs`/`graph_jobs.rs`、採用LinkPanel/NativeGraph。遠隔notifyの同blocked round・Tail本文/no-reply・回数と履歴を確認し、遠隔delegateは全入口で拒否する。重いbuildはD107とまとめ、未検証を受入へ計上しない。

T6再起動の追加実績: 保存済み遠隔WebプレビューをA通常再起動後に同じcatalog UUIDで復元し、旧ready要求・frame/viewer退役、新helperで実HTTP/WS再表示、削除/unwatch/B設定不変と両server正常終了を候補GUIで確認。単一行・直接資格再照会なしの限定証拠であり、実Portal/他OS・残T6接続・正式配布を受入済みとしない。

T4 D107/D108限定実績: 87domain/27Web/型検査、server限定35成功とD109で修正した1ケースの通常3回成功、採用Vueの監督・承認通知の実SSH client/PTY GUIを確認。D109は画面出力を既存自然stdout fixtureへ修正し、期待resolvedを維持した。監督通知のused0・構成/label、承認notifyのTail/同round非再送/解決取消を確認し、遠隔delegate拒否は維持。正式T4taskcheck/cross/fresh final/配布と全体受入率は据置き。

D110のT4追加対象: `protocol/src/{graph_agent.rs,pane_invocation/approval_reply.rs}`、`machines/src/control.rs`とwire、server `bridge/graph_agent`・`machines/graph_proof.rs`・`panes/{graph_jobs,graph_delivery,graph_remote_input,approval_reply,owner,hub,mod,remote_approval_recipients}.rs`と関連試験、Web machine-model/既存machine test。先に型・protocol/capabilityの短検査、次にB→C/同Bと混成の実入力・取消・exact cleanup/通信枠・衝突を確認する。型・静的点検後の未コミット隔離候補ではUI/domain入口を開いて検証し、入口・capabilityだけを先にコミット/配布しない。正式T4は未完了のまま。Armed後のrealm終了・recipient切断の実channel確認を対象に含め、同一offer衝突の両実登録順・通信枠飽和・受理入力中の停止は実証が揃うまで未検証とする。

D110対象試験の補助: `panes/prompt_input/scheduled_fixture.py` は既存show_blocker()を呼ぶfull-approvalフラグだけを追加し、実Idle観測→番号付き承認を既存runtimeで成立させる。初期blockedのbaselineを新規承認とみなす変更や、検出条件・10秒待機の緩和は行わない。

D110期限の追加対象: `runtime/agents/binding.rs`と`panes/work_binding.rs`。長期offerが最初のGraphDeliveryProofの4秒deadlineをBindingScope経由で再使用しないよう、元request/epoch/run/GraphSelectionだけを既存read-only authorityとして保持する。初回Tail/noticeの元proof、各Arm/Decide/CLIの新規proof/pinと物理入力のguardは維持。修正前の6.2秒GUI失敗を根拠に、同じ遅延の成功とsource画面変更後0byteを確認する。

D110通常GUIの中間実績: lease保持・物理callback重複ロック・初回proof期限の誤保持を修正し、通常v4で4経路連続（遠隔間/同遠隔/ローカル→遠隔/遠隔→ローカル）の一回返答とduplicate拒否・他対象非入力・履歴/回数を確認。Commit後6.2秒待機も成功し、別source画面変更では一回CLIを拒否して0byte。realm/recipient実終了の2件と形式的なT4全体点検、配布受入は未了のまま。全体受入率は据置き。

T4 Codex自動要約の追加実績: 既存Settings→Codex形式の実PTY hook/私有rollout→ブラウザなしの同turn完了→隔離Claude runner1回→再接続後の既存cache表示と重複Stop0回を通常候補で確認。新実装なし、実Codex provider/要約実行モデル全体と区別する。以前の「Codexから自動生成までの実ブラウザ未了」の一代表を補い、T4全体点検・他残差は継続。

T4グラフ窓の追加代表: 通信順を保った実フレームのFIFO遅延を、A窓→base/B tab明示選択の間に挟み、続く新B begin/ACK・自然focus・独立した実出力とB入力、ACK後の旧A入力/HTTP resize0を通常候補で確認。順序を入れ替える不正な試験と、保留したcontrol返答を解放前に待つ試験は失敗記録として区別する。製品変更なし。document.visibility hiddenや別物理接続の全組合せを受入済みとはしない。

D111のT6追加対象: protocol desktop_view、server desktop_share/{session,worker,helper,line_writer,frame}とrun/専用relay/proxy、採用DesktopSettings/RemoteDesktopWindowとnative-desktop-port/Client/desktop-settings、対応する既存試験と利用手順`docs/desktop-sharing.md`（20paths）。既存source CAS/物理fence/ChildGroupのままdefault-off設定、明示許可、テキストread/write/cancel・offを結線し、元期限・世代と8192 UTF-16上限、UI同期の古いawait退役を確認する。AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4, AC-I5。正式T6 taskcheck/実Portal/他残差は継続。

D112のT4追加対象: `protocol/{agent_report,agent_usage,agent_integrations}`、`sodactl/{agent_hook,agent_integrations}`、`agent-usage/{conversation,history,source,source/history,source/conversation}`とAGY固有reader/scan、`tasks::InitialLaunch::resume`、server `pane_invocation`/`panes/hub`/`agent_usage`/`agent_integrations`と既存WS・owner/storage、採用Settings/ActionDispatcherとnativeのstatus/conversation/history/usage projectionおよび対象試験。AGY設定→報告→現在本文/数値→履歴からの再開を既存画面で完結し、原典と既存nativeの認可・CAS・取消所有・固定argvを使う。個別の汎用基盤や新workへ分割しない。AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4, AC-I5。正式T4 taskcheckと残るprovider/AGY別能力は継続。

D112の限定検証: AGY設定→実前面からの開始報告→既存会話/利用量/履歴検索→解除を隔離GUIで確認し、実PTYの失効・保持済み証明・graph抑止・null購読への復帰と、CLI/TUIの種類集合を対象試験で確認。履歴固定argv/record再照合はdomain試験、実vendor/modelとGUI再開の受入は含めない。共通Copilot source watchの古いnull期待値はD111でも同じ失敗のため、次T4バッチで期待値を更新して実行する（別work・個別の細分taskは作らない）。正式T4のチェックは未完のまま。

D113のT4追加対象: `protocol/agent_report,agent_usage,agent_integrations,graph`、`pty/linux/observation,observation/proc`と既存classifier、`sodactl/agent_hook,pane_invocation,agent_integrations,graph_reads`、`agent-usage`の固定Muse locator/body/history/数値cache、`tasks::InitialLaunch::resume`、serverの既存報告/前面/publication/graph/settings/usage経路、採用Vueとnative projection/codec/Client、TUI予約の種類集合、および対象試験。環境消去時のMuse設定→正規報告→既存会話/数値/履歴/固定再開→解除を一つの利用単位にし、同じT4で検証する。AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4, AC-I5。正式チェックは全体残差とともに継続。

- D113限定チェックポイント: Museの既存連携設定・認証SessionStart・現在本文/記録数値・履歴の実一回再開とcwdを、通常binary/採用Vueの隔離GUIで接続確認。環境消去・別pgrpは専用祖先確認で対応し、境界の対象試験/独立checkpointレビューを記録。ToDo/子/fork/runner・期間/枠と正式T4受入は残す。T4のチェックと進捗加点は変更しない。

D114のT4追加対象: `agent-usage/src/source/{todos,report_excerpt}.rs`と既存対象試験、採用SessionToolsWindow/ConversationWindowと既存native adapterの利用操作確認。AGY/MuseのToDo表示・再読込・最新不正/空/別streamと、同じ現会話の手動要約入力/cache/source退役をまとめて完結する。AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4。新work・技術層別の細分taskは作らず、既存Source/ownerと原典の処理を再用する。

D114限定実績: AGY/Muse ToDo・分析抜粋の対象17件、同ID不正置換の修正前2FAIL→適用後PASSと独立差分点検、候補VueのToDo/取得不能理由と共通手動要約/cache/source退役の隔離GUIを確認。新しい要約実装・画面を追加せず既存の共通経路を利用。正式T4全体のチェックは引き続き未完。

D115のT4追加対象: `agent-usage`の既存child Source/scanとMuse/AGY/Copilotの固有fold/公表本文/個別数値、`protocol/{codex_children,child_transcript,child_usage}`、server `agent_usage`の既存owner/selectionと`ws/conversation`/publication、既存Vueの子一覧/履歴/子窓/利用量panelとnative adapter/Client/strict decoderおよび対象試験。稼働中の子から公開本文とMuse/AGY自身の数値を見て、正式終了後に履歴から再選択する一連操作でまとめる。AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4。未知/未走査/非公開を0や本文にせず、現在のCore2/Claude/Codex制御を維持する。

D115限定実績: 全agent-usage199件と後続Source5件、protocol/Webの対象、実WS新4/既存関連3、実Muse代表GUIの公開本文・個別数値・正式履歴再選択・端末focus復帰を確認。需要/読取ID/focusの接続不具合は修正前失敗→最終同GUI成功と独立差分点検を記録。実vendor/MSPモデル・effort/forkと正式T4全体受入は継続し、チェック/進捗率は据置き。

D116のT4追加対象: `agent-usage/src/source/provider_{children,selected}.rs`と閉じたモデルprojector、serverのMuse専用MSP/既存child_group・agent_usage/provider_children・ws/agent_fork・panes/fork_child/readiness、既存Vue子ラベル/NativeSubagents projectionとstrict child/fork decoder・既存ContextMenu/NativeFork。liveモデル/effortと同pane/worktreeの明示分岐を既存入口で確認し、純domain/Web→MSP所有/型→限定実WS/GUIの順でまとめて検証する。AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4。正式T4のチェックは残差全体の完了後。

D116のnative client追加対象: `management-client/src/agent_fork.rs`、`sodactl/src/agent_fork/flow.rs`、`tui/src/view/tab/agent_fork.rs`と`agent_fork/worktree.rs`。既存fork専用DTO/ラベルとCLI確定操作を同じ利用単位で揃え、Core Engine2種は変更しない。AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4。正式T4のチェックは継続。

D116実機確認からの同一利用単位内の補完: `pty/linux/observation/proc`→`agent-observation/tracker`→既存server agents worker/owner/Hub/reportのMuse resume参照を原典ProcessMatcher/SessionServiceに沿って接続する。対象試験は閉じたargv単体・既存observation一式・実PTY/WSの表示需要、正規hook競合、旧run退役、ブラウザなしfork読取。fork noticeの入力欄証拠と最終入力guardのMuse接続も同じ対象に含め、汎用入力の追加対応は行わない。AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4。正式T4チェックは未完を維持。

D116の可視観測補完: `agent-observation/src/{limits,screen,detect,detect/tests}.rs`を同じ利用単位に含める。Museの可視最大60行を既存予算内で扱い、Qwen30行/厳密入力captureを維持する。現在枠から離れた信頼確認の対を拒否しつつ回答済み見出し単独を誤拒否しない。VT回帰の修正前後と同providerの実GUIで確認し、可視soft-wrapがある場合の既存入力制約は未対応として区別する。正式T4は未チェックのまま。

D116限定チェックポイント: Museの子モデル/effortと既存CLI/TUIのfork DTO、現在の正規resume参照、同場所/新worktreeの一回分岐と新会話への最初の通知を、対象domain/WS・通常binary/既存Vueの隔離GUIで確認。実GUIから判明した出力確認の境界・可視観測範囲・回答済み見出し・複数行本文後の継続を修正し、各回帰の修正前失敗と修正後成功/独立点検を記録。可視soft-wrapの既存入力制約、Copilot fork等の他残差と正式T4全体受入は引き続き未了。進捗台帳は据置き。

D117のT4追加対象: `agent-usage/src/source`の選択済みCopilot home、serverの閉じた`copilot_fork`と既存Broker/ChildGroup/pane_invocation/Hub/fork/readiness/owner、`agent-observation`のfork専用入力枠確認、既存management-client/CLI/TUI/Webのfork DTO/ラベルと既存試験。現在のCopilot会話から同場所/新worktreeへ一回分岐し、正しいNEW ID/cwdと選択した最初の通知を既存導線で確認する。Core Engine2と通常graphを広げず、未送信/送信後不明と物理所有を区別する。AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4。正式T4のチェックは残差全体の完了後。

D117実CLI確認からの同一利用単位内の補完: `pty/linux/observation`・`agent-observation/{lib,process}`・既存server agents worker/owner/Hubとprotocol Reports内部resumeを共用し、Copilot別pgrpの正規hookと入力前の正規resume参照を接続する。raw argvは公開せず、同UID/session/tty・最初のprovider境界・leader/current foreground・pin/image/epoch・個体一度の条件を維持する。既存WS fixtureと私有native actor（開発時cc）でNEW/SourceResume、正規hook優先と旧run退役を検証する。AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4。正式T4と全体率は引き続き据置き。

D117限定チェックポイント: Copilot現在会話から同場所/新worktreeへの一回分岐、NEW ID・実cwd・Ready、明示trust後の初回通知と実localhost echoを通常candidateで確認。別pgrp起点と正規resume参照を既存Museの所有/失効へ接続し、負対照→正例88件・新/関連WS7件、Web261・native clientと型/通常binを確認。通常Copilot Idleやgraph配送は広げず、正式T4全体受入・残provider/期間分析/runnerは継続。


D118のT4追加対象: 既存履歴再開→直接起動agent→正規hook→現在会話の接続。`pty/linux/observation`とserverのreport origin/寿命の前面照合を、shellの一般job境界を保って補う。既存Vue/CLIの要求・argv/cwd・pane/run選択は変更せず、修正前に失敗した同じ隔離GUIで会話本文まで確認する。AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4。正式T4は未チェック。

D118限定チェックポイント: AGY履歴の一回再開→新pane/run・固定引数/実cwd→元の会話本文を既存Vueで表示する通常操作を確認。ACK後一回のCLIフックでStartupを確認し、修正前の同じassert失敗→修正後成功を記録。新実PTY/WSで引数由来参照・正規報告優先・実体交代失効と旧run拒否、共用Muse/Copilotの関連3件も成功。一般入力/forkの権限は増やさず、捕捉失敗時のfail-closedを文書化。正式T4と進捗台帳は残差全体の完了後に同期する。


D119のT4追加対象: 既存UsageInsightsPanel/UsageAnalyticsPanelの期間・種類・親子/ツール・CSV/JSONを維持し、`agent-usage/{insights,source/insights,muse,agy}`とserverの単一数値index/broker/muse_msp/既存history・report導線、protocol/Web codecを5種へ接続する。数値parser共用・型付きMuse投影・EOF/offset/再試行/公平性・同取引保存・本文/args非保存を短い対象試験で先行確認し、通常binary/assetsと隔離GUIで操作を確認する。独立点検は保存/cursor/プロトコル・所有の境界が対象。AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4。新画面/旧索引救済は追加しない、正式T4は残差全体の完了後。

D119限定チェックポイント: 現利用量と共有した数値検査・5種cursor/公平性・Muse EOF/1回/再試行・AGY toolsを210 domain/1 protocol/Web3/型で確認。通常candidateと既存Vueで5種・種類別数値/ツール・追記/再入/CSV/JSON、実SQLiteの本文/引数/生ID/絶対path非保存を確認。Source/取引の現行保存のみで移行処理なし。追加server unit実行と正式T4全体受入は残実装とまとめる。全体率は据置き。


D120のT4追加対象: `protocol/agent_summary`、`runtime/agent_summary/{record,settings,executor,catalog,jobs}`と通知report、関連WS、採用`AgentToolsSettings`とnative summary codec。要約専用7種の設定→モデル候補→一回生成→保存/再表示と通知の同設定を既存導線で完結させる。core2専用IDとsource/report5種は広げず、追加5種のresume拒否・日時保存・runner別argv/認証・出力・取消の境界を確認する。Cursor固定SDK adapter/任意依存は製品配布と同じ信頼境界で準備し、不在時をunavailableとして扱う。AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4。独立点検は設定保存/所有/プロトコル/資格情報の接点、正式T4は未チェック。

D120共用導線の追加対象: `protocol/agent_usage_analysis.rs`、`web/src/usage-report.ts`と既存試験、採用`dashboard/UsageAnalytics.vue`の元5実行先と`native-main.ts`の共有設定writer。分析を7選択へ独自拡張せず、元5種類を同じ固定executorへ接続する。AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4。

D120分析の実接続で追加した対象: `runtime/ws/usage_analysis.rs`の暫定未対応拒否を削除し、既存`panes/tests/agent_conversation_ws::usage_analysis_ws_cancel_is_connection_scoped_and_settles_fake_child`も元5選択/不正要求/接続別取消/物理終了の範囲で更新する。AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4。要約7種と分析5種の入口の結合点は独立修正点検を行った。

D120限定チェックポイント: 要約専用7種と元分析5種の既存設定/実行/保存の結線を、protocol/Web/Nodeと新serverの関連73件、通常binary/既存Vueの隔離GUIで確認。旧Window guard・分析WS拒否・応答2種validatorの回帰を修正し、修正前失敗と同一操作の成功/独立修正点検を記録。CursorのSDK無しはunavailable、SDK実モデル/実資格情報は未検証。D119の追加server2件も実行済み。正式T4の残会話source・remote代表・全体受入は引き続き未チェック。

D121のT4追加対象: `protocol/agent_report`のtyped source/start、`sodactl/agent_hook`、既存agent-integrationsとWS graph導入、`agent-usage/{conversation,history,source}`、`tasks/InitialLaunch`、`pty/linux/observation`と既存Hub/ownerのresume/report寿命、management-client/TUIのhistoryと採用Vue/native codec。Grok/Cursorの現在本文→既存メモ/要約、履歴検索→一回再開→同じID/現在cwd/新runを同じ利用単位で接続する。AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4。typed UUID/本文/重複・部分・置換を短い対象試験で先行確認し、既存所有・FD・親報告・起動境界は独立点検する。正式T4は残差全体の完了後。

D121限定チェックポイント: Grok/Cursorのtyped source、本文・メモ/要約用共通reader、既存「すべて」の履歴検索と一回再開を接続。新filterや新画面は追加しない。domain/protocol/tasks543・CLI9・PTY6/Web271/server8、通常pair/既存Vueの両providerを確認。現在のUUID/cwd/run・本文、親hook優先/実行体交代/旧run、保存先/重複/安定FDの境界を限定点検した。既存Vueの不正日時表示を1条件で修正し、同じGUIの修正前失敗・修正後成功/修正点検0。Grok/Cursor数値等の残差と正式T4は継続。

D122のT4追加対象: `protocol/{agent_usage,pane_invocation}`と閉じたCursor親使用量型、`agent-usage`のGrok ledger/Cursor pure集計と既存source、`sodactl/agent_hook`、serverの既存pane invocation/Hub/report generation/usage read/HTTP/WS/analysis authority、Cursor hook設定、Web codec/nativeUsageと採用DashboardView/PaneInfoViewの出所・effort投影。現在利用量を既存2画面と分析current_usageまで同じ利用単位で接続する。AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4。安全な数値・exact FD・1024byte encode・重複/invalidを先行し、headless初回hook/同ID別世代/子・別run/無効snapshot/同run workspace移動の境界を限定点検、通常pair/隔離既存Vueで確認する。正式T4は継続。

D122限定実績: exact Grok台帳とCursor親afterの現在数値を既存ダッシュボード/ペイン情報・HTTP/CLI/分析資料へ接続。通常pair/採用Vueで両種の値と別会話への切替時消去、Cursorfresh設定のversion1/start+afterを確認。短いdomain/protocolとCLI11/Web17・Vue型/Vite、対象server14、scope/失効の独立修正点検を完了。Grok/Cursor子・条件付きToDo/graph等の残差と正式T4/cross/freshfinalは継続し、T4をチェックしない。

D123のT4追加対象: agent-usage既存provider_children_fold/provider_children/provider_selectedとGrok専用fold/closed Updates locator・任意model probe、protocol codex_children/child_usage/child_transcript初回witness、server agent_usage/provider_childrenと既存WS/selection/publication、既存NativeSubagents/native-composition/strict codec/Clientと採用子一覧・履歴・本文・利用量欄。現子一覧→子自身subtree台帳→正式終了後のopaque履歴から本文/利用量の一連操作をまとめ、Grok実装を別技術層workへ分割しない。AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4。重要な状態/FD/選択所有は限定独立点検、文書/表示は全体点検へ。正式T4は未チェックを維持する。

D123限定実績: Grokの現在子一覧（birth witness付き・任意model/effort）→子自身subtree台帳（120/$0.10・親99999と分離）→正式終了後のopaque履歴から公開本文・子自身利用量を開く一連操作を既存Vueへ接続。protocol --no-default-features check＋245件、agent-usage 224件（Grok9件・history16件含む）、Web codec14＋candidate18＝32件・vue-tsc・Vite build、通常release sodaによる隔離GUIと対象server8件が成功。独立点検の予算枯渇・重複終了2件を修正し再点検Must/Should0。T4の残差・正式T4/cross/fresh final・committed別worktree smoke・埋込配布切替・T6/T7は継続し、T4チェックと進捗率82.7%/完全67.2%は据置き。

D124のT4追加対象: `crates/agent-usage/src/source/todos.rs` のGrok/Cursor共通ToDoスナップショット読取（既存WS/SessionToolsWindowを再用）。AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4。`source::todos::` 12件と別コンテキスト独立点検Must0/Should0を確認。重いserver再ビルドは後続バッチへ集約し、正式T4チェック・進捗率は据置き。

D125のT4追加対象: `protocol/{cursor_child_report,pane_invocation}`、`agent-usage/{cursor_child,source,source/provider_selected}`、`sodactl/{agent_hook,pane_invocation}`、server `agent_integrations/grok_cursor_hooks`・`agent_usage/cursor_children`・`agents/binding`・`pane_invocation`・`panes/hub`・`ws/{conversation,publication}`、Web `child-usage`・`codex-children`・`native-composition`と対象試験。Cursorの`subagentStop`/子`afterAgentResponse`→`store.db` WAL複製lineage＋任意protobuf context→既存終了履歴の公開本文/`cursor-db`利用量を接続し、現在子一覧は推定しない。AC: AC2, AC4, AC5, AC-I1, AC-I2, AC-I4。独立点検Must3/Should2修正後Must0/Should0、protocol/agent-usage/sodactl/Web34・vue-tsc・Vite・server7件PASS。正式T4チェック・進捗率は据置き。
