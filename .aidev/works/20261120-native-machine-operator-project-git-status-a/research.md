# 調査メモ — 操作元のGit状態の結線

- Bの専用 `project_git_status` は既存の元認証とファイル操作の固定PJを共有する。WebのGit処理から、正規化した状態と相対パスを再利用している。
- Aは `runtime/pane_invocation/project_read.rs` の受付と実run認証、`runtime/operator_requests/project_read.rs::Access` の保持ログインと同時2枠、`runtime/machines/proxy/operator.rs` のprivate送信から組み立てられる。
- CLIは `sodactl/src/project_read.rs` に既存のペイン内ソケット通信と JSON の結果がある。状態操作にはローカルの追加行として `{"version":1}` を使え、A側の認証は既存のヘッダに残す。Bへの相関IDはAが割り当てる。
- Bの型付き変更状態 `workspace-files::git_worktree::Changes` が、3 MiBの既存Git上限の中で変化を返す。固定のB専用経路とローカルNDJSONの上限を使い、Bの元の識別子はCLIの検索入力にしない。
- 既存の実OpenSSH/PTYの検証を共用し、A/B双方のGitリポジトリ、異なるGit状態、停止中、Bの元PJ外、枠満杯を検証する。

## 試験の組み立て

既存の `smoke_machine_operator_project_read.py` にセットアップを共有する。Bの固定PJをテスト用Gitリポジトリのサブディレクトリに置き、既存の作業ファイルを初期コミットに含める。Bの同一プロジェクトの変更と隣の変更に異なる名前を用意する。Aの実PTYの作業場所にも別のGit状態を作る。Bの変更だけを返すことを4つの担当で検証し、既存の本文・一覧・検索・編集の結果も維持する。通常ペイン、同時枠、元Bアプリの閉鎖、Aの停止と回線停止を使う。

## 確認した実装

- [ソケットの追加行と実行](../../../crates/server/src/runtime/pane_invocation/project_read.rs)
- [Aの固定作業先と処理枠](../../../crates/server/src/runtime/operator_requests/project_read.rs)
- [SSH送信と物理チャネル](../../../crates/server/src/runtime/machines/proxy/operator.rs)
- [Bの専用要求・相関](../../../crates/tasks/src/machine_operator/project_git_status.rs)
- [通常Gitと共通の変更状態](../../../crates/workspace-files/src/git_worktree.rs)
- [実OpenSSH・SDK・PTYの既存試験](../../../scripts/smoke_machine_operator_project_read.py)
