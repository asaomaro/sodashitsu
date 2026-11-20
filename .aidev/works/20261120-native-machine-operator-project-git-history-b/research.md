# 調査 — 固定プロジェクトのGit履歴

- 通常の履歴は `runtime/git_history/mod.rs::query` がリポジトリの物理FDとプロジェクトの接頭辞を `process::log` に渡す。Git子は既存のプロジェクト枠内で起動し、作業ツリーでなくコミットを読む。通常と専用の両方で使う内側の関数へ切り出せる。 [既存クエリ](../../../crates/server/src/runtime/git_history/mod.rs) [Git子プロセス](../../../crates/server/src/runtime/git_history/process.rs)
- `protocol::git_history::History` は最大150件と打ち切りの有無を持つ。通常の応答と専用経路で、完全なハッシュ、親の同じ幅、重複していないIDと親、制御文字のない件名・装飾を共通にする。Git出力の上限は1 MiB、JSONは3 MiB。保持した応答を復号するときは正規化後の文字列を生出力上限で再制限しない。 [履歴の型](../../../crates/protocol/src/git_history.rs)
- BのGit状態と未コミット差分が共有する `ProjectGit` と固定Repoの保持を利用できる。照会はリポジトリやコミット範囲をパラメーターにする必要がなく、既存のworkspace・依頼・run・引受・照会IDだけで十分。Gitメタデータの照合、論理名と安定ハンドル、現行の認可をこの順に行う。 [Git枠](../../../crates/server/src/runtime/git_history/broker.rs) [公開順序](../../../crates/server/src/runtime/tasks/operator.rs)
- 未コミット差分のOpenSSHの試験と同じリポジトリに、固定プロジェクトだけを変えたコミットと隣だけを変えたコミットを加えれば、同じ結果の照合と範囲の証明を行える。 [実OpenSSHの試験](../../../scripts/smoke_machine_operator_project_git_status.py)
