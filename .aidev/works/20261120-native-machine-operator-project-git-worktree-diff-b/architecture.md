# 構造 — 接続先Bの固定プロジェクトの未コミット差分

```mermaid
flowchart LR
  Input["端末Actorの専用要求"] --> Grant["現行の元依頼と固定PJ"]
  Grant --> Jobs["Gitとプロジェクトの既存処理枠"]
  Jobs --> Repo["固定FDと物理Gitリポジトリ"]
  Repo --> Diff["隔離した通常の未コミット差分"]
  Diff --> Verify["Gitメタデータ・固定PJ・現行の認可"]
  Verify --> Reply["相関が一致する差分応答"]
```

- Bの公開HTTPと汎用のブリッジからは専用経路に入れない。通常Gitと専用の処理は、認証入口が異なり、リポジトリの物理探索、Git子の実行・回収、差分の正規化を共有する。
- 未追跡の本文を読む場合はGit探索に使用した固定のプロジェクトを維持する。Gitと同じ枠を子が終わるまで保持する。
- 応答を公開する直前には、Gitメタデータに続いて固定PJの論理名と安定ハンドルを照合する。状態取得と同じ期限と認可を適用する。
- [受け入れ基準](design.md) [固定プロジェクトのGit状態](../20261119-native-machine-operator-project-git-status-b/design.md)
