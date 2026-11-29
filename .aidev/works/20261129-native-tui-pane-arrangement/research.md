# 調査　通常TUIで同じタブのペイン配置を調整する

## 調査の問い

- Q1　元版の入替え・移動・置換・境界調整で、木、フォーカスと実行はどう変わるか。Rustで再利用できる部分はどこか。
- Q2　既存キーと両立する入口、全ペインに届く選択UI、拡大時と停止時に選べる範囲は何か。
- Q3　操作前後のレイアウトと全元runをどう照合できるか。応答喪失や再表示時に、どの時点まで入力を閉じるか。
- Q4　実TTYで画面、PTY、保存、ACKの順序をどう観測するか。再利用するfixtureの前提は何か。

## 判明した事実

TSは主担当の一次照合による。以下の `packages/…` は固定参照 `/workspaces/sodashitsu-main-live-assistant-agents` の `176b20258b2082fa92b70abebc07e08e3023caef` に相対。Rustの `crates/…`、`scripts/…`、`docs/…` は `/workspaces/sodashiitsu-rust` に相対。変更前のRust起点は `bbf449d2`。以下のF番号を実装アンカーと申し送りから参照する。

### Q1　配置変更と実行の寿命

- **F1 入替え**　TSの方向入替えは `neighbor` で対象を得たあと、同じタブの二つの葉IDを交換して移す側へ保存フォーカスを設定する。木の形と比率は保持する。方向候補は該当軸の直近祖先から反対側の部分木の先頭の葉を見る。Rustの方向選択は同系の祖先探索に加えて、元と候補を稼働集合に限定する。 [TS `packages/server/src/session/SessionModel.ts:1059` / `:1073` と `packages/server/src/session/LayoutTree.ts:91` / `:139`、Rust `crates/tui/src/navigation.rs:176` `pane_in_direction`]
- **F2 辺への移動**　TSは同じタブの別ペインを指定し、元の葉を外して片側を失った分割の兄弟を引き上げ、相手の辺へ比率0.5の分割を挿入し、移す側へ保存フォーカスを設定する。左・上は新分割の先頭、右・下は後方に元のペインを置く。新規UUIDは分割に割り当て、既存ペインと実行を使う。 [TS `packages/server/src/session/SessionModel.ts:1090` `moveToEdge`、`packages/server/src/session/LayoutTree.ts:56` `remove` と `:78` `insertAtEdge`]
- **F3 置換**　TSは二つの葉を交換してから閉じる側を除き、ペイン登録と関連表示を整理して、拡大を解除し移す側へ保存フォーカスを設定する。閉じる側の実行だけを回収し、その終了と新しいレイアウトを通知して保存する。異なる二つの葉が必要なため、タブは存続する。 [TS `packages/server/src/session/SessionModel.ts:1117` `replacePane`、`packages/server/src/session/SessionService.ts:1257`]
- **F4 境界調整**　TSは選択ペインの直近の親分割だけを対象にし、軸が一致する場合に右・下で先頭側の比率を増やし、左・上で減らす。対象のペインが親分割のどちら側にあるかで符号は変わらない。比率は0.05〜0.95に収める。Rustの既存 `ResizeSplit` は指定した分割への値の代入と保存前の検証を持つ。現行の検証は有限かつ0より大きく1より小さい値を許容する。 [TS `packages/server/src/session/LayoutTree.ts:101` `setRatio`、`:113` `resizeBy` と `LayoutTree.test.ts:125`、Rust `crates/domain/src/operations.rs:98` / `:290` / `:494`、`crates/domain/src/validate.rs:22` `layout`]
- **F5 Rustの木と実行管理**　`Edit` は `ClosePane`、`SplitPane`、`Zoom`、`ResizeSplit` を持つ。入替え、既存葉の辺移動、置換の操作は未実装。既存の木編集とフォーカス修復は `remove_leaf`、`split_leaf`、`set_focus`、`repair_focus` にある。アクターは `Change.added` から新規端末runを割り当て、`Change.removed` に載るペインを停止・回収して、保存・公開を行う。 [`crates/domain/src/operations.rs:98` / `:157` / `:194` / `:208` / `:243` / `:264` / `:310`、`crates/server/src/runtime/panes/topology.rs:38` `apply_change_report` と `:90` `apply_change_inner`]
- **F6 保護の範囲**　`State::plan_edit` は前後のアプリ／ビュー束縛を比較する。保護対象はworkspace ID・cwd・project、tab ID、メインアプリのpane ID、binding。木の中での位置は比較項目に含まれない。保護された束縛の削除やscope変更は拒否される。 [`crates/server/src/runtime/panes/topology.rs:18` `plan_edit`、`:297` `protected`]

### Q2　キー、対象選択と既存UI

- **F7 Rustのキーと対象数**　通常入力のprefix表では既存の `P/x`、`c/,/&`、`N/W/D`、`z/v/-`、`h/j/k/l`、`n/p`、`1..9`、`u/m/[`、`O/F/S/H/G` などが割当て済み。`A` と `r` はこのmatch表で空いている。現行のworkspace pickerは物理行数で切り詰め、数字1〜9を受ける。machine pickerは選択行が見えるよう描画範囲をずらす。Rustの状態の上限は64ペインなので、配置の相手選択を一桁や表示中の行に限定すると全候補に届かない。 [`crates/tui/src/input.rs:577` / `:726`、`crates/tui/src/view/tab.rs:2918` `pick_workspace`、`crates/tui/src/view/tab/machine.rs:774` / `:814` `choose` / `list_frame`、`crates/domain/src/lib.rs:13` / `validate.rs:124`]
- **F8 表示上の選択と拡大・停止**　ペイン管理の元はTUIのactive、拡大ペイン、初期フォーカスの順で取り、保存されたグローバルフォーカスは別に取得する。ペインの巡回はローカルのactiveだけを更新するため、保存済みのフォーカスと異なることがある。既存の `focus_request` と `validate_management_focus` は可視の稼働集合が非空なら元のペインのrunを要求し、空なら拡大ペインまたは保存されたタブ内フォーカスを使う。既存方向選択は拡大中は動かず、稼働ペインだけを参照する。前workは停止・拡大中の個別管理を実TTYで検証した。 [`crates/tui/src/view/tab/pane_management.rs:201` `manage_displayed_pane`、`crates/tui/src/connection/tab.rs:1044` / `:1154`、`crates/server/src/runtime/panes/tab_management.rs:99`、`crates/tui/src/view/tab.rs:2426` / `:2459`、`../20261129-native-tui-pane-management/test-result.md:573`]

**F9 UIの比較。** それぞれ開く、確定・取消、キー、復帰の挙動が確認できる既存実装を並べる。

| 実装 | 開く | 確定・取消とキー | 復帰 | 根拠 |
| --- | --- | --- | --- | --- |
| TSの境界調整 | `prefix+r` でresize mode | `h/j/k/l` または矢印ごとに0.05ずつ即時更新。Esc、Enter、`r` はmode終了 | キーごとの確定結果を保って通常操作へ戻る | `packages/client-core/src/keys/bindings.ts:379`、`packages/client-core/src/keys/ResizeMode.ts:5` / `:13` |
| Rustのペイン終了確認 | `Ctrl+B x` で対象名・短いIDと影響を表示 | 単独の物理読み取りの `y` で確定。 `n`、Esc、Ctrl+Cで取消。Enter、貼り付け、マウスでは確定を拒む | 旧状態または予定した復帰先を照合し、描画・ACK・最終確認を経て証明済みの実行へ戻る | `crates/tui/src/input.rs:614`、`crates/tui/src/interactive.rs:283` `guard_physical_close`、`crates/tui/src/view/tab/pane_management.rs:101` / `:104` / `:352` / `:618`、`docs/tui.md:84` |
| Rustの機器選択 | `Ctrl+B m` で一覧。workspace・tab・ペインへ順に進む | 上下で行を選び、Enterで利用可能な行を確定。Escで取消。スクロール表示で選択行を追う。ペイン選択は表示行を実際のUUID・Targetへ対応付ける | 取消は元の証明を使って復帰を試み、証明不能なら切断案内へ。切替完了時は描画済みのシーケンスとACKを確かめて入力を開く | `crates/tui/src/input.rs:588` / `:643`、`crates/tui/src/view/tab/machine.rs:152` / `:511` / `:774` / `:917` / `:1083`、`docs/tui.md:16` |

TSのドラッグによる置換はbusy条件で確認画面を出す。既存の確認ダイアログは既定で取消を選択し、`y/Y` で確認、`n/N` とEscで取消、左右・Tab・`h/l` で選んだボタンをEnterで実行できる。 [`packages/tui/src/actions/TuiDispatcher.ts:954` `replacePaneWithDrag` / `:969` `confirmReplacePane`、`packages/tui/src/modes/dialogs.ts:260` / `:284`]

### Q3　照合、受付と入力の境界

- **F10 可視集合と全元run**　端末レイアウトdigestは木、拡大ID、端末IDの集合を含む。木にはsplit UUID、軸、比率、子順序が含まれる。前workの `TabProof` は可視run、`pane_slots` は指定workspaceの全タブにある端末のrunと稼働有無を取得する。`observed` は対象workspaceの保存構造、全workspace ID、保存focus、該当slotを照合に使う。対象sourceの明示名だけをhash入力でnullにし、`LabelCheck`で元の値を独立に照合する（元名をtrimして同一視する意味ではない）。型とhelperには現行の改名・終了向けの制約があり、actor側の証明helperはprivate。 [`crates/domain/src/model.rs:178` `terminal_layout_digest` / `:191` `Layout`、`crates/protocol/src/local_tui.rs:19` / `:132`、`crates/server/src/runtime/panes/pane_management.rs:50` / `:137` / `:160` / `:213`]
- **F11 専用通信と結果区分**　既存のペイン管理はprivate local routerで認証済みセッションと接続grantを検証し、アクターに送る。本文・応答の上限は128 KiBで、TUIは現行の型とHTTP statusの組合せを検証する。型で無変更を確定できない504・切断・不一致はUnknown。状態だけを読むWSでgrantを得た場合も、サーバー照合が完了するまでその接続を保持する。照合では取得し直した候補のrunを元の期待値にしない。 [`crates/protocol/src/local_tui.rs:50` / `:55`、`crates/server/src/runtime/http.rs:286` / `:1001`、`crates/server/src/runtime/http/pane_management.rs:15`、`crates/server/src/runtime/panes/mod.rs:1458`、`crates/server/src/runtime/panes/hub.rs:1736`、`crates/tui/src/connection/pane_management.rs` `classify` / `Endpoint::manage_pane`、`crates/tui/src/connection/tab.rs:629`、`crates/tui/src/view/tab/pane_management.rs:492`]
- **F12 復帰と終端の再照合**　既存のペイン管理は入力gateを入れ、文脈確認、更新、復帰先照合、再描画へ進む。表示を始める `display_tab` はACK完了前に戻り得る。通常ループが再描画待ち、接続の安定、保留イベントなし、各投影の描画とACKを確認してから `finish_pane_management` を呼び、入力を閉じたまま最終verifyを行う。照合後は終端の新しい描画で閲覧・マウス用の描画証明も更新する。`display_tab` のReturn破棄はタブ／子workspaceの変更に従う。 [`crates/tui/src/view/tab/pane_management.rs:201` / `:492` / `:618` / `:719`、`crates/tui/src/view/tab.rs:826` / `:3120` / `:3157`]
- **F13 物理読み取りの境界**　通常Viewerは `read_batch` から一読み取りの操作境界を判定し、一緒に届いた他の入力を隔離する。制限されたscopeの管理操作は境界から外し、案内を出す経路で通常入力を保持する。固定ペインは別の `Interactive::route` 経路も通る。終了確認では元の物理読み取りを確認し、制御応答やマウスが除去されたあとに残った `y` を単独確認として扱わない。未完の貼り付けは破棄状態のまま終端まで追跡する。 [`crates/tui/src/view/tab.rs:1218` / `:1269` / `:1365`、`crates/tui/src/interactive.rs:151` / `:199` / `:283` / `:382` / `:1222`、`crates/tui/src/input.rs:302`、`crates/tui/src/view.rs:1221`]
- **F16 IDと本文の予算**　Rustの `new_id` は乱数取得失敗を `Entropy` として返すUUID v4生成helper。検証はnil・重複IDを拒否し、木の深さ16、エンティティ数8192、ペイン数64、名前等の文字列16 KiBを上限とする。前workは完全な構造を `observed_digest` の32 bytesに束縛して応答する。ペインごとの完全な名前を64件そのまま渡すだけで約1 MiBになり得るため、現行private管理の128 KiBは全名称を全長で返す用途に足りない。 [`crates/domain/src/lib.rs:13` / `:20` / `:42`、`crates/domain/src/validate.rs:4` / `:13` / `:22` / `:124`、`crates/protocol/src/local_tui.rs:51` / `:132`、F10]

### Q4　実TTYの観測と作業境界

- **F14 fixtureの前提**　旧 `receipt_for` は画面全体で最初に見つけたCHILDを使う。上下分割等では選択ペインと一致しない。前workは選択UUIDのstatus PID、完成VTの同じCHILD、ペイン・run付きACK、PTYの新しい入力への応答を対応付けた。旧ready helperの全画面消去前提と、通常タブ用の見出し順も、分割／固定ペインで失敗原因になった。 `OrdinalHandler.request_seen` は最終verifyの要求を見た時点で候補ACKが既にあることを確かめる。HTTPを転送する前の保留とアクター受付後の保留は別の観測で、受付後の保存所有にはサーバー試験の `pause_next_domain_save` がある。 [`scripts/smoke_terminal_tab_management.py:72`、`scripts/smoke_terminal_pane_management.py:46` / `:56` / `:224` / `:385` / `:456` / `:675`、`crates/server/src/runtime/bridge/local_tui/tests/pane_management.rs:104` / `:373`、`../20261129-native-tui-pane-management/test-result.md:324` / `:328` / `:494`]
- **F15 進捗の境界**　TSの別タブ移動は宛先タブに既存ペインを挿入し、空になった移動元の親を処理する。新規タブ移動は新しいタブIDを持つ。同じタブの配置変更と別の経路で、台帳の `T9.02.pane-management` は現時点で `remaining`、重みは1/36。 [`packages/server/src/session/SessionModel.ts:941` / `:955` / `:989`、`docs/migration/progress.json:1714`、`docs/migration/progress.md:503`、[本work要件](requirements.md)]

## 影響範囲

Rustの木編集と保存・PTY回収、private local通信、通常TUIの操作・表示・入力再開、実TTY検証と利用手順が連なる。変更点を既存の順に追う入口はA1〜A7。別タブ／別workspaceの経路と進捗の扱いはF15に従う。

## 実現性 / リスク

- F5〜F6の `Change` とactor経路を使えば、ペインを再起動せずに木を変更し、置換で回収する一つを指定できる。置換は停止を始めた後に保存・公開できない場合があり、無変更を証明できる拒否として扱うと復帰先を誤る。既存の効果報告と結果不明の分類が先例となる（F11）。
- F2とF10から、文脈作成時と更新時に分割UUIDを別々に生成すると、同じ見た目の木でも予定していた更新後digestが一致しない。IDの予約・保持は設計で決める。可視runの一致だけでは非表示runの交代も検出できない（F8、F10）。
- F8の既存証明をそのまま使う場合、可視runがある状態で停止ペインを元の操作対象にすることはできない。全停止でも選べる元は限定される。停止した相手の列挙と、停止した元からの復帰は別問題で、候補表に値を並べるだけでは実現しない。
- F7とF9から、最大64ペインの選択UIは、接続先選択のスクロール表示を参照できる。相手候補に許可するペインと確認時の照合は配置操作の用途に合わせて決める。候補の表示範囲と、現在の実行を操作できるかの判定は独立する（F8、F10）。

## 実装アンカー

| ID | 既存のファイル・シンボル | 確認する責務 |
| --- | --- | --- |
| A1 | `crates/domain/src/operations.rs::Edit/Change/SessionDocument::plan/remove_leaf/split_leaf/resize/set_focus/repair_focus`、`model.rs::Layout/terminal_layout_digest`、`validate.rs::layout`、`crates/domain/tests/operations.rs:46` / `:147` / `:237` | 木、現行のUUIDと比率の検証、既存runを回収しない変更の構成（F1〜F5、F10） |
| A2 | `crates/server/src/runtime/panes/topology.rs::plan_edit/apply_change_report/protected`、`panes/pane_management.rs::manage_terminal_pane/proof/observed/pane_slots`、`panes/tab_management.rs::validate_management_focus`、`panes/mod.rs::Operation/Hub::call`、`panes/hub.rs:1736` / `:1952` | 保護、所有権、受付前と受付後の区分、非表示run（F5〜F6、F8、F10〜F11） |
| A3 | `crates/protocol/src/local_tui.rs::TabFocus/TabProof/PaneWitness`、`crates/server/src/runtime/http.rs::local_terminal_router/receive_body`、`http/pane_management.rs::manage`、`crates/tui/src/connection/pane_management.rs::Endpoint::manage_pane`、`connection.rs::bounded_body_with_limit` | private通信、型の制約、上限、結果分類（F10〜F11） |
| A4 | `crates/tui/src/input.rs` のprefix分岐 / `discard_input`、`interactive.rs::read/read_batch/guard_physical_close`、`view.rs::Controls::handle_outer`、`view/tab.rs::handle_normal_outer/is_boundary/handle_batch_action` | 開くキーと物理読み取り、固定ペイン・遠隔での案内分岐（F7、F9、F13） |
| A5 | `crates/tui/src/view/tab.rs::focus_direction/display_tab/resume_input`、`view/tab/pane_management.rs::Pending/manage_displayed_pane/pane_reconcile/finish_pane_management`、`view/tab/machine.rs::choose/list_frame/picker`、`connection/tab.rs::TabSelection/TabRestore/read_tab_state/focus_request` | 一覧の表示・選択、候補の復帰、ACK後のgate、同じscopeのReturn（F8〜F12） |
| A6 | `crates/server/src/runtime/bridge/local_tui/tests/pane_management.rs::private_pane_flow_preserves_original_surviving_run/stopped_pane_and_revoked_grant_keep_accepted_save_owned`、`crates/tui/src/interactive.rs:1222` / `:1232`、`crates/tui/src/view/tab/pane_management.rs:754` | grant、受付済み保存、物理読み取り、閉じる確認の既存試験（F13〜F14） |
| A7 | `scripts/smoke_terminal_pane_management.py::selected_receipt/launch_split/gates/stopped_and_zoom/fixed/remote`、`scripts/smoke_terminal_workspace_management.py::one_outer_read`、`scripts/smoke_terminal_tab_management.py::fence`、`scripts/smoke_terminal_agent_fork.py::LocalTap`、`scripts/smoke_terminal_viewer.py:143` `hold_http_response`、`scripts/smoke:11`、`docs/tui.md:76` / `:84` | 実TTYの観測と固定binaryのスモーク、利用者向け手順（F14） |

配置専用の新設位置・名前は未確定。既存の親moduleに対応する候補は以下のとおり。既存の共通経路へ追加する案とdesignで比較する。

| 既存の親 | 新設位置の候補 |
| --- | --- |
| `crates/server/src/runtime/panes/hub.rs`、`crates/server/src/runtime/http.rs` | `crates/server/src/runtime/panes/pane_arrangement.rs`、`crates/server/src/runtime/http/pane_arrangement.rs` |
| `crates/tui/src/connection.rs`、`crates/tui/src/view/tab.rs` | `crates/tui/src/connection/pane_arrangement.rs`、`crates/tui/src/view/tab/pane_arrangement.rs` |
| `crates/server/src/runtime/bridge/local_tui/tests.rs`、`scripts/smoke` | `crates/server/src/runtime/bridge/local_tui/tests/pane_arrangement.rs`、`scripts/smoke_terminal_pane_arrangement.py` |

## 実装時の注意

- 同一IDの別runを負対照に使うときは、表示した過去の期待値と、差し替え後に観測する最新状態を別に持つ。ACKは画面に現れた候補のrunへ結び付け、更新の一回性は操作種別を見て数える。前workはpre-ACK／post-ACKの保留とfresh入力を別に観測した（F10〜F12、F14の `gates`）。
- matcherを画面全体の先頭CHILDや固定の見出し順に置かない。通常タブ、分割、明示固定ペインで期待する完成VTを分け、元のTTY属性に戻るところまで測る。前workでは `last` と `delayed_before_send` がtermiosを実測した。 [`scripts/smoke_terminal_pane_management.py:201` / `:218` / `:675` / `:696`、F14]
- 同じ読み取りのゴースト入力、貼り付けの開始・終了が別の読み取りになる場合、取消や復帰直前のキューを、通常入力再開後の新しいバイトと分けて観測する。制限scopeは拒否の案内と同一読み取りの通常入力の到達を両方確認する（F13、A6〜A7）。
- 負対照を作る場合は、固定した正例binaryで先に目的のassertionを通し、実際の変異で目的の失敗を観測する。次の変異前にソースの実cmp・SHA・modeを復元し、同じ保存正例を再実行する。 [`../20261129-native-tui-pane-management/test-result.md:33` / `:118` / `:244`、`../../conventions/regression-negative-control.md`]

## design への申し送り

- **キーと候補選択**　F7の空きキー `A` や `r`、F9の矢印・Enter・Escを候補に、単一の配置入口か境界調整を別の短い導線にするかを評価する。相手の全候補（最大64ペインの状態でも、通常は元を除いた数）が上下・スクロール等で選べることと、画面の短いIDに対応する完全UUIDを確定時に検証できることを要件に結び付ける。方向操作と一覧の役割を決めるときはF1・F8の稼働制約を明記する。F16の本文予算には、画面用の名前だけを有界にして実際の保存名と完全な構造の照合を維持する案がある。
- **境界調整と取消**　元版は即時更新型で、Escは最後の比率を保存したまま終了する。今回のAC-I1/I2に沿う案は、方向操作で境界の予定値を変え、確定キーを押すまで保存しない方式。比率／境界のプレビューと、0.05刻み・上下限・軸不一致時の表示をF4と照らして決める。置換の確認はF9のRust側の単独キーと取消を規範にする。画面で終了対象を確認し、Enterで閉じられる元版の確認UIとの差を設計で明記する。
- **復帰先と拡大・停止の行列**　操作ごとの拡大維持・解除、混在時の停止元と停止相手、全停止、候補ゼロ、実行無しの復帰を整理する。TSの置換での拡大解除（F3）、既存Rustの可視run制約（F8）、利用者の局所選択と保存focusを別々に検証する要件（F10）を判断材料にする。空の可視runを名乗ることで既存証明を迂回しない。
- **編集開始時の照合**　AC6の「確定前」には相手や方向を選ぶ時間も含まれる。選択後に初めて全元runを採る方式では、その間の非可視run交代を新しい初期値として受け入れる恐れがある。編集開始時の全元run・構成・保存focusを後続の準備と更新へ維持できる方法を決める（F8、F10）。
- **予定した木と副作用**　辺移動で生成するsplit UUIDを文脈・更新・応答不明後の照合で同じ値にする案、または同等に予定木を同定できる案を比較する。UUIDのnil・衝突、木の予算、実行の同一性を検証する。予定していないペインの追加・回収が無いことは `Change` で示し、保護対象の削除や束縛変更は既存の共通保護を通す（F2、F5〜F6、F10、F16）。
- **復帰と通信**　既存の証明helperを共用する場合はprivateの公開範囲と改名固有項目を精査する。更新前、予定した更新後、実表示のACK後を照合し、入力gateを最後まで閉じる。更新結果が不明でも自動再送せず、確実な拒否・取消は元の証明へ、予定後状態を確かめられる場合はその実行へ戻る。照合不能時の案内とTTY復元も通常経路で検証する（F10〜F14、AC6/7・AC-I4/I5）。
- **検証の分担**　木・actor／TUI・復帰／実TTY・利用手順の三つを候補とし、実TTYでは単独操作だけでなく同じタブで一続きに調整したあと、元の実行へ新しい入力が届くことを確認する。T9.02の別タブ／別workspace移動は後続の独立した利用経路として扱い、今回の完了だけで1/36を加算しない（F15）。
