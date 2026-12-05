# T3 サイドバー編成の接続

採用 `Sidebar.vue` の `dropBefore` と `ActionDispatcher` のグループ操作を、そのまま使える範囲で現行 Rust に結ぶ。`workspace-organization` の既存操作は現在も Web と TUI が利用する。新操作も同じ HTTP 入口と保存経路を使う。

## 現行の不足と追加する要求

|操作|現行と接続方針|
|---|---|
|項目からグループを作る|`CreateGroup {group_id,label}` は空のグループを作成する。`create_group_for_item {group_id,label,workspace_id,expected_projection}` を追加し、選んだ項目の全員を新グループへ1回の保存で移す。普通の workspace は1件、worktree の子を選んだ場合は代表 checkout の項目全体。同じ項目の一部だけが移った状態を公開しない。空グループ作成は既存操作を使う。|
|項目を別のグループへ入れる・外す|`SetMembership` は workspace 1件だけ。採用の `group.add_member/remove_member` には `set_item_membership {workspace_id,destination,expected_projection}` を使い、項目全体を行き先の末尾へ移す。`destination` は既存の `{group_id,expected_label}` または `null`。既存TUIからの単独操作は維持する。|
|並べ替える|現在の `MoveWorkspace` / `MoveGroup` は隣接交換で、候補では `item.move` と「グループなし」移動を実行できない。`move_item_before {item,before,expected_projection}` を追加する。`item` と `before` は `workspace`（UUIDで項目を指す）、`group`（UUID）、`ungrouped` のタグ付き型。`before:null` は同じ入れ物の末尾。`item.move_by` も同じ順から移動先を決め、端では送信しない。移動先の前に既にいる場合は `unchanged`、自分の前や異なる入れ物への要求は拒否する。|

`Request` と `Reply` の既存コードを再利用する。新操作の成功も op と対象を照合する。「グループなし」には実体IDがないため `move_item_before` の該当応答にだけ `target_id:null` を認める。新規グループ ID は現行と同じ RFC 4122 v4 UUID。名前順・同じ入れ物・自己ドロップの表示と判定は採用 Vue に任せ、Rust 側でも入れ物と実際の対象を照合する。所属変更は前行指定のD&Dから分離する。

## 項目と並びの正本

- `Workspace.group_id`、`Snapshot.workspaces` の区画内順、`Snapshot.groups` の順を使う。最上位の「グループなし」の位置だけ、`SessionDocument` の現行公開・保存文書へ任意の `ungrouped_before_group_id` を追加する。省略時は末尾。グループ作成は「グループなし」の直前、削除は該当見出しだけを詰める。最上位を並べ替えたら、計算結果をグループ順とこの位置へ戻す。既存 `MoveGroup` がグループ2件を交換しても「グループなし」の位置は維持する。参照先が実在することを検証し、全状態を再構築する既存の作成・削除・アプリ・タスク編集でも位置を保持する。既存の同じ native 文書を読んだときは元の末尾表示になる。
- worktree の所属は `panes/hub.rs::worktree_targets` と `panes/graph_worktrees.rs::Worktrees` の実Git観測・代表順位を使う。グラフの配置を保存する `graph_arrangement_get` を Sidebar から呼ばない。既存 GET の可用性応答を維持し、読み取り専用の `/api/v1/workspace-organization/items` から、UUIDと不透明な repo/worktree キー、代表・本体の事実、項目順を返す。採用 Vue が使う branch や Git の状態は観測できた値を渡す。並べ替えのために branch や同期状態を作らない。重複 checkout の非代表は単独項目。worktree 項目の中の順は維持する。
- `expected_projection` は、読み取り時の最上位・入れ物ごとの順、項目種別と UUID、観測した worktree のメンバーとその所属から Rust が作る SHA-256 の値。ブラウザは受け取った値を返す。保存件数やWS更新のための新台帳は設けない。pane 描画やフォーカスの更新は証拠に含めない。新操作を直列ワーカーで受けた後、既存の有界 Git 観測を使って同じ証拠を照合する。日常のGit変化で未知になったメンバーを単独と決め打ちして編集しない。観測・証拠が失効したら `target_changed` として現在の項目を読み直す。`state_changed` と項目取得の到着が前後した場合は、現行接続の所属・並びと照合できた投影を使う。
- 既存 state で代表 worktree のメンバーの所属が分かれていた場合は、採用の `workspaceGrouping::placeItems` と同じく最上位順で最初に出現する区画へ項目を投影する。作成・所属操作で項目を指定したときは全メンバーを一度に移し、D&Dでは所属を維持して、同じ表示区画内で前後だけを変える。区画と項目の前後の計算はクライアントの stale な配列を保存する方法で代用しない。

## 実装の入口と検証

- 型と正規化は `crates/protocol/src/workspace_organization.rs`、`crates/domain/src/workspace_organization.rs`。最上位の位置は `crates/domain/src/lib.rs` の `SessionDocument` と現行再構築箇所。状態公開と読み取りは `runtime/panes/workspace_organization.rs`、`runtime/http/workspace_organization.rs`、通常の `state_changed` を使う。Web は `web/src/{protocol,workspace-organization,client}.ts` と `web/candidate/{native-projection,native-connection}.ts` を入口にする。既存採用画面に追加の管理UIは設けない。
- 検証済みの対象を1つの `Edit::WorkspaceOrganization` の変更にして `State::plan_edit` と `publish` へ渡す。`StateFiles::save_domain` の期待文書照合と置換で保存し、一度の `state_changed` で確定表示する。既知の無変更・保存拒否・結果不明は既存の分類を使う。応答待ちが終わっても受理済み保存はワーカーが保持する。再接続後は状態を読み、操作を自動で再送しない。画面を離れた後の確定で現在のフォーカスを移さない。
- `crates/domain/tests/operations.rs` の編成試験で、通常・worktree のグループ作成、元所属が変わった場合の競合、子からの項目全体移動、空グループ・「グループなし」の前後と末尾、同じ順での無変更と異区画拒否を検証する。対象外 workspace と pane の ID・PTY・フォーカスを維持し、再起動で並びを復元する。現行の HTTP 認証・応答喪失・保存CAS試験（`runtime/bridge/local_tui/tests/workspace_management.rs`）を拡張し、採用 Sidebar の操作・取消と実ブラウザの送信数、成功後の順を確認する。Git worktree の一覧・作成・解除のAPIは編成の保存契約とは別に確認する。
