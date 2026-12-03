# 調査：通常TUIの連携グラフ、ライブ端末窓、ペイン追加

変更前の現状を記録する。[要件](requirements.md)と、主担当が固定TypeScript版を直接確認した[一次照合メモ](primary-notes.md)を入力とする。Rustの調査結果は以下の実装箇所に紐づける。候補と未確認事項は後段に示す。

## 調査の問い

- Q1 — グラフの構成・線・fork・配送履歴・更新の観測に使える現在の入口、形、上限、管理権限は何か。
- Q2 — 実行回数と上限の正本はどこにあり、既存の表示に何が届くか。
- Q3 — 一つのライブ窓で描画・入力・マウス・貼り付けを再利用し、終了・失効後に通常端末へ戻るには何が足りないか。
- Q4 — 既存タブ内のペイン作成、エンジン開始、監督線設定と、途中結果の確認に使える入口はどこか。
- Q5 — 開閉・確定・取消・フォーカス・キーの操作をどの既存画面に揃え、何を実機で確かめるか。

## 判明した事実

### グラフの読取り・設定・購読（Q1）

- F1 — `graph_read` はパラメータなしで、Hubが認証済みの同一サービスの通常grantを確認して、観測時点の `workspaces → tabs → panes` を返す。アタッチ接続をWS入口で拒否する。ペインは `terminal` / `app`、名前、run ID、エージェントの種別、取得できる子件数を持つ。作業の進行フェーズや観測時刻・構成revisionはこの応答に含まれない。端末の稼働・停止はrunの有無、エージェントの種別と子件数は取得されたときに表示できる。 [読取り入口](../../../crates/server/src/runtime/ws/graph.rs#L208) [Hubのgrant確認](../../../crates/server/src/runtime/panes/hub.rs#L1886) [観測の型](../../../crates/server/src/runtime/panes/graph.rs#L31) [既存Vueの表示](../../../web/src/components/GraphPaneCard.vue)
- F2 — `graph_links_get` は `{revision, paused, links}`、`graph_fork_origins_get` は `{revision, origins}`。同じ永続グラフから取得するが、fork由来の関係は設定線とは別のデータである。全ペイン64、設定線512、fork由来記録512が現行上限。`graph_links_update` は `base_revision` と最大64操作のパッチ、最大128KiBのWS入力を受ける。規則は `trigger`（`done`/`blocked`、本文、出力行、busy時の取り扱い）、`supervise`、`approval`（モード、出力行）。本文8KiB、実行上限は最大100。編集操作は同じ線種の設定変更で、端点や種類を指定する操作は追加側にある。 `PauseAll`、`PauseLink`、追加・編集・削除は既存操作。サーバー側の配置用操作もあるため、設定線操作と端末内だけの配置を区別する。 [WSの振り分けと上限](../../../crates/server/src/runtime/ws/graph.rs#L21) [Hubの読取りと保存](../../../crates/server/src/runtime/panes/hub.rs#L443) [規則とパッチ](../../../crates/domain/src/graph_links.rs#L21) [線の編集](../../../crates/domain/src/graph_links.rs#L640) [fork投影](../../../crates/domain/src/graph_links/fork_origins.rs) [全ペイン上限](../../../crates/domain/src/validate.rs#L122)
- F3 — 線・fork・履歴等の要求はWSの一つのpending枠を使う。通常grantの取得・Hubへの受付・キュー受理直前のgrant検査を通る。取得は2秒、保存は8秒の期限で、保存系の期限切れは `outcome_unknown`。保存受付後に画面や接続を閉じても保存効果が残り得る。保存結果の読直しと、更新の再送は別の操作になる。 [要求と期限](../../../crates/server/src/runtime/ws/graph.rs#L109) [応答公開](../../../crates/server/src/runtime/ws/graph.rs#L232) [受付後保存](../../../crates/server/src/runtime/panes/hub.rs#L482) [永続化](../../../crates/server/src/runtime/panes/hub.rs#L750)
- F4 — `graph_settings_watch`、`graph_history_watch`、`graph_limit_watch` はそれぞれ同じ管理WSに一購読を持つ。Hubで同一サービスの通常grantを確認し、UUIDの購読IDを返す。解除は一致する `subscription_id` を要する。設定watchは `unread`、`current {revision}`、`readback_required` の状態を扱い、書き込み準備後の最新状態を送る。履歴・上限イベントは別枠で、購読に追いつけない場合はgapを出す。上限イベントは線IDと上限、履歴イベントは結果とsequenceを持つ。 `graph_history` は `{link_id?,limit?}` を受け、最大6400件・WS本文上限までの新しい順の結果を返す。履歴は起動中のリングで1線50件まで、プレビューは200文字。これらはワークスペース構成や現在runの変化を全面的に通知するwatchではない。 [購読と電文](../../../crates/server/src/runtime/ws/graph/runs.rs#L21) [通常grantの確認](../../../crates/server/src/runtime/panes/mod.rs#L1407) [改訂の状態](../../../crates/server/src/runtime/panes/mod.rs#L564) [履歴の保管](../../../crates/server/src/runtime/panes/graph_history.rs#L12) [履歴の応答上限](../../../crates/server/src/runtime/ws/graph.rs#L41)
- F5 — `sodactl` の `graph_reads::wire` は `Projection`、`Settings`、`Link`、`History` を厳格に検査する。UUID、全64ペイン、名前上限、重複、線・履歴の上限や規則を確認している。現在はCLI内のprivate型で、`AgentRequest` の解決やCLIエラー変換も同じファイルにある。`management-client::Method` に既存の `GraphRead`、`GraphLinksGet`、`GraphHistory` と有界な応答検査があるが、一覧描画用のwatchや線更新の列挙は確認できなかった。純粋な型検査の共用を検討でき、CLIの出力・短縮ID選択までTUIに移す必要はない。 [CLIの型と検査](../../../crates/sodactl/src/graph_reads/wire.rs#L34) [既存のRustクライアント](../../../crates/management-client/src/lib.rs#L64) [CLIの呼出し](../../../crates/sodactl/src/graph_reads.rs#L310)

### 実行回数の正本（Q2）

- F6 — 正本は `graph_links::Document` の各 `Link` にある `Usage.used`。配送前の永続予約で増加し、対象の同じ予約が実PTYに何も書かなかったと確定した場合にだけ払い戻す。対象の線を再開する際には条件に応じリセットされ、監督線はこの利用枠を消費しない。保存された結果をHubが公開する。従って `used` は当該線の現在の枠の消費数であり、送信成功数でも監査履歴の件数でもない。 [正本と予約](../../../crates/domain/src/graph_links.rs#L79) [増減の規則](../../../crates/domain/src/graph_links.rs#L560) [再開の扱い](../../../crates/domain/src/graph_links.rs#L680) [永続化後の公開](../../../crates/server/src/runtime/panes/graph_jobs.rs#L715)
- F7 — `serialize_public_links` は現行の公開線に `used`、`last_slot`、利用枠の世代を含めない。公開済みの `paused` は手動停止または上限到達を含む。予約と払戻しでは設定revisionが変わらず、`publish_graph_revision` は同じ値を再送しない。履歴は成功以外も記録し、欠落・切詰め・再起動があるため、履歴や上限の通知を `used` に換算できない。現行のCLI `Link` とVue `graphLinks` は許されたフィールドを厳格に検査するため、既存電文に値を追加するなら双方の復号・出力契約・回帰試験が影響を受ける。 [公開形](../../../crates/domain/src/graph_links.rs#L148) [改訂の重複抑止](../../../crates/server/src/runtime/panes/hub.rs#L839) [履歴の結果](../../../crates/server/src/runtime/panes/graph_history.rs#L56) [CLIの形](../../../crates/sodactl/src/graph_reads/wire.rs#L210) [Vueの形](../../../web/src/graph-links.ts#L115)

### ライブ端末と入力境界（Q3）

- F8 — 通常TUIには同じTTY上で投影を一時停止して一覧を表示し、復帰時に投影を再開する経路がある。`pause_for_overlay` は `pane_unsubscribe_all` を確認し、`write_overlay` で旧フレームを無効にし通常入力を止めてから描画する。 `resume_paused_tab` は現在の投影から再描画・入力復帰を進める。 `view::run` の単独ペイン入口は外側のTTYを新しく開き代替画面へ入るため、そのままグラフ内でネストできない。描画と入力の部品は通常タブの方が包括的で、単独ペイン側の `Job::Mouse` は処理を送らず捨てる。 [オーバーレイの開閉](../../../crates/tui/src/view/tab.rs#L2587) [単独入口のTTY所有](../../../crates/tui/src/view.rs#L150) [単独ビューのマウス処理](../../../crates/tui/src/view.rs#L875)
- F9 — `pane_subscribe` は接続内でペイン・runに対する投影を所有する。`pane_confirm` は同じ接続で送った最新未ACKの、終了していない投影の識別子を照合する。 `pane_unsubscribe` / `pane_unsubscribe_all` は購読を除去し、ペインを停止しない。通常タブ側は描画完了からACKを送り、確認済みの対象への通常入力を再開する。 `pane_input` とHTTPの `resize` は現在のrunと認証済みの接続を検査する。サーバーのこの入力・resize経路には、WS購読を一つのクライアントだけに与えるTSの attach/resize 優先権に相当する排他的な制御は確認できなかった。接続を閉じても他の認証済みクライアントが操作する同一PTYを勝手に止められない。 [WSの投影と入力](../../../crates/server/src/runtime/ws.rs#L2278) [ACKと入力](../../../crates/tui/src/connection/tab.rs#L1698) [HTTP resize資格](../../../crates/server/src/runtime/http.rs#L907) [Hubの再確認](../../../crates/server/src/runtime/panes/hub.rs#L1970)
- F10 — 通常タブの `Interactive::Owner` / フレーム情報は接続・入力対象・表示世代を扱う。`handle_mouse` は描画済みの座標と内側の端末モードを確認して選択や転送を振り分け、`finish_clipboard` は開始時の所有と対象が一致する結果を使う。画像は `Projection` と画像フレームの描画経路にあり、通常タブは画面書込みの完了後にACKを行う。窓での外側の表示領域の調整と、別クライアントにも影響する実PTYのresizeは別の効果。既存TUIの外側リサイズは主に再描画とACKで扱われ、グラフ窓が実PTYリサイズの所有者になる入口は未特定。 [入力所有](../../../crates/tui/src/interactive.rs#L19) [マウス座標](../../../crates/tui/src/view/tab.rs#L1602) [画像貼り付けの所有](../../../crates/tui/src/view/tab.rs#L3683) [画像とACK](../../../crates/tui/src/view/tab.rs#L3815) [単独ビューのリサイズ](../../../crates/tui/src/view.rs#L907)
- F11 — `ExtendedKey::parse` は基本CSI uとXTermの修飾形式を読み取る。`encode` はCtrl+Enterの `\r` を通常CRへ畳み、`allows_local_binding` はCtrl+Enter・Alt+Escを含まない。連続するESCは曖昧な端末返信・貼り付けの先頭との境界に関わる。現在のデコーダーからは、折り畳み後のCRを通常のEnterから区別できない。TTYの画像プローブとは別に、グラフ用修飾キーの交渉や旧端末の代替キーは未特定。 [修飾の解析・符号化](../../../crates/tui/src/input/extended.rs#L15) [折り畳み後のルーティング](../../../crates/tui/src/input.rs#L535) [ESC境界](../../../crates/tui/src/input.rs#L980) [既存の実入力境界試験](../../../crates/tui/src/input/tests.rs#L671)

### ペイン追加と途中結果（Q4）

- F12 — 現行のローカルTUI splitは、`soda-connection-id` と表示中のペイン・runを含む現在のタブに束縛される。分割は現在のプロジェクトまたは元ペインのcwdと元のshellを使い、成功時は選択ペインとrun、レイアウトdigestを返す。HTTPによるタブ・ペイン編集には、成功・確実な拒否・受付前拒否・結果不明を分ける既存例がある。これらそのままで、グラフから任意の既存タブを指定して、名前・engine・監督役を一度に設定する入口は確認できなかった。 [splitの受付](../../../crates/server/src/runtime/http.rs#L683) [分割の効果と戻り値](../../../crates/server/src/runtime/panes/hub.rs#L1673) [結果の区別](../../../crates/tui/src/connection/tab_management.rs#L8)
- F13 — `Broker::submit_launch` / `begin_launch` は認証済み通常接続のclaimと操作記録に基づいて一度だけ受け付け、現在のワークスペースと実行環境を再確認して既存の `InitialLaunch` を使う。 `reserve_operator_pane` の既存経路は指定ワークスペースに新しいタブを作るか、専用のワークスペースを作る。デスクトップ起動はdeviceと専用会話に紐づき、既存タブに追加する処理の直接の入口ではない。 forkの準備・結果照会も元の会話を必要とする別規約。既存タブで新規engineを起動するための新しい受付の要否と、利用可能engine判定をそのタブのcwdに当てる方法は未特定。既存のlaunch所有・準備・実spawn・receiptの考え方は再利用候補となる。 [通常のlaunch受付](../../../crates/server/src/runtime/operator_requests/launch.rs#L32) [現在の作成先](../../../crates/server/src/runtime/panes/operator_jobs.rs#L410) [専用会話の利用可能engine](../../../crates/server/src/runtime/operator_requests/desktop.rs#L51) [実起動の準備](../../../crates/tasks/src/file.rs#L351) [TUI forkの入口](../../../crates/tui/src/view/tab/agent_fork.rs#L165)
- F14 — 監督関係は現行の `supervise` 設定線を使える。 `Patch::Add` は両端が現行の端末であること、両端が異なること、改訂と規則が適用できることを検査する。既存の本体には「ペインを作成、engineを起動、監督線を設定」の途中結果を横断して取得する一つの `receipt` は確認できなかった。領域ごとの既存の成功識別子と拒否・不明が接点になる。 [線の端点と規則](../../../crates/domain/src/graph_links.rs#L640) [既存launchの記録](../../../crates/server/src/runtime/operator_requests/records.rs#L201)

## 操作の比較（Q5）

| 画面 | 開閉・確定・取消 | キー・フォーカス・入力 |
| --- | --- | --- |
| 固定TSのGraphView、GraphDialog、GraphTerminal | グラフを開き、クリック/Enterで既存ペインの1窓を開く。`Esc` は段階解除。窓は `Alt+Esc` でグラフ、`Ctrl+Enter` で通常端末へ。線・ペインはフォームで確定し、作成したIDを後続操作に使う。 | Tab・矢印、ドラッグ、背景移動はグラフへ。ライブ窓で端末キーと貼り付け、マウスを扱い、閉鎖やlostで窓の所有を解放する。以上は主担当の固定版確認による。 [一次照合メモ](primary-notes.md#選定と出所) |
| RustのGit一覧 | `show_git` で通常投影を止め、`Enter` で差分へ、`Esc` で戻る。取得の所有が変わったら旧結果を使わない。 | 端末内の一覧で上下・左右を扱い、フォーム外や古いフレームの入力を隔離する。読取りでのtask破棄は参照できるが、保存受付後の変更には別の扱いが必要。 [Gitの操作と画面](../../../crates/tui/src/view/tab/git.rs#L104) [接続と要求の所有](../../../crates/tui/src/view/tab/git.rs#L572) |
| Rustのエージェントfork | `show_fork` で確認画面を描き、利用者のキーで確定・取消を分ける。元の画面または子の現在runへ戻る。 | 確認前のキー、貼り付け、失効中の入力を通常ペインへ流さない。取得や操作後は現在の対象の復帰を待つ。 [fork画面と取消](../../../crates/tui/src/view/tab/agent_fork.rs#L165) [入力境界の試験](../../../crates/tui/src/interactive.rs#L1062) |

- F15 — 主担当の固定版追加照合では、GraphViewは24×5セルをノードの初期配置に使い、画面の最小寸法を27×11とし、現在のノードから外れた配置記録を取り除く。GraphDialogは作成済みペインがあるときに追加先・種類・名前を固定し、既存線を編集するときは端点・線種を固定する。GraphTerminalは同じペインを開き直す前に、前の窓のdetach・購読解除が終わるのを待つ。寸法や内部のpromiseをRustで再現するという決定ではなく、表示・途中成功・窓の解放を比較する起点とする。 [主担当の固定版照合メモ](primary-notes.md#選定と出所) [照合箇所 GraphView](/workspaces/sodashitsu-main-live-assistant-agents/packages/tui/src/modes/GraphView.ts#L281) [照合箇所 GraphDialog](/workspaces/sodashitsu-main-live-assistant-agents/packages/tui/src/modes/GraphDialog.ts#L144) [照合箇所 GraphTerminal](/workspaces/sodashitsu-main-live-assistant-agents/packages/tui/src/modes/GraphTerminal.ts#L40)
- F16 — Rustの外側画面 `Terminal::size` はTTY報告値を読み、零寸法には80×24を使う。投影の寸法上限は4096、電文1MiB、生成側の通常描画は `DRAW_BYTES` 16MiB。通常入力は1要求8KiB、キュー64KiB・32件、マウス8件。これらはVTの現行上限で、外側の高さ×幅やグラフ座標をそのまま描画の割当てに使えることを示す値ではない。 [TTY寸法](../../../crates/tui/src/tty.rs#L564) [投影の上限](../../../crates/tui/src/projection.rs#L18) [描画の上限](../../../crates/tui/src/screen.rs#L8) [入力要求](../../../crates/tui/src/connection.rs#L65) [入力キュー](../../../crates/tui/src/interactive.rs#L27)

## 影響範囲 / 実現性とリスク

- グラフの読取り・改訂付き編集を供給するサーバーと既存のCLI・Vueがあって、通常TUIにグラフを表示する入口が残っている。クライアントローカルの表示位置はサーバー配置を書かず、構成と関係の識別子で追える。 `used` の観測、窓の入力分離とサイズ扱い、タブ指定のengine開始と途中結果には既存契約を接続するだけでは埋まらない部分がある。 [F1〜F14](#判明した事実)
- 実現性の先行確認を絞るなら、既存TUIで同じPTYの窓を閉じて購読・入力の権限を解放し、元または対象の通常端末へ戻せること、採用端末でCtrl+Enter／Alt+Escのバイトが通常CR／Escと区別できること、タブ指定のengine起動で操作の途中結果を追えることの三点。正本の使用数については、同じ設定revisionのまま予約・払戻しで観測が変わる試験が必要。今回の事前調査では実行していない。 [キーと所有の現状](#ライブ端末と入力境界q3) [使用数の現状](#実行回数の正本q2)

## 実装・検証アンカー

- A1 — 現在構成と設定、購読の再利用。`crates/server/src/runtime/ws/graph.rs::{start,respond_projection,deliver}`、`ws/graph/runs.rs::Screen`、`panes/hub.rs::{local_graph_settings,graph_observation}`、`crates/sodactl/src/graph_reads/wire.rs::{Projection,Settings,History}`。 [サーバー入口](../../../crates/server/src/runtime/ws/graph.rs) [CLI型](../../../crates/sodactl/src/graph_reads/wire.rs)
- A2 — 現在の使用枠。`crates/domain/src/graph_links.rs::{serialize_public_links,reserve_delivery,release_unwritten}`、`panes/graph_jobs.rs::commit_graph_delivery_document`、`panes/hub.rs::publish_graph_revision`、`web/src/graph-links.ts::graphLinks`。 [正本](../../../crates/domain/src/graph_links.rs#L560) [公開世代](../../../crates/server/src/runtime/panes/hub.rs#L839)
- A3 — グラフ画面とライブ窓に使える部品。`crates/tui/src/{input,interactive,projection}.rs`、`view/tab.rs::{pause_for_overlay,resume_paused_tab,handle_mouse,draw_graphics_frame}`、`connection/tab.rs` の `pane_subscribe` / `pane_confirm` / ACK / `open_tab`、`crates/server/src/runtime/ws.rs` の購読分岐。 [画面境界](../../../crates/tui/src/view/tab.rs#L2587) [投影とACK](../../../crates/tui/src/connection/tab.rs#L1489)
- A4 — ペイン作成と開始。`crates/server/src/runtime/http.rs::split_terminal_tab`、`panes/hub.rs::split_terminal_result`、`panes/operator_jobs.rs::reserve_operator_pane`、`operator_requests/launch.rs::begin_launch`、`crates/tasks/src/file.rs::InitialLaunch::interactive`、`crates/tui/src/connection/tab_management.rs::Outcome`。既存タブを指定してengineを起こす一つの既存APIは未特定。 [split結果](../../../crates/server/src/runtime/panes/hub.rs#L1729) [起動所有](../../../crates/server/src/runtime/operator_requests/launch.rs#L49)
- A5 — 正例と境界試験。既存 `scripts/smoke_graph_revision_watch.py` と `scripts/smoke_agent_graph_links.py` は改訂・共有設定、`scripts/smoke_terminal_agent_fork.py` と `scripts/smoke_terminal_tab_input.py` は実PTYの同run復帰・入力隔離の起点。実engine起動と失敗のfixtureは `crates/server/src/runtime/http/work/operator/tests/launch.rs`。 [設定watchのスモーク](../../../scripts/smoke_graph_revision_watch.py) [設定線のスモーク](../../../scripts/smoke_agent_graph_links.py) [実PTY入力](../../../scripts/smoke_terminal_tab_input.py) [起動fixture](../../../crates/server/src/runtime/http/work/operator/tests/launch.rs)

## 実装時の注意 / design への申し送り

- 状態表示は `graph_read` の実際の粒度から設計する。同期切れと状態不明を区別し、設定watchだけで構成や現在runの鮮度を保証しない。端末だけの移動とWebの位置を分け、グラフを閉じたら端末側の所有を回収する。
- 使用枠を得る方式には、既存の厳格な線の公開形を維持して線IDと現在の使用枠だけの有界な観測を足す案、CLIとVueも含めて公開形を同時更新する案がある。いずれも `used` を保存済みの正本から得て、設定revisionが同じままの変化を観測できる必要がある。新しい観測を設ける場合も永続化文書や内部 `last_slot`・`epoch` は公開せず、回数だけの更新に全512線と長い本文を繰り返し再取得・転送しない。既存watchと画面が有効な間の有界な再取得の範囲を含め、設計で方式を選ぶ。
- TUI内部での一つのライブ窓の所有と、認証済みの別クライアントの独立した投影・入力を区別する。ウィンドウの開閉に伴って実PTYをresizeする場合の範囲は未確定。修飾キーは既存の通常転送を変えず、畳み込む前の識別と、区別できない外側端末でのキーボード導線を設計で決める。
- グラフの64ノード・512設定線と、有限な表示範囲で描画量を評価する。利用者の繰り返しドラッグ・パンで生じる座標の極値を制限し、画面外に伸びる線は可視範囲への切り詰め前に走査・生成しない。外側TTYの大きな報告寸法や狭い画面を含めて、座標演算とセル・フレームの上限を設計で定める。既存の安全な文字クリッピング、端末描画と入力予算を出発点にし、一般描画基盤の新設を前提にしない。 [文字のクリッピング](../../../crates/tui/src/screen.rs#L37) [描画・入力予算](#操作の比較q5)
- ペイン作成・engine開始・監督線の部分成功を何の識別子で確認し、いつ安全に後続を続けられるかを設計する。Gitの読むだけの要求やfork固有の起動承認をそのまま目的の異なる操作へ流用しない。現行の認証・保存・起動所有を再利用し、旧Node用RPCを追加しない。
- タスクへ落とす候補は、グラフの型・取得と通常TUIで読む操作、ライブ窓と通常端末への復帰、線編集とペイン追加の操作・部分成功、実PTY／既存Vue・CLIの結合検証。読み取り画面・ライブ窓・変更操作を機能ごとの別workに分けず、利用者がグラフで一連の操作を完結できる範囲で点検と検証を組み立てる。
