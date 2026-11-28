# 調査 · 選択したSSH先のGitを通常TUIで閲覧する

対象は [要件](requirements.md) のAC1〜AC5、AC-I1〜AC-I5。変更前のRustコードと既存fixtureを静的に確認した。固定TypeScriptについては主担当が直接確認した範囲を記す。主担当の予備ソース索引は探索の起点であり、製品での新経路の動作は後続の検証で確認する。

## 調査の問い

- Q1。選択先はどこに保持され、Gitの四つの読取り、PJとrunの確認をその接続へ結び付けられるか。（AC1、AC3、AC4）
- Q2。既存の公開契約、応答型、資源・時間の境界と取消の連鎖は何か。（AC2〜AC5）
- Q3。閲覧の開始から終了までにどの対象変更を観測でき、現行の表示・入力をどう守っているか。（AC3、AC-I1〜AC-I5）
- Q4。先行実装の操作はどこまで共通し、実TTY・実SSH・実Gitで何を追加観測する必要があるか。（AC1〜AC5）

## 判明した事実

### F1 選択先のEndpointと機能広告（Q1）

- `machine::drive` は選択・復元したEndpointでViewerを組み立て直し、`signals.remote` と `machine_realm` も選択先へ合わせる。`Endpoint::scoped` はAの私設Unixソケットを `remote` と `RemoteBinding` の組に移し、`send` と `connect_http` は `remote.is_some()` を接続前に拒否する。現在の遠隔Gitは入力段階で拒否され、仮にその拒否だけを外しても既存のGit HTTPは遠隔Endpointで失敗する。 [Viewer再接続](../../../crates/tui/src/view/tab/machine.rs#L173) [遠隔Endpoint](../../../crates/tui/src/connection/machine.rs#L216) [HTTP入口](../../../crates/tui/src/connection.rs#L523) [操作判定](../../../crates/tui/src/view/tab.rs#L326)
- `RemoteBinding` はrealmとscope UUID・物理接続UUIDを持つ。`parse_scope` はruntime、machine、profile generation、peer、physical connectionを照合し、既知の順序付きcapability一覧を検査する。`git-read-v1` は共有一覧とAのHTTP入場判定にあるが、TUI `RemoteCapabilities` が保持するフラグはworkspaceとterminalの二つ。Git対応有無は、端末を選択できるかどうかと独立して扱える。 [TUIのscope解析](../../../crates/tui/src/connection/machine.rs#L165) [共有能力](../../../crates/machines/src/control.rs#L129) [Aの入場判定](../../../crates/server/src/runtime/http/machines/relay.rs#L80)

### F2 照会先と対象確認（Q1）

- `git_project` は `read_tab_state` で同じEndpointの管理WSに接続し、`welcome` と `state_read` の応答を現行の型で読み、workspace UUIDからPJを得る。遠隔Endpointの `open_socket` はすでに `open_machine_via(session, binding.route, local.http())` を通る。この関数が返すのはPJパスで、受信中の `TabConnection::project_generation` やBの `InspectionBinding` と同じ値は返さない。`git_project` には単体の外側 `timeout` がなく、`request_tab` の `OPEN_DEADLINE` は別の呼出し境界。 [PJとタブ状態](../../../crates/tui/src/connection/tab.rs#L395) [state_read](../../../crates/tui/src/connection/tab.rs#L502) [scoped WS](../../../crates/tui/src/connection.rs#L154)
- `git_read` の四POSTと `current_git_run` のstatus GETは素のローカルパスを組み立てて `send` する。通常の端末用 `current_run` にはすでに `/api/v1/machine-channels/{scope}/api/v1/panes/{pane}/status` と `soda-machine-connection-id` を使う分岐がある。ただしGit用の直結GETはHTTP 404を `TabUnavailable`、正常なstatus本文の非稼働を `PaneUnavailable` と返す。`same_git_run(None, Err(PaneUnavailable))` だけは一致と見なす。他方、端末用 `current_run` のHTTP 404と `owned_exchange` の404は `PaneUnavailable`。既存端末用status関数に単純に置き換えると、消滅した対象を「元から実行なし」と誤認し得る。 [Git用statusと単体試験](../../../crates/tui/src/connection/git.rs#L111) [端末用status](../../../crates/tui/src/connection.rs#L464) [所有付きHTTP](../../../crates/tui/src/connection/machine.rs#L267)

### F3 四POSTの契約とエラー（Q2）

| 操作 | 既存POSTの要求 | 成功応答の既存型 |
|---|---|---|
| 履歴 | `git-history`。`workspace_id` | `History`。`status`、`commits`、`truncated`。各コミットに完全ID、親、件名、参照名 |
| 変更一覧 | `git-status`。`workspace_id` | `Changes`。`status`、`files`。各行にPJ相対パスとステージ・作業ツリーの二文字状態 |
| コミット差分 | `git-commit-diff`。`workspace_id`、完全な `commit_id`、`path` または `null` | `CommitDiff`。`status`、`patch` と相関用 `commit_id` |
| 未コミット差分 | `git-worktree-diff`。`workspace_id`、`mode` (`staged` / `unstaged`)、`path` または `null` | `WorktreeDiff`。`status`、`patch` と相関用 `mode`。未追跡本文は未ステージの単一パスでのみ有効 |

四経路とも `/api/v1/files/` 配下。要求は `ScopeRequest`、`GitCommitDiffRequest`、`GitWorktreeDiffRequest` を使用する。返答のJSONは `version: 1` と `workspace_id`、差分の相関値を照合後、余剰フィールド・不正な件数や状態の組を既存の `from_value` が拒否する。TUIの外側パーサは重複拒否と深さ・ノード数を含む上限を持ち、成功は3 MiB、エラーは16 KiB。 `git_read` はJSON Content-Typeと、存在するContent-Lengthおよび実本文も検査する。 [要求と応答の入口](../../../crates/server/src/runtime/http/machines/relay.rs#L206) [TUIのパーサと四照会](../../../crates/tui/src/connection/git.rs#L22) [履歴](../../../crates/protocol/src/git_history.rs#L126) [コミット差分](../../../crates/protocol/src/git_diff.rs#L113) [変更と未コミット差分](../../../crates/workspace-files/src/git_worktree.rs#L116)

- Aは現在の通常ログイン・scope・物理接続・機能広告を確認し、許可された固定パスとJSONをBへ渡す。Bの `grant` は現在の同一runtimeのterminal actorを照合し、`Broker` はBの `InspectionBinding` と所有者を開始前・結果確定前に確認する。遠隔Webが受け入れた同じ読取り経路があり、追加のGit実行基盤や資格の転送は不要と見込める。 [Aの中継](../../../crates/server/src/runtime/http/machines/relay.rs#L409) [Bの経路許可](../../../crates/server/src/runtime/bridge/dispatch.rs#L36) [Bの認可](../../../crates/server/src/runtime/http/files/git.rs#L17) [PJ固定](../../../crates/server/src/runtime/files/inspection.rs#L20) [broker](../../../crates/server/src/runtime/git_history/broker.rs#L590)
- B由来のGitエラーは既存 `rejection` の厳格なHTTP status/code対応で解釈される。A自身の `machine_changed`、`machine_unavailable`、`machine_not_found`、`machine_busy` 等はこの許可表にない。端末status用 `owned_exchange` は非200をstatusだけで分類し、Git用のエラー本文を返さない。Aの機器失効とBの `git_changed` / `file_stale` 等の区別を保持できる読取り境界を設計する必要がある。Aの8秒が先に満了すると `machine_unavailable` を返す経路があり、Bの `file_timeout` と同じ根因が常に証明できるわけではない。 [TUIのエラー表](../../../crates/tui/src/connection/git.rs#L54) [Aのエラー表](../../../crates/server/src/runtime/http/machines.rs#L20) [Aの終了判定](../../../crates/server/src/runtime/http/machines/relay.rs#L475) [中継期限](../../../crates/server/src/runtime/machines/proxy.rs#L41)

### F4 取消と予算（Q2、Q3）

- TUIの `Requests` は現在の世代と未送信の要求を一件、`show_git` は `RequestTask` を一件持つ。ページ・項目・モード変更やEsc、入替時はタスクをabortし、dropもabortする。この操作はクライアントの待ちを終了する。BのGit実子回収は通信終了を別に観測する必要がある。`owned_exchange` はHTTP接続をfutureと一緒に所有し、既存単体試験は取消後のUnix stream切断を検査する。`send` のconnectionはspawnされるため、同じ所有形状と仮定できない。 [TUIの要求所有](../../../crates/tui/src/view/tab/git.rs#L7) [要求の無効化](../../../crates/tui/src/view/tab/git.rs#L330) [owned exchangeと試験](../../../crates/tui/src/connection/machine.rs#L286) [spawnするHTTP](../../../crates/tui/src/connection.rs#L523)
- AのrelayはGitの受け手消滅をチャネル開設前・後と転送中に検知し、送信を打ち切り、既存のチャネル退役・物理回収を扱う。Bのbrokerは `reply.closed()`、終了・認証失効・期限からworkerを取り消し、`settled()` まで枠を所有する。bridge既存試験では方向別HalfCloseで本処理を維持し、全Closeまたはdetachで実子の回収を確認する。TUIの変更では、取消ボタンの反応、AのHTTP切断、Bの実回収を別の観測として扱う。 [Aの取消](../../../crates/server/src/runtime/machines/proxy.rs#L405) [Bの回収](../../../crates/server/src/runtime/git_history/broker.rs#L616) [half/fullの既存試験](../../../crates/server/src/runtime/bridge/service_tests/git_mux.rs#L6) [detachとPJ世代の既存試験](../../../crates/server/src/runtime/bridge/service_tests/git_owner.rs#L213)
- 既存予算はBの全Gitで共有2枠・8秒・標準出力1 MiB・JSON3 MiB、履歴150件、変更2,000件、未追跡UTF-8本文512 KiB。Aは履歴・変更の要求1,024バイト、差分の要求16 KiB、応答3 MiB、通常中継8秒。TUI `git_read` の12秒、一般の `owned_http` / `request_tab` の10秒、status本文8 KiBは別の境界で、順次照会や反復監視を同一の期限・同一の枠として数えない。 [利用者向け制約](../../../docs/workspace-git.md) [中継の上限](../../../crates/server/src/runtime/http/machines/relay.rs#L206) [TUIの期限](../../../crates/tui/src/connection.rs#L51) [Git HTTPの期限](../../../crates/tui/src/connection/git.rs#L170)

### F5 表示中に観測する変更と端末復帰（Q3）

- `pause_for_overlay` は入力と閲覧を停止し、同じ管理WSで `pane_unsubscribe_all` の応答を待つ。server側は購読を消す。 `paused_overlay_event` は制御・heartbeat・resize・キーとWSを処理し、WSからは主にWaiting/Questionのイベントを受ける。 `TabConnection::receive` は `state_changed` からタブ構造を照合し、PJパスの変更で `project_generation` を進める。この経路で既存 `show_git` はPJ変更時に保留要求と表示済み一覧・本文を無効にする。一方、`TabSelection::verify` の比較項目にrunはなく、投影購読がない状態でrun交代を投影からは捕捉できない。 [閲覧時のイベント](../../../crates/tui/src/view/tab.rs#L2285) [購読停止](../../../crates/tui/src/connection/tab.rs#L930) [server側の購読解除](../../../crates/server/src/runtime/ws.rs#L2271) [状態変更の解釈](../../../crates/tui/src/connection/tab.rs#L1179) [対象検証](../../../crates/tui/src/connection/tab.rs#L104)
- 既存 `fetch` は読取り成功後にPJ・runを照合する。`show_git` は要求世代と現在の項目の一致を確認して結果を採用し、PJ不一致やrun確認失敗の一部は表示を無効にする。取得がないときのrun照会はこのループにないため、ローカルTUIでは表示済みの内容が取得時点の記録として残ると文書化されている。新しい遠隔範囲では、観測した失効時に表示済み履歴・一覧・差分も無効にするAC3が求められる。現行ローカルの扱いを無計画に変えず、待機中に遠隔run・接続の失効を観測する点と観測できない区間を分けて設計する。 [取得結果の採用](../../../crates/tui/src/view/tab/git.rs#L401) [ローカルTUIの契約](../../../docs/workspace-git.md#画面で見る) [新しい遠隔範囲](requirements.md#完了条件受け入れ基準)
- 現行の遠隔拒否は `LocalAction::Git(_)` 全体に掛かるため、入口だけでなく閲覧中のGitキーにも同じ判定が適用される。 `GitView::frame` の見出しは `Git` で、機器名やPJラベルは含まれない。既存画面で利用者が現在の対象を把握するための表示はdesignで扱う。 [操作判定](../../../crates/tui/src/view/tab.rs#L326) [Gitの描画](../../../crates/tui/src/view/tab/git.rs#L67)
- Escで閉じたら保留処理を中止し、入力停止のまま同じEndpointで `connect_tab` する。元ターゲット（pane UUID、run UUID）が新接続のターゲットに含まれるときだけ元paneを選ぶ。違う場合はペインの再選択を要求する。 `display_tab` が前の投影・描画の証拠・入力状態を更新し、初回描画とACKを経て入力を戻す。機器経路には別の切断・機器選択の所有があり、閉鎖時にscopeが失効していれば元の既定ローカル経路で復帰した扱いにしない。 [Gitの閉鎖](../../../crates/tui/src/view/tab/git.rs#L531) [端末画面の復帰](../../../crates/tui/src/view/tab.rs#L2923) [遠隔の失敗処理](../../../crates/tui/src/view/tab/machine.rs#L138)

### F6 操作を照合した三つの既存例（Q4）

| 参照 | 開く・選ぶ・読む | 取消と復帰 |
|---|---|---|
| 固定TS TUI | 選択接続の `workspace.tools` を使い `expectedFolder` を渡す。Git履歴・差分、一覧からの選択、`s` で差分のモードを切り替える | Escで閉じて端末へ戻る。PJ変更時は開き直す |
| 現行RustローカルTUI | `Ctrl+B G`、`h`/`c`、上下・Enter、`a`、`s`、`r`、パンとページ移動。`GitView::frame` が操作案内と `Loading…` を描く | Escで差分を戻るか閉じる。キーや貼付けはoverlayが所有し、元の有効なrunを確認して通常入力に戻る |
| 現行Rust遠隔Web | 機能を広告する接続でGitを開き、履歴・変更・モードと対象を選ぶ。取得状態と現在のbindingを使う | 取得世代・bindingを検査して無効な内容を消去し、閉鎖後も同じ有効なrunとフォーカスを確認する |

固定TSの根拠は主担当が直接読んだ `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/tui/src/modes/WorkspaceDialog.ts` 75–165・365–405行、`docs/workspace-tools.md` 22–48行。`s` は表示の切替。現行のキーと画面を維持し、選択先の照合と無効化を遠隔の契約に合わせる材料とする。 [現行TUIのキー](../../../crates/tui/src/input.rs#L566) [TUIの描画](../../../crates/tui/src/view/tab/git.rs#L67) [WebのGit表示](../../../web/src/components/WorkspaceGit.vue#L13) [Webの対象と復帰](../../../web/src/components/WorkspaceSession.vue#L403)

### F7 試験fixtureの再利用範囲（Q4）

- `smoke_terminal_default_launch.py::outer` は通常起動を実PTYで実行し、`Outer` がVT出力を記録・待機する。 `smoke_terminal_git.py` は実Gitのmerge、部分PJ、一覧・差分、貼付け隔離、同じ端末への復帰をこの入口で観測する。 `smoke_terminal_git_pending.py` は私設repoのGit設定をFIFOに一時差替えし、子が開始済みの状態を確認してから取消・期限・PJ変更と回収を観測する。 `observe_disconnect=True` はfixtureが監視用のサーバープロセスを返す指定。既存 `git_run_change` / `git_stale_run` / `git_input_probe` も回帰の候補。Kittyの画素やクリップボードを使う要件は今回にないため、通常起動の実TTYで表示フレームを見分け、実PTYの受領記録で照合する構成が候補になる。 [既存通常起動](../../../scripts/smoke_terminal_default_launch.py#L41) [VTの待機](../../../scripts/smoke_terminal_viewer.py#L408) [Git操作](../../../scripts/smoke_terminal_git.py) [保留時の実子](../../../scripts/smoke_terminal_git_pending.py) [サーバーfixture](../../../scripts/smoke_operator_requests.py) [run交代](../../../scripts/smoke_terminal_git_run_change.py) [旧run](../../../scripts/smoke_terminal_git_stale_run.py) [入力](../../../scripts/smoke_terminal_git_input_probe.py)
- `smoke_machine_ssh.py::Peer/ssh_environment` はシステムOpenSSH clientをParamiko対向と実B bridgeにつなぐ。 `machine_web_fixture.py --git` は同じworkspace/pane UUID、A/Bの異なる内容、Bの部分PJ・merge・外側番兵と両状態の前後比較を用意する。これは相対名を揃えるfixtureで、A/BのPJは別々の絶対パス。既存 `git_snapshot` は作業ツリー・参照・index・状態を比較し、`.git/objects` の直接比較は含まない。同一絶対パスの別実体を作るOS構成はF8で確認し、オブジェクト無変更とともに製品結合で別途観測する。 [SSH fixture](../../../scripts/smoke_machine_ssh.py#L537) [Gitデータ・スナップショット](../../../scripts/machine_web_fixture.py#L65) [同UUIDのA/B作成](../../../scripts/machine_web_fixture.py#L202) [既存TUIの機器選択観測](../../../scripts/smoke_terminal_machine_selection.py#L317)

### F8 同一絶対パスを分離するOS構成（Q4）

- 主担当のOS単体試験は終了コード0。私設のuser・mount namespaceを二組作り、異なるA/Bのディレクトリを同じ可視絶対パスへbind mountした。各子は同じパスから固有のA/Bマーカーを取得し、親から見えるマウント先は試験の前後で空だった。主担当はインストール済みの `/usr/include/x86_64-linux-gnu/sys/mount.h:79` で `MS_BIND = 4096` を確認した。実行スクリプト・生の観測・コマンド・終了コード・tool応答は [OS単体対照](evidence/private-mount-probe.json) に収録した。
- 試験を起動した側から、所有するB子プロセスの実PIDを指定した `nsenter --target <PID> --user --mount --preserve-credentials` でも、Bのmount namespaceとマーカーを確認した。結合fixtureではBのbridgeもBのmount namespaceに入れ、`unshare` のwrapper PIDと実サーバーPIDを区別する。Git子の開始・回収は実サーバーPIDから観測する。この試験はOS構成の確認で、Soda、実SSH、Git、実PTYの結合と受け入れ基準は後続の検証対象。

## 影響範囲

- TUIの機器広告と選択済みEndpointのGitクライアント、通常ViewerのGit入場、要求・画面の失効、閉じた後の復帰。 `paused_overlay_event` は質問・待機などとも共有されるため、Gitで必要な変更を分離する観点で既存呼出しを確認する。 [TUIの機器](../../../crates/tui/src/connection/machine.rs) [Git画面](../../../crates/tui/src/view/tab/git.rs) [共有overlay](../../../crates/tui/src/view/tab.rs#L2336)
- A/Bの中継とGit brokerには既存先行経路がある。この経路の定形エラー・期限・回収と、既存TUIローカル・遠隔Webの関連回帰が確認範囲。CLI/MCPのoperator経路やWeb画面の利用単位は既受入。 [遠隔Web受入](../20261128-native-web-remote-git-review/test-result.md) [ローカルGit受入](../20261128-native-local-workspace-git-review/test-result.md)

## 実現性 / リスク

- 既存のscoped HTTPと管理WSに必要な遠隔入口がある。端末用の汎用応答処理はGitの本文エラーと404の区別を落とすため、型・範囲を確認せず使用するとAC3/AC4を満たせない。 [F2・F3](#f2-照会先と対象確認q1)
- 結果採用前の読取りだけでは、取得中でない画面のrun交代を観測できない。観測間で元へ戻るPJ、別要求間の同一パス実体連続性は先行契約でも保証外。照会の追加で重いGit要求と待機中の軽い状態確認を重複させず、画面終了・失効・入力隔離を守れる設計が必要。 [F4・F5](#f4-取消と予算q2q3) [現行契約](../../../docs/workspace-git.md#画面で見る)
- 実SSHは既存fixtureでシステムOpenSSH clientから実bridgeを通せる。表示テキストの累積検索だけでは表示済みの旧行が画面から消えたかを判定できない。失効後の現在のVT画面を読む方法と、応答の輸送遅延とGit子の停止を区別する方法は未実証。同一絶対パスのOS構成は確認済みで、Soda・実SSH・Git・実PTYを含む結合は未実証。 [F7](#f7-試験fixtureの再利用範囲q4) [F8](#f8-同一絶対パスを分離するos構成q4)

## 実装アンカー

| ID | 起点 | 役割 |
|---|---|---|
| A1 | [`connection/machine.rs::parse_scope`](../../../crates/tui/src/connection/machine.rs#L165)、[`view/tab/machine.rs::drive`](../../../crates/tui/src/view/tab/machine.rs#L173)、[`Signals::handle_action`](../../../crates/tui/src/view/tab.rs#L326) | 選択されたbindingとoptional capability、遠隔Gitの入場 |
| A2 | [`connection/git.rs::{git_read,current_git_run,verify_git_run}`](../../../crates/tui/src/connection/git.rs#L111)、[`Endpoint::current_run`](../../../crates/tui/src/connection.rs#L464)、[`owned_exchange`](../../../crates/tui/src/connection/machine.rs#L286) | 既存Gitの型・エラー・上限、remoteのpath/header、HTTP取消の所有を照合する箇所 |
| A3 | [`git_project`](../../../crates/tui/src/connection/tab.rs#L395)、[`receive`](../../../crates/tui/src/connection/tab.rs#L1179)、[`paused_overlay_event`](../../../crates/tui/src/view/tab.rs#L2336)、[`show_git`](../../../crates/tui/src/view/tab/git.rs#L456) | PJ、画面、保留結果、runの観測、端末入力の所有 |
| A4 | [`relay::{admit,forward}`](../../../crates/server/src/runtime/http/machines/relay.rs#L86)、[`git::grant`](../../../crates/server/src/runtime/http/files/git.rs#L17)、[`Broker::{submit,run}`](../../../crates/server/src/runtime/git_history/broker.rs#L590) | A/Bの既存認可・読取り・取消。関連中継試験は `bridge/service_tests/git_mux.rs` と `git_owner.rs` |
| A5 | [`outer`](../../../scripts/smoke_terminal_default_launch.py#L41)、[`smoke_terminal_git_pending.py`](../../../scripts/smoke_terminal_git_pending.py)、[`machine_web_fixture.py`](../../../scripts/machine_web_fixture.py)、[`Peer`](../../../scripts/smoke_machine_ssh.py#L537) | Git・VT・SSHの実証素材。F8のOS構成を結合fixtureへ適用する方法は未確定 |

## 実装時の注意

- `git_project`、`current_git_run` と既存 `current_run` は確認対象・失効の表現が異なる。成功本文がPJやrunを証明する範囲と、観測したbindingの現在性を区別する。HTTP 404を実在する非稼働paneと混同しない。 [F1・F2](#f1-選択先のendpointと機能広告q1)
- リクエスト取消後の画面更新ゼロと、サーバーの実子・枠の回収は別々に判定する。旧結果の再表示と、既に出ていた旧行が残る事象も別の観測点。 [F4・F5](#f4-取消と予算q2q3)

## design への申し送り

- 正常なGit結果の既存型、遠隔機器の失効、Bの定形拒否、無効な本文を区別する。選択済みscopeがGit未対応または失効していればAのGitへフォールバックしない。既存の四POST、認可・子回収、管理WSの状態読取りを再利用できる範囲を決める。
- 表示済み結果を含む接続・PJ・runの失効、要求世代、閲覧中の入力隔離、閉鎖の再接続を同じ対象へ結ぶ。idleのrun確認を置く場合も、既存予算内で同時確認と取消を制限し、サーバーの新規通知やローカル画面の契約変更が必要かどうかを明示する。
- タスクの目安はscoped読取りと認可、閲覧中の対象・復帰、実操作の検証と文書の三つ。実証は実TTYの現在フレーム、A/Bそれぞれの実PTY受領、実Gitのスナップショット、取消時の所有を組み合わせる。能力なしの照会0件、A/B取り違えや失効時の旧結果が検出される負対照を設計する。
- 主担当が全ソースを凍結しpreflight後に既存release targetと `--release --locked` で検証する。固定正例・負対照・復元と同じ正例での再確認を経て、タスクごとの検証・必要な独立点検とlocal commit、cross、fresh final、コミット済み別worktreeの起動とstrict確認につなげる。 [リポジトリ規約](../../../AGENTS.md) [今回の受入](requirements.md)
