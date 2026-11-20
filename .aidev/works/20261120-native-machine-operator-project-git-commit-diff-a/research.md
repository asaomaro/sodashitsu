# 調査 — 担当ペインから接続先のコミット差分を確認する

- Aの未コミット差分は、既存の認証ヘッダと別の一行要求で選択を受け取り、保持ログインと共有枠を使う。Bの元の照会に加えて選択を完全一致で確認する。コミット差分でも同じ境界が使える。 [Aの未コミット差分](../20261120-native-machine-operator-project-git-worktree-diff-a/design.md)
- Bのコミット差分は、現行の固定範囲にある最大150件の履歴に載った完全IDだけを、記録された第一親または空ツリーと比較する。相対ファイルまたは範囲全体の結果は、通常Gitと同じ。対象外・未知は共通の `commit_not_found`。 [Bのコミット差分](../20261120-native-machine-operator-project-git-commit-diff-b/design.md)
- Aの履歴はAとBの4つの元識別子を同じ専用経路で照合する。Aの選択にコミットIDとパスを加え、Bの応答にも同じ完全IDとパスを要求する。Relayが専用チャネルの物理回収まで同じ二件枠を保持する。 [AのGit履歴](../20261120-native-machine-operator-project-git-history-a/design.md)
- 実OpenSSHの既存fixtureは両SDKの元依頼と4つの実PTYを持つ。Bの通常差分を比較元にできる。Bの最新の対象内コミットに隣接変更も入れ、通常の取得でBの隣接変更が除外されることと、隣接のみのコミットやAだけのIDが `commit_not_found` になることを同じ試験で観測できる。 [実結合](../../../scripts/smoke_machine_operator_project_read.py)
