# 調査：通常TUIでペインを別のタブへ移す

固定参照は `/workspaces/sodashitsu-main-live-assistant-agents` の `176b20258b2082fa92b70abebc07e08e3023caef`。Rust側は `/workspaces/sodashiitsu-rust` の `389b64200fff61c13e28f5b6f1dd2bd2368a66c3`。主担当が固定版の該当定義・試験・呼び出しを直接読み、Rust側は内部構造の調査結果も主担当が主要箇所と照合した。記載箇所の参照元をファイルのSHA-256とGitオブジェクト一致結果で固定した。[参照元の固定記録](evidence/research-sources.json)・[要件](requirements.md)

## 調査の問い

- Q1 — 既存タブと新しいタブへの移動で、ペイン、分割、フォーカス、空になる親をどう扱うか。Rustで端末実行を保持する境界はどこか。（F1〜F3、F7〜F9）
- Q2 — worktreeの境界をどのデータで判定し、アプリ表示・ビューと、所属に依存する通知・権限・グラフをどう保護できるか。（F3〜F5、F8〜F13）
- Q3 — 通常TUIの候補一覧、確認、取消、描画後の入力再開に使える既存の操作は何か。停止ペイン、応答喪失、固定・SSH経路をどの既存観測で検証できるか。（F6、F14〜F16）

## 判明した事実

### 固定TypeScript版

- F1 — `moveToTab` は既存の端末ペインを移動先の保存フォーカスの右に新しい分割で挿入する。移動元の分割から取り除き、ペインが残る場合はフォーカスを救済する。元と先の拡大を解除し、空の親を整理した後に全体のフォーカスを移動先へ合わせる。同じタブと存在しない移動先は変更なし。`moveToNewTab` は指定ワークスペースに新タブを先に作り、その最初のペインにする。同じワークスペースの唯一のペインを切り出してもワークスペースは残る。`packages/server/src/session/SessionModel.ts:955,989`、`SessionModel.test.ts:538` 以降。
- F2 — 移動の後始末はタブの器だけを閉じる専用経路を使う。通常のタブ終了は配下のペインも削除する。空のタブに仮想アンカーがあればそのアンカーを除く。サービスは構成の通知と保存を行い、移した端末の生成・終了は呼ばない。`packages/server/src/session/SessionModel.ts:905`、同階層 `SessionService.ts:1289,1320`、`SessionService.test.ts:475–675`。
- F3 — 両移動の入口で `requireTerminalPane` が表示専用の仮想ペインを拒否する。モデルの移動に端末の稼働条件はない。移す側を指す元タブのビューは元版のモデルでは取り除かれる。Rust版で維持する保護はF8を参照。`packages/server/src/session/SessionModel.ts:431,955,989`。
- F4 — 同じワークスペースは許可される。別ワークスペースでは両者の `worktreeKey` が同じ場合か、両者とも非Gitで末尾の区切りを除いた `workspace.cwd` が同じ場合に許可される。片方だけがGit、異なるworktree、異なる非Gitの作業ディレクトリは `different_worktree` でモデルの変更前に拒否される。`packages/client-core/src/workspace/paneMoveScope.ts:25`、`packages/server/src/surface/methods/pane.ts:126,139`、同階層 `index.test.ts:745`。
- F5 — Git識別の調査先は `projectDir` が優先され、次に最初のタブの最初の葉の現在のペインcwd、最後に `workspace.cwd` を使う。調査中に対象の場所が変わった結果は棄却される。この更新済みのGit識別結果と、F4の非Gitの `workspace.cwd` 比較は用途が異なる。`packages/server/src/session/SessionService.ts:569` の `identityCwdOf`、`packages/server/src/git/GitInfoPoller.ts:104–178`。
- F6 — 元版TUIはドラッグで移動を開始し、成功を待って移動先を開く。待機中に利用者が別の画面へ移った場合は追わず、拒否理由は通知に出す。今回は成功後の行き先と拒否理由の扱いを参照する。`packages/tui/src/actions/TuiDispatcher.ts:974,995`、同階層 `TuiDispatcher.test.ts:1335` 以降。

### 現行Rust版

- F7 — `Tab` はペイン・ビュー・分割・フォーカス・拡大を持ち、端末ペインがcwdとシェルを持つ。検証はワークスペース配下のタブ非空、全UUIDの一意性、レイアウトの葉とペイン集合の一致、木の深さなどを確認する。`remove_tab_pane` は参照ビューも削除する。終了編集は削除IDを返し、同じタブの辺移動は予約済み分割IDと既存の全IDの衝突を検査する。`crates/domain/src/model.rs` の `Tab`・`PaneContent`、`validate.rs`、`operations.rs:380,545,561,641`。
- F8 — `plan_edit` は更新前後の `protected` の一致を要求する。アプリの所属・cwd・project・タブ・ペインとビューのバインド情報が比較に含まれる。通常の端末追加や分割の形の変更は、この比較だけでは拒否されない。ペインの移動に伴い既存ビューを除去する案は、この保護を変えてしまう。`crates/server/src/runtime/panes/topology.rs` の `plan_edit` と `protected`（285行以降）。
- F9 — `apply_change_inner` は追加端末を起動し、削除端末を停止・回収する。保存と公開後、残る既存 `Slot` のペイン情報を更新する。`Slot` はrun、ハンドル、実行に結びつくcapabilityなどを所有する。所属に依存する状態として `fresh_slot` が選んだワークスペースのwatchハンドルが `NoticeState` に入る。`crates/server/src/runtime/panes/topology.rs:250`、同階層 `hub.rs:106,145,185,1196`。
- F10 — 保存後の `Source::publish` は拡張のスコープを同期して公開し、現在の文書とリビジョンを更新してからトポロジーを通知する。拡張コントローラーはペインのワークスペースやprojectの差を検出する。agent bindingは要求されたワークスペースにペインが現在属することを検査し、`GraphWrite::with_current` は両端の現在のスコープを再検査する。これらは現行の所属確認点。保持中の認可の扱いは各操作の確認が必要。`crates/server/src/runtime/panes/source.rs:259,303`、`crates/extension-host/src/controller/model.rs:417,645`、`crates/server/src/runtime/agents/binding.rs:615,724`、`crates/server/src/runtime/panes/graph_delivery/authority.rs:235`。
- F11 — `WorkspaceChanges` はワークスペースごとのwatchで、`NoticeState` と待機・完了の候補や証明がハンドルを保持する。通知購読はトポロジーとワークスペースwatchのどちらが進んでも一覧を取り直す。所属変更の直後に一覧が更新されることと、移動後に生じる通知が新しいwatchを進めることは別々に観測できる。`crates/server/src/runtime/panes/notifications.rs:97,409,428,445,467`、`crates/server/src/runtime/ws/notifications/live.rs:40,96`。
- F12 — graph deliveryの観測キャッシュはペイン単位。`source_changed` はrun・agent・完了・承認の変化を比較する。既存のトポロジー更新で `reconcile_graph_delivery` を呼ぶ条件は削除ペインの存在であり、`forget_graph_run` は観測・サンプリングを外す。F10の所属確認と、保持中の候補やキャッシュの再評価はそれぞれの実装点を持つ。`crates/server/src/runtime/panes/graph_delivery.rs:42,283,526,762,777`、同階層 `topology.rs:236`、`hub.rs:895,920`。
- F13 — `Probe::identify` は `ParentDir` で開いたディレクトリを基準に、固定引数のGit問い合わせを行い、上限16KiBで結果を回収して現在のディレクトリを再確認する。実行不能・エラーと確定した `None` は区別する。この問い合わせはコミット済みグラフ用の `HEAD^{commit}` を含むため、Git管理下でもHEAD未作成時は `None` になる。グラフ側はforeground・OSC 7・設定cwdを選び、5秒キャッシュと有界の `OperationPool` による照合を持つ。キャッシュに命中しても、移動確定時の最新の所属を別途確認する余地がある。`crates/server/src/runtime/git_history/graph_identity.rs:15,32,53`、`crates/server/src/runtime/panes/graph_worktrees.rs:53,75,155`、`crates/persist/src/operation.rs:342`。
- F14 — 接続先選択は上下移動、Enter、取消、無効行の表示とスクロールを持つ。ワークスペースの切替は数字で直接選択し、3秒またはリサイズで閉じる。画面行数で一覧を切る。同じタブ内の配置編集は、方向キーや `h`・`j`・`k`・`l`、段階が変わった読み取りの後続入力の隔離、描画後の入力再開を持つ。現在のprefix割当では `m` が接続先、`A` が配置、`M` は当該matchで未割当。`crates/tui/src/input.rs:591–645`、`crates/tui/src/view/tab/machine.rs:774,818`、`crates/tui/src/view/tab.rs:64,2572,2990`、`crates/tui/src/screen.rs:90`、`crates/tui/src/view/tab/pane_arrangement.rs` の `Editor`。
- F15 — 同じタブの `ArrangementScreen` は画面の選択、可視run、通常入力先、サーバーに保存されたフォーカスを区別する。元接続で準備・適用し、予定した状態を候補接続で照合する。描画とACKのあとに最終照合し、描画した入力先の証明を確認して入力を再開する。成功または結果不明は予定afterを照合し、取消・確実な拒否はbeforeへ戻る。`TabRestore` は同じタブの表示対象用で、非表示runや別ワークスペースへの所属変更の証明を含まない。停止ペインの選択は稼働中の入力先と分け、明示的に選ぶまで通常入力を保留できる。`crates/tui/src/connection/tab.rs:340,973–1049,1052,1077`、`crates/tui/src/view/tab/pane_arrangement.rs:465,707,871`、`crates/tui/src/view/tab.rs:3196,3219`。
- F16 — 既存の実TTY試験は `OrdinalTap` でリクエスト全体と適用の元接続・照合の候補接続、実ACKの前後、適用後の応答喪失と一回送信、同PID・runの端末で新規入力を観測する。通常二入口と固定・実SSHでの拒否、同じ読み取りに含まれる通常入力も既存の観測対象。移動元と先の両側、空の親、worktreeと新旧の所属は新たに観測する必要がある。`scripts/smoke_terminal_pane_arrangement.py:192,507`、`scripts/smoke_terminal_pane_management.py:432,459`。

- F17 — 完了の物理証拠 `CompletionScope` はrun・プロセス・手入力世代を持ち、ワークスペースTarget自体は持たない。通知のwatchは後から結び付く。`WaitingNotice::retire` は通知自身と返信のgateを閉じるが、完了証拠のcancelは呼ばない。一方、完了証拠の `publish` はretired・手入力・foregroundを再確認する。従って既存通知の単純なwatch差し替えと、旧返信の失効・完了証拠の有効性は分けて設計する。`crates/server/src/runtime/panes/notifications.rs:20,97,156,372`。report全体の消去を移動の後処理に選ぶ根拠はなく、通知の再生成／継承と進行中の処理の扱いはdesignで定める。

## UIの既存パターンと採用候補

| 通常TUIの操作 | 開く・キーボード選択 | 確定・取消 | フォーカスの行き先 | 今回に適用できる点 |
|---|---|---|---|---|
| 接続先選択（F14） | `m` の入口から一覧。上下キーと表示窓のスクロール。無効状態も表示 | 有効行はEnter。Escで取消。無効行でのEnterは理由を表示 | 選択後は新しい接続への切替へ進み、取消は元の画面への復帰へ進む | 同名の候補も所属と短いUUIDで識別し、画面外の候補へ移動できる一覧の出発点 |
| ワークスペースの切替（F14） | `u` の入口から表示中の候補を数字で直接選択 | 数字が選択兼確定。Esc・時間切れ・リサイズで閉じる | 選んだワークスペースのタブへ進む。閉じた場合は元の画面へ戻る | 表示番号と取得済み候補を対応させる点を参照する。画面行数で打ち切る挙動は遠い候補への到達を妨げる |
| 同じタブ内の配置編集（F14・F15） | `A` の入口から開き、方向キーまたは `h`・`j`・`k`・`l` で操作 | 段階ごとに描画し、切替前と同じ読み取りの残りを破棄する。取消は元の状態へ戻る | 処理中はTUIが入力を所有。予定状態、描画、ACKの確認後に照合済みの実行へ復帰する | 選択と確認を分け、貼り付け・マウス・読み取りをまたぐ入力を隔離する境界に使う |

候補数に応じてスクロールできる一覧と、配置編集の選択・確認・入力再開の境界を組み合わせる案が要件に合う。候補選択のキーで移動の確定も行うと、空になる移動元を読む機会がなくなる。確定キーの割当、表示順、最小画面での表示と確定抑止はdesignで決める。成功後は移動先の同じペイン、取消後は照合済みの元ペイン、停止時は明示選択待ちを行き先とする。[相互作用の受け入れ基準](requirements.md#相互作用の受け入れ基準)

## 影響範囲

- ドメインの木編集、タブ・ワークスペースの後始末とフォーカス、型検査・現在形式の保存。ローカルTUIの管理型、サーバーの適用と公開、既存Slotの所属依存状態に波及する。（F7〜F13）
- TUIの準備、候補一覧と確認、移動先への切替・入力再開。関連する実TTY fixture、通常入口と拒否経路、公開後の通知・操作の観測が対象。既存のRust版TUIとサーバーで利用経路を閉じられる範囲に収める。（F14〜F16）

## 実現性 / リスク

- 配置と端末の生存期間を分ける既存経路が利用できる。終了編集を流用して移したIDを削除集合へ入れると、同じUUIDでも元run/PIDを失う。空の親の整理を保存に含め、アプリ・ビュー保護を経由できる編集が必要。（F1〜F3、F7〜F9）
- worktreeの問い合わせには固定Gitクエリ、ディレクトリの再確認、有界実行を再利用できる。HEAD未作成、Git実行失敗、ディレクトリの差し替え、照合後の変更が識別上のリスク。現行のコミット済みグラフ向け `None` を、そのまま移動可否の非Git証明として使うと分類を誤る。（F4・F5・F13）
- 所属変更直後の一覧再取得、以後の通知watch、進行中操作の権限、キャッシュの再評価は観測窓が異なる。F10〜F12は実装済みの確認点と新しい経路の拡張点を示す。実行と結びつく状態を保ちながら所属依存の状態を切り替える順序を確定し、移動の直前に取得した操作、候補、購読で試す必要がある。
- 以前の状態が一度読めても、受付済みでまだ保存されていない操作を否定できない。適用を再送せず、確実な未適用または予定afterを照合する経路が必要。最初の描画前から入力が通ると別runへ届くため、描画・ACK・最終照合の既存の境界を保つ。（F15・F16、AC6・AC7・AC-I4・AC-I5）

## 実装アンカー

| ID | 箇所 | 再利用・確認の起点 |
|---|---|---|
| A1 | `crates/domain/src/operations.rs:380,641`、`crates/domain/src/validate.rs` | 木の葉の除去・辺への挿入、UUIDの一意性、空の親を整理した後の形（F7） |
| A2 | `crates/protocol/src/local_tui.rs:59,134,145`、`crates/server/src/runtime/panes/topology.rs::plan_edit/apply_change_inner` | 現行の画面と予定状態の照合型、適用・保存・追加削除・保護の境界（F8・F9・F15） |
| A3 | `crates/server/src/runtime/panes/source.rs:259,303`、`crates/server/src/runtime/agents/binding.rs:724`、`crates/server/src/runtime/panes/graph_delivery/authority.rs:235` | 所属の公開と現在の所属を問う権限検査（F10） |
| A4 | `crates/server/src/runtime/panes/hub.rs:106,895,920,1196`、同階層 `notifications.rs:409,428`、`graph_delivery.rs:42,777`、`crates/server/src/runtime/ws/notifications/live.rs:40,96` | Slotの所有、通知の新旧watch、観測キャッシュと候補の再評価（F9・F11・F12） |
| A5 | `crates/server/src/runtime/git_history/graph_identity.rs::Probe/query`、`crates/server/src/runtime/panes/graph_worktrees.rs:53,155` | 固定Git問い合わせ、cwd再確認、有界の `OperationPool`（F13）。移動専用の所属判定入口は未実装 |
| A6 | `crates/tui/src/view/tab/machine.rs:774,818`、`crates/tui/src/view/tab.rs:2572,2990,3196`、同階層 `tab/pane_arrangement.rs:465,871`、`crates/tui/src/connection/tab.rs:973` | 一覧と物理読み取りの分離、候補照合・描画・ACK・停止選択の扱い（F14・F15） |
| A7 | `scripts/smoke_terminal_pane_arrangement.py:192`、`scripts/smoke_terminal_pane_management.py:432`、`crates/server/tests/topology.rs:181`、`crates/server/src/runtime/panes/tests/notification_ws.rs:462,528,593,631`、`crates/server/src/runtime/ws/graph/tests.rs:386,778` | 実TTY、同時実行、PTYと保存再起動、通知の候補失効、graphの認可・完了配送を観測するfixture（F10〜F12・F16） |

## 実装時の注意

- タブの終了と移動後の空タブの整理は端末の所有に与える影響が異なる。新しいタブを同じワークスペースへ作るケースでは、元の親を空と判定する時点に注意する。移動元に残るビューやアプリのバインドは既存保護で照合する。（F1〜F3、F7〜F9）
- ワークスペースのID・通知世代・拡張のリビジョン・runのcapabilityは照合対象が異なる。同じrunを保存しても、移動前の所属を根拠に保留された処理や、watchを持つ候補の扱いには検証が要る。（F9〜F12）
- 既存の退避情報には旧タブのUUIDと表示対象が入る。空になって消えた親へ通常入力を戻す処理を組み合わせる場合は、退避情報を有効とする条件を確かめる。停止選択があるときは新しい画面の別の稼働ペインを入力先にしない。`crates/tui/src/view/tab/workspace_management.rs:15,454,489`、F15。
- `MAX_PANES` は64、TUIの管理応答の上限は128KiB。候補一覧と照合型のサイズ、全候補に到達できること、狭い画面で移動先や影響を読めることを確かめる。`crates/domain/src/lib.rs:15`、`crates/tui/src/connection.rs:61`、F14。
- 過去の互換例外を移す範囲から外す。既存fixtureを使い、隔離stateで受入を観測する。実装後の検証は既存release target・固定した正例・正式な別worktree起動で行う。負対照は変異を復元し、次の変異前に同じ正例で成功を確認する。[プロジェクトの作業規約](../../../AGENTS.md)・[決定記録](decisions.md)

## designへの申し送り

- 移動元の画面選択、保存フォーカスと移動先の挿入点、両側の全既存run・停止状態、worktreeと所属の現在性、空の親を含む予定afterを照合の対象として具体化する。新タブ・新分割のUUIDは計画から適用と復帰まで同じ値を使う。既存画面の可視runだけで両側の証明を作らない。（F1・F7・F15）
- Git識別では現行の固定クエリ、`ParentDir`、有界の `OperationPool` の再利用を検討する。HEAD未作成のGit管理下と確定非Gitを区別できる条件、現在のcwdの選び方、適用時の再照合を定める。独自のGit実装やSSH経路の追加は不要。（F4・F5・F13）
- Slotとrunを保持したまま通知ハンドルと保持中候補をどう扱い、新旧watch、関連表示・graph、旧所属の操作をいつ照合するかを定める。拡張・agent binding・GraphWriteの現在性と、graph観測や完了通知の再評価を別々に検証する。（F9〜F12）
- 一覧の選択・確認、拡大の扱い、停止時の明示選択、確実な拒否と結果不明の画面を具体化する。既存の構造照合と描画後入力再開を共有できる境界を確認し、別タブでの候補の照合、古いscopeの拒否、結果不明時の再送なしを固定する。実TTYで候補末尾、確認直後の同じ読み取り、実ACKの前後、移動後の新しい入力を観測する。（F14〜F16）
