# 構造 — 担当ペインのGit状態取得

```mermaid
flowchart LR
  CLI["sodactl work git status"] --> Unix["Aのペイン内ソケット"]
  Unix --> Access["現行runと固定作業先の2枠"]
  Access --> Relay["保持ログインと実SSHチャネル"]
  Relay --> B["Bの端末専用Git状態"]
  B --> DTO["固定PJのGit変更状態"]
  DTO --> Relay
```

- CLIとAのサーバーは、同じ追加行とGit応答型を使用する。CLIから元の資格、実行ファイル、引数、ディレクトリは受け取らない。
- ソケットで現行runを確認し、Aの固定作業先のAccessがBを照会する。Aが照会IDを割り当て、RelayでBの応答を認証・相関する。
- 実SSHチャネルまで同時処理枠を保持する。期限や切断後も実チャネルが回収されるまで処理が所有される。
- Bの固定プロジェクトの状態を閉じたJSONで返す。通常のローカルGit入口の認証と既存のファイル操作は、既存の経路を使う。
- [受け入れ基準](design.md) [BのGit状態](../20261119-native-machine-operator-project-git-status-b/design.md)
