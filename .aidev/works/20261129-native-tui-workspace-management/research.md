# 調査: 通常 TUI のワークスペース管理

## 調べる問いと範囲

作成/改名/終了の既存ロジック、作成先と戻り先、ワークスペース全体を確認してから終了する競合対策、既存 UI と入力の規範を調べた。主担当が固定 TS と Rust の生テキストを直接読んだ。外部資料の代替要約は使っていない。source の固定点と SHA は evidence/research-sources.json。実機・新機能試験はこの工程では未実施。

## 事実

| ID | 一次ソース / アンカー | 読み取った契約 |
| --- | --- | --- |
| F1 | 固定TS `packages/client-core/src/keys/bindings.ts:111` | workspace 新規/改名/終了は prefix+Shift+N/W/D。Rust の prefix 後 N/W/D は未割当。 |
| F2 | 固定TS `packages/tui/src/actions/TuiDispatcher.ts:354` newWorkspace/createWorkspace | 通常は即作成、設定時は名前を先に尋ねる。newCwd を送信し、応答の workspace/tab/pane へ表示を移す。holdInput で新対象への入力を保留する。これは参考ロジックであり、Rust に未導入の自動名/設定/追従互換を再現する要件ではない。 |
| F3 | 同 `closeWorkspaceById:842`、renameWorkspaceById:1374、confirmRenameWorkspace:1421 | 終了確認の対象を UUID で保持。条件付き確認設定と linked worktree 操作がある。改名は既存名を初期値とし空で自動名に戻す。Rust は linked worktree 削除/自動名の互換処理を足さず、通常タブ管理と同じ常時明示確認・空文字を許す現行名を使える。 |
| F4 | Rust `crates/domain/src/model.rs::Workspace::single`、validate.rs::snapshot/text | 新workspace/tab/paneは UUID、既定名は空、project_dir/group_id は None。名前は16KiBとNUL禁止、空は許容。schemaを変えずに作成・改名・削除できる。 |
| F5 | `crates/domain/src/operations.rs::Edit/Change/SessionDocument::plan` | AddTab/CloseTab/RenameTab はあるが workspace 三操作はない。Change は document/added/removed/outcome を公開し、純粋計画を既存 actor の topology に渡せる。workspace向けの純粋計画を追加するのが既存方針に沿う。 |
| F6 | `crates/server/src/runtime/panes/hub.rs::plan_workspace/create_workspace` | 通常RESTの作成は cwd/shell 必須。singleから候補、spawn、保存/公開、slot登録。plan_workspace は fork などでも利用される。既存汎用入口の大改修を本workへ混ぜる必要はない。 |
| F7 | 同 `execute::Operation::Remove` | app所有workspaceを拒否。全子を先にstopし、observingならBusy、その後retire/保存/公開。stop後Busyもあるため、副作用なしの拒否とは呼べない。focusは削除対象の場合Noneにする。 |
| F8 | `panes/topology.rs::{plan_edit,apply_change_report,apply_change_inner,rollback_change}` | protected差分拒否、全removedの停止/回収、保存と公開、slot更新を一元管理。publicationがない場合にも停止が起き得る。AddのSpawnFailedはrollbackを通過した場合だけ既知拒否、その他適用後失敗は結果不明として扱う。ShutdownIncompleteはfaultを維持する。 |
| F9 | `panes/tab_management.rs::prepare_tab_management`、`http/tab_management.rs`、`protocol/local_tui.rs` | private route、grant、表示中tabのdigestと可視run集合をactorで検査。全pane集合をCloseで別検査する。空struct variantの厳密decode、必須nullable、HTTP statusと型の一致を使う。新workspace操作でも同じ規律が必要だが、この証明だけでは背景tab/runの交代を検出しない。 |
| F10 | `crates/tui/src/connection/tab.rs::read_tab_state/tab_management_context` | state_readで読むのは保存domain。全workspaceのruntime run一覧は含まない。背景tabのrun交代も検出するにはactor所有下で全配下の状態を捕捉する読取と再照合が必要。 |
| F11 | `crates/tui/src/view/tab/tab_management.rs`、`connection/tab.rs::verify_management_focus/verify_managed_child` | 旧run/layoutでの復帰証明、更新1回、入力停止、接続snapshotのfocus照合、描画とACK後の復帰が使える。結果不明でも古いpane UUIDだけを頼りに新runへ入力を開かない。Returnは子tabに結び付くのでworkspaceの子にも所有を明確にする必要がある。 |
| F12 | `scripts/smoke_terminal_tab_management.py`、既存 workspace-navigation fixture | namespace/private state、通常入口、完成VT、実PTYとPID、lostreply、保存再起動、実SSH拒否の素材がある。全workspace終了は複数tab・背景の実run交代の検査を加えて観測する。 |

## UI の規範と採る方向

既存 Rust タブ管理と TS dispatcher の2実装を比較した。両方とも現在対象の名前を初期値とする編集、確定/取消、更新後の入力保留がある。Rust の終了は常に単独 y、Enter/貼付けでは非確定。TS の条件付き確認や自動名・設定依存を持ち込まず Rust の規範を維持する。新三操作は prefix+N/W/D が衝突せず、既存ワークスペース選択 prefix+u も維持できる。作成条件は現行 tab の保存cwd/shell と workspace project_dir を一次情報とし、実プロセスのcwd推測をしない。

## 設計へ残す判断

- workspace三操作を既存 domain Change に追加し、既存 apply_change_report の所有と結果分類を使う。既存汎用Create/Removeの大改修を同時にしない。
- 構成/全配下run/global focusをactorの同じ読取で捕捉した bounded context を確認画面へ渡し、確定時に再照合する方法を具体化する。保存domainだけのclient側ハッシュでは背景runを守れない。
- 作成後の戻り先は元TabRestoreを新workspaceの所有に結び付け、別の手動移動で破棄する。閉じた後に保存 focus がNoneでも、元の同一run/layoutが残るときだけ表示を戻す。別クライアントの新しいfocusへ書き戻さない。
- 最後のworkspaceを閉じたらTUI終了し、自動で初期workspaceを作り直さない。
- UI操作の入口はN/W/D、既存draft/描画/入力停止の小さな共通化にとどめる。複製した巨大なviewer分岐や新常駐処理は避ける。

## 実装アンカー

T1: domain operations.rs と専用tests、protocol/local_tui、server panes/{tab_management,hub,mod,topology} と新workspace管理module、http、private bridge tests。T2: tui input/interactive、connection/tab、view/tabと管理module・draft。T3: scripts/smoke と実PTY fixture、docs/tui、progressの既存workspace-management 1/36だけを正式受入時に更新。

## 未検証と制約

新操作は未実装で、試験による受入はまだない。全子process回収、背景run交代、受付後切断、保存障害/結果不明の結合をtestへ引き継ぐ。Linux local通常入口だけを受入対象とし、遠隔/固定タブ/他OSを完了扱いにしない。
