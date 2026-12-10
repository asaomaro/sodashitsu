# T3 関連 worktree の workspace を一括で閉じる

採用 `ConfirmDialog` の「束ねた worktree も一緒に閉じる」で、対象 workspace 群を一回の現行トポロジー変更として閉じる。Git checkout と登録はそのまま使える。固定 TypeScript HEAD `176b20258b2082fa92b70abebc07e08e3023caef` の `workspaceGrouping.ts::repoMembers`、`SessionModel.ts::repoCloseTargets`、`SessionService.ts::{closeWorkspace,closeWorkspaceOne}` と `ConfirmDialog.vue` を照合した。

## 対象と確認

- 原典は `workspaceGrouping.ts:52` の代表フラグと `:99` の `repoMembers` で、各 checkout の代表を選び、入力順の中から main を先頭に出す。`SessionModel.ts:229` の `Map` 順が入力で、`:597` は先頭にだけ残りの代表を返す。手動グループを跨ぎ、checkout の重複表示は対象外。サービスはモデル変更前に全対象を固定してから1件ずつ既存閉鎖を行う。採用 `ConfirmDialog.vue:84` は先頭1 workspaceの確認だけを対象にし、`:103` で毎回既定オフに戻す。
- Rust では `runtime/panes/workspace_organization.rs:175` の strict 観測と `graph_worktrees.rs:614` の事実、`:670` のトポロジーを共有する。`(strict_rank, UUID)` の worktree ごとの最小値が元の代表フラグに当たり、`domain/src/graph_layout/arrangement.rs:13` の snapshot 順を `graph_worktrees.rs:730` が main 優先で安定ソートする。手動所属の区画に分ける前の `Top::Worktree` が、先頭と一括対象順の正本になる。
- `/api/v1/workspace-management` の既存 `web_management` wrapper で、`inspect_linked`／`close_linked {digest}` の小さな browser 専用 request/reply 型を受け、同じ hub の workspace 管理へ渡す。既存の通常 Cookie・live `ConnectionGrant`・actor 排除を共有する。普通の操作は従来の型と handler を使う。共有 `local_tui.rs` の enum を増やす案では `crates/tui/src/view/tab/workspace_management.rs:469` の網羅分岐を直し、private TUI 入口でも新操作を明示的に拒否する必要がある。browser wrapper のみに新しい型を置けば、現在の private wire と TUI の検証を維持できる。確認結果は対象の順序付き UUID と専用 digest。確定要求は digest を返す。先頭以外・該当なし・観測不明なら一括の確認を返さず、単独確認を使える。
- 複数対象用の digest は単独 `prepare_workspace` の確認証拠を広げる。`ConnectionGrant::id()`、表示中の元 workspace/tab/pane、確定した順序付き workspace UUID、各 repo/worktree の識別と代表、対象 workspace の tab/pane 構成、全対象 pane の `run_id` と active 状態、global focus と workspace 件数を束ねる。strict の repo/worktree キーはパス由来なので、同名で作り直した repo も検出するため該当 common/worktree metadata の identity を既存 `ParentDir` で外へ出さず照合する。確定時に fresh strict 観測と run の refresh を取り直し、同じ証拠を要求する。観測不明・対象、repo、run、接続の変化は停止前に拒否し、一括の指定から単独操作へ落とさない。
- `web/candidate/native-management.ts` の `ClosePreparation` と WeakMap の一度限りの送信記録を使う。確認時に受け取った UUID 群の件数で `ConfirmDialog` の既存チェック欄を出し、表示中の一覧の更新で確認対象を増やさない。`ActionDispatcher.confirmClose` はチェック値を `commitClose` に渡す。`managementHttp(..., apply=true)` は送信前に対象と接続を照合し、応答時に接続を確かめるので、操作自身による WS 状態変化を受け入れられる。成功応答は確定した UUID 群と一致を検査し、既存 `refreshState` で結果を読む。応答を失った操作を再送しない。

## 一回の変更と結果

- `Change { document, added, removed, outcome }` は複数 pane の削除を既に表せる。純粋な `Edit::CloseWorkspace` を候補文書だけに順に計画し `removed` を結合することでも一回保存は可能だが、対象数だけ文書を複製・全検証する。close 専用の内部 `Edit` で単独と一括に共通の削除・focus 修復を使い、選択 UUID の一意性と全件存在を確認して一回の候補を作る。既存 `SessionDocument::plan` の復元処理で desktop bindings と `ungrouped_before_group_id` を保持する。`State::plan_edit` のアプリ pane・view binding の保護を全候補に適用する。`added` は空、`removed` は全対象 pane UUID、`outcome` は既存 `Closed`。
- pane hub から元文書と `Change` を `apply_change_report` に一回渡す。既存 `apply_change_inner` は全対象に stop を送り、PTY の retire を待ってから `StateFiles::save_domain` の元文書照合と atomic replace、一回の確定公開へ進む。公開に伴う通常の slot・グラフ整理も共用する。ここでは元の Rust の順序を維持する。保存失敗でも既に PTY が停止している可能性があるので、停止開始後の失敗や返答喪失は `OutcomeUnknown`。`ShutdownIncomplete` は既存の fault 経路へ渡す。受理した hub job と保存 monitor が処理を所有し、HTTP 待ちの取消・WS 切断で停止や保存を途中放棄しない。
- 成功後の focus と `was_focused` は保存後の実文書と、元の focus が閉鎖対象に含まれたかで返す。現行 `repair_focus` は該当 focus を失ったら `None` を許容する。最後を閉じても空の native 文書を維持する。TypeScript は最後に `recreateIfEmpty` を呼ぶが、作業場所の補完と遷移先作成をここに加えない。

## 確認する fixture

実 Git と隔離 server で、本体優先／本体なし、手動所属跨ぎ、checkout 重複の非代表、チェックなし・取消、同一 repo の代表交代と他 repo、背景 pane/run の再作成、接続の張り直しを確認する。`workspace_management` の既存保存 gate で受理後に応答待ちを失っても全対象の停止と一回の保存が継続すること、保存失敗の結果分類、残存 PTY と最後の空状態を確認する。ブラウザでは採用確認欄の件数と初期オフ、確定送信が一回、確定後は実文書が表示されることを観測する。

## 非選択 workspace・tab と背景 pane の閉鎖

- 元 `ActionDispatcher.ts:916` の確定は `targets` の workspace/tab/pane ID を使う。`:1279` の pane と `:1303` の tab には非 busy 時に直接閉じる経路もあり、`:1292` の pane ボタンと `:1325` の workspace は常に確認。採用版は `closePaneById`／`closePaneWithConfirm`／`closeTabById`／`closeWorkspaceById` を現行 `prepareClose` に集約している。元の対象指定を採用 `ContextMenu` と `ConfirmDialog` の同じ入口で成立させる。閲覧タブの `viewerTabs.remove` は現行どおり。
- 制約は candidate の `NativeManagement.prepare` が操作 ID と現在選択との一致を要求し、`nativeScreenProjection` が `Client.statuses` と `canResize` による描画済み run を求めること。閉鎖用の resolver で `Client.state` の全体から指定 ID を解決し、今の UI 選択と対象を別々に保持する。workspace は対象の active tab、tab は指定 tab、pane は実所属 tab を使う。workspace/tab の観測基準は zoom 内の pane、次いで保存上の選択 pane。アプリ pane と view binding は既存 `State::plan_edit` で保護する。movement は描画済み run を必要とする現行 `nativeScreenProjection` を使う。
- `/api/v1/terminal/move-pane/screen` の `capture_transfer_screen` は通常 connection grant に対して対象 tab の全 terminal slot を refresh し、ブラウザの購読や paint、resize を要求せずに screen を返す。`pane-transfer.ts` の `screen()` の厳密な型、UUID、run の順・重複・`input` 一致検査と、`capture` の layout・zoom・terminal ID・saved focus・対象 ID の検査を共通化する。閉鎖用の検証ではサーバが観測した run を用い、各 run が対象 tab の論理的に可視な terminal 集合の要素であることを確かめる。movement 用 `capture` は従来どおりブラウザで確認済みの run 群との完全一致を求める。背景 pane の可視・非可視はこの API では対象 tab の zoom 状態で決まり、現在どの tab をブラウザに描画しているかからは独立する。
- `validate_management_focus` は `runs` がある場合は `focus.pane_id` がその集合にあることを要求する。workspace/tab の最初の観測基準が停止していて同じ tab に稼働中の表示候補があれば、サーバが実観測した run 一件の pane を `TabFocus` の基準に使える。layout digest は観測基準に依存しない。全停止なら保存上の選択または zoom が既存契約上の基準になる。workspace の `inspect` digest は全 tab の pane/run を再照合する。既存 tab close の照合範囲は tab 内の全 pane ID と論理可視の run。zoom で隠れた sibling の同 UUID 内での run 再起動はこの範囲外。
- UI 選択 revision、connection、対象を引いた元文書を既存 `ClosePreparation` に固定し、準備中の反転と確定前の変化を拒否する。送信は一度。送信後の WS 反映は正常な状態変更なので `managementHttp` の apply 時と同じ接続・応答照合を使う。対象の可視化、選択、購読、resize、返り先の推測を行わない。保存済み focus と画面は既存の応答・`refreshState` から得る。非選択 workspace/tab と、対象 tab で論理可視かつ検証条件を満たす背景 pane はこの Web 変更だけで既存 backend に接続できる。
- zoom で隠れた pane、または停止していて既存 `TabFocus` の基準になれない pane は、現行 `pane_arrangement::screen` と `pane_management::proof` で検証基準と閉鎖対象が同じ UUID のため確定できない。その exact pane を閉じる必要がある入口には、ブラウザの pane close 専用の小さな要求で `target_pane_id` と論理可視な `TabFocus` を分ける。同所属かつ terminal の対象 UUID、全対象 slot、digest と同じ grant をサーバーで照合する。`pane_slots`／`observed` は隠れた run も含められるので、既存 `Edit::ClosePane`、before/after witness、`apply_change_report`、結果不明の `verify` に接続し、観測基準を閉じることはない。既存 movement、private TUI、resize の契約は維持する。
- 実ブラウザで非選択の sidebar workspace、非選択 tab、非フォーカス pane の確認と取消、linked の任意選択、表示・接続を動かさず対象だけが閉じることを観測する。背景の run 再起動、同件数の pane 差替え、zoom、取り消し後の再接続、応答喪失を使い、古い確定拒否、保護対象と元の表示 pane の不変、未確認フォーカスへの遷移なしを確認する。zoom-hidden 対応を足す場合は、隠れた対象と可視基準の UUID を逆にすると拒否されること、停止中対象と動作中 sibling の組合せを実 HTTP で確認する。

### 今回の境界（T4 graph の候補）

通常の非選択 workspace・tab と、対象 tab で論理可視かつ既存の基準にできる pane を閉じる。zoom で隠れた pane と、他の可視 pane が動作中で停止している対象 pane は、既存 API の基準を満たせないため、表示を変えてからやり直すよう示す。グラフからその UUID を直接閉じる導線は、上記の基準と対象を分ける小さな API の候補として T4 で扱い、この作業で受入済みとしない。
