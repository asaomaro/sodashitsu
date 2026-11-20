# 調査 — 操作元の未コミット差分の結線

## 調査の問い

- どのCLIとペインの入口が、既存の担当認証と固定プロジェクトを持つか。
- Bの差分の入力、結果、期限をどこまで再利用できるか。
- 既存の実A/Bテストにステージ、未ステージ、未追跡を追加できるか。

## 判明した事実

- Aのローカルソケットには、担当の実run・capabilityの照合と、Git状態用の閉じたヘッダ・一行の応答がある。`work git status` はCLIの既存の成功・失敗と一件のJSONを使用する。 [ペインヘッダ](../../../crates/protocol/src/pane_invocation.rs) [既存CLI](../../../crates/sodactl/src/project_read.rs)
- `Access::observe` は同じ元のログイン、現行run、期限と二件枠を読み取り用通信で共有する。SSHのジョブは、開設が不明の場合も物理回収まで枠を保持する。 [AのAccess](../../../crates/server/src/runtime/operator_requests/project_read.rs) [SSHのRelay](../../../crates/server/src/runtime/machines/proxy.rs) [Git状態のA側受入](../20261120-native-machine-operator-project-git-status-a/test-result.md)
- Bの未コミット差分はモードと任意の相対位置を照会に含める。Bの専用応答は元の照会と完全に照合できる。共有の `WorktreeDiff` は空、未追跡、リポジトリなしと正規化済み結果を区別する。 [Bの専用文書](../../../crates/tasks/src/machine_operator/project_git_worktree_diff.rs) [共通差分値](../../../crates/workspace-files/src/git_worktree.rs)
- 既存の実OpenSSH試験は、AとBの実Git、ステージ済み・未ステージ・未追跡のBの状態、固定PJ外の別のファイル、RustとNode.jsの四つの実PTYを持つ。操作元に異なる差分を置く検証を追加できる。 [実A/Bの試験](../../../scripts/smoke_machine_operator_project_read.py)

## 実装アンカー

- Aのヘッダとハンドラは `pane_invocation.rs` と `pane_invocation/project_read.rs`。
- 固定先からSSHへ送る入口は `Access::observe` と `Relay::operator_project_git_status`。Bの別の専用URLと型を使う。
- 同じ `sodactl work` の引数解析とLinuxのソケット交換に、差分用の一件のコマンドを加える。
