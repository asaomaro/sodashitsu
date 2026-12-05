# 調査 — ワークスペースの名前・順・手動グループ

## 調査の問い

- 保存形式を広げずにグループ・所属・表示順を表現できるか。通常の更新、状態配信、保存結果の分類はどこを通るか。
- 固定 TS の手動グループ操作を native の既存 Git/worktree・連携グラフへどう対応付けるか。
- 通常 Web・CLI・TUI の入口と入力復帰はどこを再利用できるか。何を確定時に再確認する必要があるか。

## 判明した事実

### 保存・更新

- `Snapshot.groups: Vec<Group>`、`Snapshot.workspaces: Vec<Workspace>`、`Workspace.group_id: Option<Uuid>`、`Group { id, label, collapsed }` は current schema にある。保存順は既存配列で表現できる。既存検証は ID の一意性・参照・上限と、ラベルの UTF-8 16 KiB、NUL 拒否、空文字許可を担う。グループ ID も既存 `new_id()` と同じ生成方法が使える。`crates/domain/src/model.rs:14,23,164`、`crates/domain/src/validate.rs:4,78`、`crates/domain/src/lib.rs:24,44`。
- `SessionDocument::plan` は immutable document を複製し、`RenameWorkspace` は label のみを編集する。既存の `MoveTab` は同じ workspace 内の before anchor を検査して挿入する。通常 plan は完成した document を検証し、desktop binding を引き継ぐ。手動グループと workspace 自体の順に対応する edit は現在の列挙にない。`crates/domain/src/operations.rs:34,449,471,603,761`。
- `Hub::call` が通常セッションを確認して owner へ投入し、`State::edit` が現在 document から plan する。通常の `apply_change_report` は保存の置換効果と公開の有無を報告する。トポロジの既存発行処理で PTY を起動・停止する分岐は `Change.added/removed` の要素にのみ作用する。metadata 操作に空の差分を返せば既存の保存経路を使える。拡張の保護対象は UUID と実際の app/view binding scope などで比較し、workspace の label・所属・表示順は保護対象の変更を生じない。`crates/server/src/runtime/panes/mod.rs:1546`、`crates/server/src/runtime/panes/topology.rs:12,38,134,179,262,278,333`。
- `publish_domain` は通常の `StateFiles::save_domain` で置換を確認してから `Source::publish` に渡す。置換できず元の状態も確認できない場合、または置換後の公開や後処理が失敗した場合は接続を fault させる。公開済み document は `Source::changed` から WebSocket の `state_changed` に流れる。Web は `document()` で既に groups/所属を検証し、`Client.publish` は消えた pane を離脱させる。UUID が保たれる更新は既存選択と照合できる。`crates/server/src/runtime/panes/hub.rs:1402,1465`、`crates/server/src/runtime/panes/source.rs:260,299`、`crates/server/src/runtime/ws.rs:1619`、`web/src/protocol.ts:326`、`web/src/client.ts:608,663,2641`。

### 手動グループと Git/worktree

- 固定 TS の root 一次照合では、作成は UUID・未折り畳み、削除はメンバーを未所属末尾に元の順で戻す。追加先・解除先も末尾。同一所属内の順変更は端で巡回しない。折り畳んでも現在 workspace 行は残る。repo/worktree の代表項目をドラッグする場合は配下全体が単位となる一方、workspace のコンテキストメニューでは対象 workspace UUID から所属変更に入れる。[root の固定参照と該当ソースの索引](primary-notes.md)
- native の Git/worktree のグラフは検証済み Git identity と取得順 rank から一つの worktree につき代表 workspace を選び、common path が一致する代表をまとめる。manual の所属・折り畳みを配置の入力にせず、workspace/tab/layout 順と既存座標から表示する。グラフの読取り行には既に保存済み `group_id` が載る。workspace 配列の並べ替えはグラフの既定表示順にも波及し得るが、Git の同一性・既存座標・線の UUID を変える必要はない。`crates/server/src/runtime/panes/graph_worktrees.rs:446`、`crates/domain/src/graph_layout/arrangement.rs:5,13,41`、`crates/server/src/runtime/panes/graph.rs:58,117`、`web/src/agent-graph.ts:56`。
- native Web の通常 sidebar は workspace を直接列挙し、TUI の通常一覧も UUID で workspace を選ぶ。既存の通常一覧には Git リポジトリをまとめて編集する項目がない。native の通常一覧でグループ所属を編集する場合に使える単位は既存 workspace UUID であり、Git の代表を得るための再スキャンは不要。`web/src/components/WorkspaceSession.vue:2114`、`crates/tui/src/navigation.rs:51`、`crates/server/src/runtime/panes/graph_worktrees.rs:446`。

### 利用入口と適用結果

- Web の `WorkspaceSession.vue` は current state と選択 UUID を別に保持し、`WorkspaceEdit` と `Client.edit` はタブ・ペインの通常操作を送る。Web には workspace 改名のフォームがない。state の現況読み直しは `refreshState`、ペインを選ぶ動作は `selectWorkspace` / `choose` が扱う。折り畳みを一覧だけに反映し、表示対象の検索用 `items` や active pane の監視から除外しない形にできる。`web/src/workspace.ts:3`、`web/src/client.ts:2641`、`web/src/components/WorkspaceSession.vue:237,288,415,1205,1554,2114`。
- 現在の HTTP `/api/v1/workspace-operations` は生の domain `Edit` をデコードして owner に委ねる。この path は remote machine の HTTP ブリッジでも許可され、同じ router に入る。新しい edit を列挙へ足すだけで旧入口から実行できるため、通常ローカル経路だけの新操作にはサーバー側の経路・edit の制限が必要。旧 HTTP の本文上限と Web の edit 送信上限は JSON 8 KiB。domain の label 上限と転送上限は異なる。既存汎用 HTTP の `operation_error` は保存失敗を含む複数の結果を 503 に畳む。`crates/server/src/runtime/http.rs:316,599,792,1158`、`crates/server/src/runtime/bridge/dispatch.rs:67,203,229`、`web/src/client.ts:2649`。
- `sodactl workspace` は通常ログイン・完全な UUID・`--url` を使い、`list` は現在の名前と PJ を返す。既存 `rename` は `rename_workspace` を POST する。終了には同じ UUID の `--confirm` を要求し、結果が不明な場合には現在状態を読んで観測結果を使える。現在の `mutation` は作成・更新・終了の応答形を限定するので、グループ UUID や順変更結果の応答をそのまま流用できない。`crates/sodactl/src/workspace.rs:80,147,328,441,458`、`docs/sodactl.md:21`。
- TUI の通常 `Ctrl+B W` は既存 rename、`Ctrl+B u` は既存の番号選択。後者は groups 配列順に所属 workspace を列挙して未所属を最後に出す。配列内の順を維持し、折り畳まれたグループの現在 workspace だけは一覧にも残す。上限 9 と画面高による切り詰めはクイック選択の契約であり、管理一覧の対象探索にはそのまま使えない。`crates/tui/src/navigation.rs:51`、`crates/tui/src/connection/tab.rs:625`、`crates/tui/src/view/tab.rs:3839`、`docs/tui.md:153,163`。
- 既存 TUI の `manage_displayed_workspace` は操作中の PTY 入力を止め、確認を表示し、取消時や応答後に元の tab/run を検査して表示を復元する。専用 HTTP の `ConnectionGrant` は通常セッションと接続を検証する。既存サーバーの `prepare_workspace` は終了確認にも使うため、workspace 内の全 slot を refresh して run のスナップショット込みの digest を作る。既存経路の入力隔離と復帰を再利用できるが、新しいメタデータ操作の確定には対象と操作が影響するメタデータを直接確認できる。`crates/tui/src/view/tab/workspace_management.rs:132,249,277,379,442`、`crates/tui/src/connection/workspace_management.rs:103`、`crates/server/src/runtime/http/workspace_management.rs:16`、`crates/server/src/runtime/panes/workspace_management.rs:171,213`。

## 既存 UI パターンとの比較

| パターン | 開く・確定・取消 | キーボード・フォーカスの行き先 |
| --- | --- | --- |
| W3C APG の [Modal Dialog](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/) と [Disclosure](https://www.w3.org/WAI/ARIA/apg/patterns/disclosure/) | Dialog 内に可視の閉じる操作を置く。影響の大きい確認は安全な選択肢を初期 focus にできる。Disclosure はボタンと表示対象を組にする。 | Dialog は内側の初期 focus、Tab/Shift+Tab の循環、Esc、呼出元または後続の適切な場所への復帰。Disclosure は Enter/Space と `aria-expanded`。 [root の一次照合](primary-notes.md#追加のroot一次読解) |
| Web の接続先管理 | 通常画面から native dialog を開き、行操作から編集、削除等は意図を分けて確認。Esc は確認から編集、編集から一覧、一覧から閉鎖へ戻る。 | 開くと見出し、編集・確認では対応する操作へ移動。世代と opener の存在を確認して戻す。IME と貼り付け等は dialog で扱う。`web/src/components/MachineManager.vue:129,142,178,192,215` |
| Web の既存構造編集と表示面の折り畳み | 既存構造編集は別の確定ボタン。削除などでは既定フォーカスが取消。表示面は名前のある disclosure button で開閉し、内容と `aria-expanded` を対応させる。 | 構造編集は入力欄または取消で開始し、終わると opener か現在の操作先へ戻る。既存の Git dialog は元の workspace/pane/run と接続の現況を照合してから端末に戻す。`web/src/components/WorkspaceSession.vue:425,429,1329,1395,2174`、`web/src/components/DisplaySurface.vue:22` |
| 通常 TUI の作成・改名・終了 | Ctrl+B の管理キーで開き、改名は既存名を編集して Enter、終了は影響を表示して単独の y。Esc 等で取消。 | overlay 中は入力を止め、貼り付けは確定に使わない。元の表示へ戻すときは既存の同 run の復元を確認する。`docs/tui.md:153`、`crates/tui/src/view/tab/workspace_management.rs:132,249,277,379` |

折り畳みは開閉を表すボタンと現在選択の表示、名前・所属・削除等は確定対象が読める管理画面が既存の操作と整合する。Web の構造編集だけでは IME の扱いが足りない箇所があるため、接続先管理や `WorkspaceFiles` の composition guard も参照する。端末への復帰は一般の dialog が opener に戻る動作と別に、現在接続・選択・run とフォーカスの所有が続くときにだけ成立する。`web/src/components/WorkspaceFiles.vue:47,62,73`、`web/src/client.ts:2264,2356`。

## 影響範囲・実装アンカー

| 対象 | 起点 |
| --- | --- |
| Domain と保存 | `crates/domain/src/operations.rs:449` `SessionDocument::plan`、`crates/server/src/runtime/panes/topology.rs:18,38` `plan_edit/apply_change_report`、`crates/server/src/runtime/panes/hub.rs:1402` `publish_domain` |
| 通常 HTTP と状態取得 | `crates/server/src/runtime/http.rs:457,792,1158`、`crates/server/src/runtime/bridge/dispatch.rs:67`、`crates/server/src/runtime/ws.rs:1619` |
| Web sidebar、確認、入力復帰 | `web/src/components/WorkspaceSession.vue:233,429,1329,1425,2114,2136`、`web/src/client.ts:2264,2356,2641`、`web/src/components/MachineManager.vue:192` |
| CLI の構文と結果 | `crates/sodactl/src/workspace.rs:110,328,441`、`crates/sodactl/src/main.rs:56`、`docs/sodactl.md:21` |
| TUI の管理と一覧 | `crates/tui/src/input.rs:807`、`crates/tui/src/view/tab/workspace_management.rs:132,379`、`crates/tui/src/view/tab.rs:3839`、`crates/tui/src/navigation.rs:51`、`docs/tui.md:153` |
| 検証を拡張する起点 | `crates/domain/tests/operations.rs:464`、`crates/server/src/runtime/bridge/local_tui/tests/workspace_management.rs`、`web/tests/browser.spec.ts:162,197,208,222`、`scripts/smoke_terminal_workspace_management.py` |

## 実装時の注意・design への申し送り

- 対象 workspace と所属、対象グループと現在のラベル/折り畳み、削除の影響範囲、同じ入れ物の移動先など、利用者が確認した内容に関係する現在値を owner で照合する。対象外の端末の出力や実行状態まで確定の前提にすると、通常作業中に無関係な変化で拒否される。表示復帰の同 run 照合は更新の対象照合から独立して扱える。
- workspace 配列の操作ではグループ内で見える順と他の入れ物の相対順を区別する。グループを削除しても focus・workspace・tab・pane は既存 ID で残す。actor の一般的な更新結果と、端で移動できない場合の結果、保存前の確定拒否、観測不能をどの shape で返すかは design で決める。
- 新操作のローカル入口と、公開 domain `Edit` の旧 HTTP parser の両方を設計する。専用入口に加え、汎用デコードからの不注意な公開を防ぐ選択肢に新 variant の `skip_deserializing` がある。現在見えている一覧と確定対象を紐付けるときは、既存の未確定結果と現在状態の照会を使える範囲を決める。失効・遅延応答で別の画面や選択を上書きせず、送信済みの結果不明は現況を読む。保存・認証・通信を通過したサーバーの結果と、画面が元の端末に復帰できたかは別の結果として扱う。
- 既存操作と保存 schema を使えるため、共有更新、利用入口、変更範囲の確認と手順の三つが自然な作業単位。別 worktree の正式検証には Web/CLI/TUI の同一状態、保存後の再起動、変更前後の同じ run への入力を含め、状態・保存・所有の変更に独立点検を充てられる。
