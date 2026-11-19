# 構造 — 固定プロジェクトのGit状態

```mermaid
flowchart LR
  SSH["端末Actorの専用要求"] --> Wire["型付きGit状態文書"]
  Wire --> Scope["Bの元依頼と固定PJの認可"]
  Scope --> Pin["固定したルートFDとoperator I/O枠"]
  Normal["通常のGit状態要求"] --> Git["既存のGit枠と状態取得"]
  Pin --> Git
  Git --> Child["物理リポジトリと隔離したgit status"]
  Child --> View["正規化した変更状態"]
  View --> Scope
  Scope --> Wire
```

- 端末Actorの専用経路と通常のGitは、それぞれの受付で資格を検証する。Gitの物理ルート探索、状態の取得、変更結果の値は同じ実装を利用する。
- Bは元依頼と固定PJを現行で照合する。最終の照合に時間を残して固定PJのI/Oを開始し、物理実行時に期待されたプロジェクト識別と同じディレクトリ記述子を探索へ渡す。
- Git子の回収まで、元依頼の処理枠と既存のGit状態の枠を物理ワーカーが保持する。受付側の切断・観測期限後も所有が残り、同じ照会で任意のコマンドを起動する余地を持たない。
- 得た状態を有限で正規化し、Bの元依頼と物理作業先を公開時に再照合した後に、同じ識別子の文書として返す。
- [操作の仕様と受け入れ基準](design.md) [Gitの既存所有](../../../crates/server/src/runtime/git_history/broker.rs) [固定作業先の公開](../../../crates/server/src/runtime/tasks/operator/machine/project_read.rs)
