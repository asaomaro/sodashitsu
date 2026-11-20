# 構造 — 固定プロジェクトのGit履歴

```mermaid
flowchart LR
    Req["端末Actorの固定要求"] --> Auth["元依頼と固定プロジェクトの認証"]
    Auth --> Jobs["Gitと固定プロジェクトの共有枠"]
    Jobs --> Pinned["物理FDと固定プロジェクトの相対位置"]
    Pinned --> Found{"リポジトリを発見"}
    Found -->|あり| Log["既存のGit履歴と正規化"]
    Found -->|なし| Absent["リポジトリなし"]
    Log --> Verify["Gitメタデータまたは不存在、論理名、現行資格の照合"]
    Absent --> Verify
    Verify --> Result["照会IDと結び付く履歴"]
```

- Bの専用経路は元依頼と端末Actorを認証して、固定プロジェクトのルートを保持する。指定できる入力は照会の相関識別子と引受の値。
- Gitと固定プロジェクトの枠は実子の物理回収まで保持する。通常Gitと同じ履歴処理を使い、別の経路として認可する。
- Gitメタデータの実体または不存在と、固定プロジェクトを応答公開前に照合する。固定プロジェクトの差し替えを観測すると元依頼を失効させる。復元しても同じ資格は戻らない。 [既存の公開検証](../20261120-native-machine-operator-project-git-worktree-diff-b/design.md)
