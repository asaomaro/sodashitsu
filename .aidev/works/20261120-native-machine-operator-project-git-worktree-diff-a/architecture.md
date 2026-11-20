# 構造 — 担当ペインの未コミット差分

```mermaid
flowchart LR
  CLI["sodactl work git diff"] --> Socket["Aのペインソケット"]
  Socket --> Sign["現行runと固定プロジェクト"]
  Sign --> Relay["AのRelayが共有二件枠を管理"]
  Relay --> Link["実SSHチャネルを物理回収するまで枠を保持"]
  Link --> B["Bの端末専用未コミット差分"]
  B --> Result["照会、モード、相対ファイル名に対応する差分"]
```

- Aが元の対象を選び、CLIはステージ済みか未ステージかと、任意の相対ファイル名だけを持つ。
- Aは現行の実行と保持ログインを確認し、Bからの結果まで処理枠と期限を管理する。物理チャネルを回収した後に枠が戻る。
- Bの専用応答で、元の照会の識別子と差分対象が一致することを確認する。Aは既存の型に基づく一件のJSONを返す。
- [受け入れ基準](design.md) [Bの専用経路](../20261120-native-machine-operator-project-git-worktree-diff-b/design.md)
