# 調査 · Linux端末でワークスペースを番号で選ぶ

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `docs/tui.md`「番号による移動」は `prefix → u → 1〜9` をワークスペース選択に割り当てる。`TuiDispatcher.ts::workspaceIndex` は表示順から対象IDを取り、`focusWorkspaceById` はそのアクティブタブに移ってサーバーのフォーカスを更新する。
- `packages/tui/src/model/sidebarTree.ts::currentVisibleWorkspaceIds` と `packages/client-core/src/workspace/workspaceGrouping.ts::visibleWorkspaceIdsInOrder` は描画と操作で同じ順を使う。折りたたんだ明示グループには表示中の作業先だけが残る。Rustの現在形式 `crates/domain/src/model.rs` に `workspaces`、`groups`、`Workspace.group_id`、`Group.collapsed` がある。
- Rustの `crates/tui/src/connection/tab.rs` は同じローカル認証で現在のスナップショットを読み、`view/tab.rs` は切替中の入力遮断と描画、ACK、保存を扱う。確定後の保存には既存の `Edit::FocusPane` を使う。
- 番号を見せた後の変更でも、番号を新しい一覧へ読み替えず、表示したワークスペースのUUIDを確かめる。保存復元で未実行の端末を起こす責務は、状態と起動の順序を持つサーバー側にある。
