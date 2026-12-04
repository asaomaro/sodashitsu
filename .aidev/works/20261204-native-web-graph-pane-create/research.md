# 調査 — Webの連携グラフから新しいペインを追加する

調査対象は Native の変更前 HEAD `d8ca296af90354b82679185c06d6fb2067d817fa`。起点となった固定 TypeScript 版の操作と移行範囲は [一次照合 P1–P4](primary-notes.md) と [要件](requirements.md) に記録した。以下は Native のソースを読んだ結果。

## 調査の問い

- 追加先と利用可能な種類を何が確定し、作成・起動・監督と続行の結果をどこが所有するか。
- ペインの表示名と担当名に使える型は何か。直接起動した run の担当名をいつ予約し、何を根拠に確定できるか。
- Vue のグラフ操作と通常認証の通信をどう利用できるか。フォームを閉じた後や接続更新後に保持できる情報は何か。
- 確認・取消・復帰の既存パターンと、実 PTY・実配信 DOM の検証資産はどこにあるか。

## 判明した事実と実装アンカー

### 候補、作成、起動、監督

- `crates/protocol/src/graph_pane.rs:23` の `OptionsRequest` は workspace/tab UUID を要求する。`Options`（115）は boot/operation/anchor UUID、対象スタンプ、利用可能な種類を返す。`AddRequest`（74）の `name` は 1–1024 UTF-8 バイトで制御文字不可（241）。Hub が `SplitPane` の後に `RenamePane` に渡すペイン表示名である。`Kind` は shell と固定 `AgentKind::ALL` の23種で、追加要求に実行パスや引数はない。根拠は `crates/protocol/src/agent_kind.rs:33` と `crates/server/src/runtime/panes/operator_jobs.rs:968` の `reserve_operator_pane`。
- `crates/server/src/runtime/operator_requests/graph.rs:33` の `Target::capture` はタブの focused pane、anchor run、cwd、shell、端末レイアウトの digest を対象に結びつける。同785の `Broker::graph_options` は対象 cwd とサーバーの起動 PATH で `InitialLaunch::interactive` を準備できる種類だけを返し、再取得した対象を照合して採番する。この段階はプログラムを起動しない。同142の `Ledger::issue` は同じログインの未受理候補を一件だけ保持する。同じセッションを使う別画面の候補取得でも以前の候補が失効し得る。
- `graph.rs:873` の `graph_add` は発行済みの対象と現在の対象を照合し、通常接続とログインの有効性、種類、空き枠を確認して受理する。同175–269の `Ledger` は同じログインによる完全に同一の要求には保存済み receipt を返し、変更した要求と同じログインの別の処理中の追加を拒否する。mutation 受理後は `panes/operator_jobs.rs:132` の `launch_operator_job` が起動する独立タスクが所有する。受理前は WebSocket を失うと要求が届くとは限らない。受理後は同じログインの有効性と期限を副作用の境界で判定する。別接続の同じログインは同じ receipt を照会でき、別ログインは読めない。根拠は `runtime/caller.rs:9` の `CallerGrant`、`graph.rs:271` の `Ledger::receipt`、同1026と1082。
- `panes/operator_jobs.rs:308` の `graph_execute` は新規の pane/run を用意し、レイアウトを保存・公開して pane UUID を receipt に記録し、Commit → `activate_checked` → Install と進む。agent は `graph.rs:1177` が準備した固定プログラムを PTY の初期プログラムとして起動する。PTY の `SpawnSpec` は検証済み実行ファイル・引数・cwd で上書きされる。入力を既存 shell に注入する工程はない。`Ready` は run がインストールされ、指定された場合は監督線の保存が確認された状態。モデル、入力待ち、担当の検出や担当名を表すフィールドは現在ない。根拠は `panes/owner.rs:1141,1287`、`operator_jobs.rs:397,1097,1158`、`crates/protocol/src/graph_pane.rs:126,167,209`。
- `graph.rs:942` の `graph_continue` は matching boot/operation/attempt の `StartFailed` と `SupervisionFailed` を受ける。`panes/operator_jobs.rs:624,711` の `graph_inspect_continue` と `graph_resume_reservation` は前者で同じ pane・レイアウト・anchor run/cwd/shell と停止状態を照合し、後者は同じ起動済み run を使うので再起動しない。監督者は現行 wire では pane UUID で、Hub が現在の terminal membership と既存リンク制約を検査して保存する。監督者の run はリクエストの一部ではない（`operator_jobs.rs:801`）。`Unknown` は続行対象外。保留候補は5分、完了 receipt は10分か最大256件で失効し、処理中の受理済み記録はその期限で消えない（`graph.rs:13,133,288,332`）。receipt の `NotFound` は未受理、期限・上限による失効、別 login、別 boot を同じように表し得る。通常の pane 構成は保存対象で、receipt と既存の担当名は runtime 内にある。

### 担当名の予約と観測

- `crates/protocol/src/agent_names.rs:11` の `AgentName::parse` が現行担当名の正典。1–32 ASCII バイトの小文字で始まり、残りは小文字・数字・`-`・`_`。ワイヤの種類名は `agent_kind.rs:61` の `as_str` にあり、どれもこの接頭辞に使える。`crates/server/src/runtime/agents/names.rs:24,121,217,233` の `Names` は runtime 全体の確定済み名と期限内の予約を同一 mutex で扱う。通常改名も有効な起動時予約に衝突する。グラフに表示される名前や現在のワークスペースだけを走査する方法では占有を把握できない。自動採番と予約を一つの排他区間に収められる。現在は明示名を `reserve_start` する API があり、自動採番は未実装。この API の `Busy` は衝突・容量・期限を共用するため、意味をそのまま一種類の表示に丸めると理由を誤る。
- 通常 CLI の初期名は `panes/agent_start.rs:212,249,319` の `NameAttempt` / `Hub::agent_start` が、既存 shell run と `ConnectionGrant` に結びつけてコマンド送信前に予約する。書き込みが確認できたときだけ `start_written` が `Awaiting` に進める。未書き込みは RAII で失敗になり、`runtime/ws/agent_keys.rs:18,120` の `NameLease` はその WebSocket の閉鎖・期限で記録を取り除く。すでに確定した名前の行は `close_start` が消す起動予約と別に保持する（`agents/names.rs:318,399`）。従って `Hub::agent_start` / `NameLease` の起動経路をグラフ側で使うと、直接起動、閉鎖後の所有、実際に起動した run の対応が変わる。
- `panes/owner/observation.rs:825,862` は通常/graph の現在の観測を採用するとき、前景・process image の証拠を再検査し、予約側の grant と run を確認して `Names::bind_start` を呼ぶ。`agents/names.rs:328` は開始境界より新しい採取時刻、workspace/pane/run、期待する種類を確認し、観測された agent UUID に名前を結びつける。観測の種類が違えば `WrongEngine`、run の交換や終了で未確定名は失敗扱いになる（同415,435、`panes/hub.rs:200,262`）。`agents/binding.rs:293,504` の held observation と `panes/agent_names.rs:12` の `named_observe` は現在の実行を読み直す起点。`operator_jobs.rs:1076` では保存前に新しい pane/run UUID が判明し、同510,904,1260 の Install/Binding では実際の `Handle::binding_run` が取れる。永続化の前後と install には別々の接続点がある。明示名の競合を判定する時点は設計事項で、要件は競合時の pane 作成自体を禁止していない。
- 既存の `panes/agent_names.rs:41` の `refresh_graph_names` は `Names::all()` の確定済み行を更新する。全新規 pane の観測は行われず、背景サンプリングも配送側の `observation_owners` / `samples_pane` を対象にする（`panes/hub.rs:935,948,1019` と `panes/graph_delivery.rs:422`）。監督線なしで追加し、画面を閉じても初期名を進めるには、受理済み処理から現行の観測所有へ有限に接続する必要がある。確定後の表示は既存の `panes/hub.rs:779` の `graph_observation`、`web/src/agent-graph.ts:68`、`GraphPaneCard.vue:8,24` の `named_agent` および担当情報を使える。観測が古くなればグラフ上の名前は消える設計で、操作結果に保持した確定名は現在も同名で稼働中という根拠にはならない。

### Web/TUI の通信、フォーム、再照会

- Linux の `crates/server/src/runtime/ws.rs:1739,2008` に四つの `graph_pane_*` は登録済みで、8 KiB の要求上限と既存グラフ専用の接続当たり一つの pending 枠を共有する。`runtime/ws/graph.rs:124,173,424` は actor 接続を拒否し、接続の grant とセッションを検査して broker に渡し、返答公開時にも grant を使用する。`runtime/lifecycle.rs:348` の `is_normal_for` は同一ランタイムで bridge 以外を要求する。大きな graph response と共用するサーバーの送信上限は `STATE_BYTES` である。狭い graph pane 応答には TUI 側にも8 KiBの個別上限がある（`crates/tui/src/connection/tab/graph.rs:84`）。`ws/graph.rs:111,461` は現在の対象変更を `revision_conflict` に写す。担当名の衝突は通常 WS では `agent_name_conflict`（`ws.rs:1123`）。
- `web/src/client.ts:2359` の `graphRequest` は既存グラフ専用枠の直列化を提供し、epoch/物理接続/ready/local/current を待ち行列の前後と送信直前に確認する。同670–761の generic WS 送信は `afterSend` と期限、受理不明時の no-replay 接続更新を持つ。四つの新しい Web 呼び出しはこの経路に同居できる。現在の `control` の送信後に通常制御枠を解放する一覧と個別期限に `graph_pane_*` は入っていない。候補探索だけで最大5秒と Hub の往復がある。5秒の既定ブラウザ期限の流用は失効を先取りし得る。`afterSend` は `socket.send` が戻った後だけ動き、送信例外は `outcome_unknown`、接続更新は pending を `outcome_unknown` で落とし、旧 `current` の返答は decode 前に破棄する（同297,559,670,706）。明らかな未送信、送信可否が不明な例外、送信後の明示エラー・期限・不正応答を区別できるかが接続上の要点。
- `web/src/components/WorkspaceSession.vue:1555,1750,1816,1920` の `graphScope` / `graphLinkConnection` / `closeGraph` は local/ready/epoch、表示世代、認証喪失時の閉鎖、フォーカス返却を管理する。`LocalGraph` は `v-if` で閉鎖時に破棄され、`graphGeneration` は配置の読み直しでも上がる。追加先/候補/フォームの世代、受理可能になった操作の識別子、実接続の世代には異なる寿命がある。フォーム外で保持した boot/operation/attempt と既知の location が、同じ通常ログインで新しい現在接続から `graph_pane_receipt` する材料になる。`selectGraphPane`（同1849）は state を読み直し正確な workspace/tab/pane を確認して既存の「通常端末を開く」経路へ進む。意図しない focus 移動や run の取り違えを防ぐため、既存の選択 scope を利用できる。移動操作が開くのは現在の pane で、receipt の run UUID は過去の結果を表す場合がある。レイアウト表示は `refreshGraph` と revision/watch（同1602,1653,1785）に接続可能。revision は主にグラフ設定を示すため、pane 保存・初回命名後に自動で増える前提は置けない。根拠は `panes/hub.rs:854–933` と `panes/operator_jobs.rs:1141–1174,1260`。
- TUI は `crates/tui/src/view/tab/graph/forms.rs:328,1009` で対象ごとの候補を要求し、凍結した `AddRequest` を確認ページ後に送る。同429,1054で receipt と確定した失敗の明示続行を扱う。`crates/tui/src/connection/tab/graph.rs:6,78,459,506,567` は送信待ちの取消、進行順の検証、フォーム外の追跡、同一ローカル接続先への引継ぎ、未送信を除いた receipt 相関を持つ。Web の相関規則を考える参照実装になり、共有の厳密なフィールドや enum を変える場合は TUI の入力・理由表示・受理済み結果・fixture が直接の影響を受ける。

### 既存 UI の相互作用

| Native の例 | 開く、確認、取り消す | キーとフォーカス |
| --- | --- | --- |
| `web/src/components/LocalGraph.vue:78,105,118,270` | `showModal` のグラフ内で線管理へ切り替え、閉鎖時は先に操作中の配置 draft や子 UI を処理する | グラフを開くと更新ボタン、子 UI からは元ボタンか更新へ。カードを再描画したとき同じ pane UUID へ焦点を復帰 |
| `web/src/components/GraphLinksPanel.vue:95,205,213,242` | エディターの未保存 draft と確認ダイアログに別の閉じ方がある | 入力の起点へ移し、確認や編集を閉じると元ボタンか見出しへ戻す。予約した focus は mount と current を確認 |
| `web/src/components/AgentForkDialog.vue:28,46,54` | `showModal`、ボタンによる起動、`cancel` による閉鎖の既存部品 | 見出しから復帰し、Tab を現在の操作に収める。IME の Escape、キー/貼付け/ホイールの伝播を処理 |

既存グラフにはドラッグ、パン、カード選択と revision 更新がある。背景の PTY 入力は `WorkspaceSession.vue:221,1411,1958` の管理画面の境界にも阻まれるが、グラフの内側の入力分離には `LocalGraph.vue:78,313` の canvas/カード無効化と子 UI の入力境界が必要になる。IME 中の Enter と Escape、貼付け、ホイール、ポインタ、戻った後の配置や PTY 所有を実際のブラウザで確認する。外部規範との照合は [一次照合記録](primary-notes.md) へつなぐ。

## 影響範囲と検証資産

- server/protocol の高リスクは名前の占有と解放、作成・spawn の結果、同じ target と最新 attempt、閉鎖後の grant の範囲。再利用できる起点は `runtime/ws/graph/tests.rs:2719,2821,2925,3006` の実 WS 試験（socket close、同一 add、同じ pane で起動/監督失敗から続行、古い候補）と `operator_requests/graph.rs:431,449,515,676,725` の ledger 試験、`runtime/panes/tests/agent_start_ws.rs:98,197,269,306` の名前予約/観測/解放 fixture。後者の CLI 既存仕様は socket 閉鎖で未確定名を解放するため、グラフの受理済み owner が同じ条件で名前を失わないケースを別に観測する。
- フォームと transport は `web/tests/client.test.ts:2515` のグラフ枠/遅延 reply、`web/tests/graph-local.spec.ts:217,266` の keyboard・正確な pane 選択、`web/tests/graph-links.spec.ts:186,705,739` のキーボード所有・未送信の取消・再接続後の readback、`web/tests/graph-revision.spec.ts:122,336,715` の現在の focus と世代を利用できる。fixture は `web/tests/harness.ts:9` の隔離サーバーと配信 asset 照合、`frames` の実ブラウザ送受信記録、`web/tests/agent-names-ui.spec.ts:22` の実行可能な固定種類 fixture と DOM の名前表示。判定は [.aidev の E2E 条項](../../conventions/e2e-observe-browser.md) に従い、補助 WS は準備またはサーバー側の副作用確認に使う。`web/playwright.config.ts:2` は spec 名を列挙しているため、新しい spec の場合は既存 config の選択肢を確認する。
- 通常 TTY の shell/agent と同じ pane で続行するケースは `scripts/smoke_terminal_agent_graph_state.py:66,286` の実 PTY 操作が起点。現行の名前試験は `scripts/smoke:45` と `scripts/smoke_cli_agent_names.py:46` にある。UID/前景/実行ファイルを検査するケースは私有 HOME/state/PATH と実 UID を使用する。ユーザー名前空間や本物のユーザー設定へ依存しない。検証は変更した crate/操作を対象にし、実配信 DOM と実 TTY を含む結合確認はコミット済み別 worktree の正式 smoke にまとめる。独立確認は所有境界の taskcheck、入口と契約の cross、全 AC の独立最終レビューと修正差分の再レビュー。根拠は `AGENTS.md` の検証指示。

## 実現性 / リスクと design への申し送り

- 新しい起動経路は不要。主に `Names` の既存名前空間、`GraphJob` の受理済み owner、現在の run に対する観測採用を接続できる。設計で、spawn 前の占有と取得済み run 証拠をどこで引き継ぐか、厳密な現行形の名前状態をどう表すか、有限の初回観測を誰がいつまで進めるかを決める。直接起動は通常の executable/script を含む `InitialLaunch::interactive`。既存の desktop 専用 `activate_native_checked` は別の証拠契約なので、名前のためだけに一律に切り替えない（`owner.rs:1141,1154,1358`、`crates/pty/src/linux/mod.rs:171,529,616`）。
- 名前の明示/自動の占有と、同じ run への観測採用が必要になる。別担当の名前の付け替え、競合に対する誤った起動再送、期限後の観測での命名を避ける。保存・spawn の既知失敗と不明結果、インストール前の終了、workspace 移動や run 更新、ログイン失効のそれぞれで予約を解く境界と保持する事実を定義する。監督だけの続行は既に動いている run を使う。名前の失敗や期限に起動/監督の失敗を流用すると、成功した spawn を続行可能と誤認させる。起動続行で新しい run を作る場合、同じ名前要求の再予約と stale observation の排除が要る。
- 追加先の選択はグラフの描画の有無に依存させず、既存 workspace/tab UUID に対応づける。候補取得を同時に乱発すると同一 login の pending 候補を入れ替えるため、表示世代だけでなく送信順と最終確認の snapshot を扱う。監督役について、現行 server の pane UUID とグラフに見える担当/run の表現を区別し、担当 identity を選んだと誤解させない。保存に成功した pane の行と担当名の観測、監督線の反映にはそれぞれ別の現在性がある。
- Vue の結果は、フォームと通常グラフの閉鎖を越えて、同じログインの範囲で再照会できる必要がある。WebSocket の request ID と server の boot/operation/attempt を混同しない。照会不能、期限切れ、または明示続行の返答が不明の間も既知の pane/run を落とさず、以前の失敗が見えているだけで続行を再送しない。ログアウトや別機械への移動を挟む画面と、同じログインの純粋な接続更新の境界は `WorkspaceSession` と通常 login 操作に合わせる。ページ再ロードを越えるブラウザ側の保存を要件として解釈するかは design で範囲を明示する。
- 外部 UI 規範の開閉・確定・キーボード・フォーカスは root の [一次照合](primary-notes.md) を参照する。Native 側には実装可能な入口と検証の起点が揃っている。要件の実行結果はこの調査段階では未検証。

## UIパターンの一次比較（root）

| 参照 | 開く・確定・取り消し | キーとフォーカス | 今回への材料 |
| --- | --- | --- | --- |
| [WAI-ARIA APG modal dialog](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/) | 起点からdialog内へ、可視の閉じる/取消を用意 | 内部のTab循環、Escape、終了時に起点または次の妥当な操作へ戻す | 内容と最終確認に応じた初期focusをdesignで決める |
| [MDN dialog](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/dialog) | showModalは背景inert、閉鎖とformの送信は別の作用 | 最後に開いたmodalのEscapeと内部focus、明示閉じるボタン | 外側クリックで既存graphまで閉じたり、送信をやり直したりしない |
| fixed TS GraphAddForm/addPane（root P1–P2） | graph内non-modal追加、submit/cancel、作成後は同じpaneを使う | フォーム内TabとEscape、親が起点へfocusを戻す | 利用操作・名前・監督の参考。busyの自動再送をNative不明結果へ移植しない |
| Native LocalGraph/GraphLinksPanel/AgentForkDialog（本文のアンカー） | 既存dialogと内部の編集/確認/結果 | IME/PTY分離、世代照合、元のボタンへの復帰 | Nativeのmodal構造と現行の結果保持を採る理由になる |

rootはP8の実コードから監督がpane単位であることと同じcookie/ownerの再接続照会を確認した。ページ全再ロードを越すブラウザ保存は現在の要求ではなく対象外としてdesignに明記する。同じログインの通常再接続/画面閉鎖は対象。別ログイン/別server/boot変更のNotFoundを未受理と推測して再送しない。
