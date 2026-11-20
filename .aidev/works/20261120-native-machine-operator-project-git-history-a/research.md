# 調査 — 担当ペインから接続先のGit履歴を確認する

- AのGit状態の経路に、引数なしの要求、担当起動の確定待ち、実行と保持ログインの認証、操作前後の照合、二件枠と物理回収がある。履歴の要求も固定形なので同じ境界を使える。 [AのGit状態](../20261120-native-machine-operator-project-git-status-a/design.md)
- Bの履歴は通常Gitと同じ履歴モデルを使い、固定PJがリポジトリの一部ならパスの範囲を制限する。Aは照会ごとにBの応答を相関し、コミットのID・親・件名・装飾と、打ち切りの有無を維持する。 [履歴のモデル](../../../crates/protocol/src/git_history.rs)
- 対象はLinuxの同梱CLI。既存のGit状態と同じグループの `sodactl work git history` として追加できる。フィルターや任意リビジョンを受け付けると現在の認可の範囲が変わる。
- 実OpenSSHのA/B試験には両SDKで起動した4つの実PTYがある。Bに固定PJに関係するコミットと範囲外だけのコミット、Aにも異なる履歴を置き、カレントディレクトリを変えた同じ実行の結果を比較できる。 [実結合試験](../../../scripts/smoke_machine_operator_project_read.py)
