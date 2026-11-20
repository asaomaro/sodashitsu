# 固定作業先の読み取り専用 Git 状態

- 次の対象を B 側の状態取得から分ける。既存のサーバーのGit機能を使い、一般的なgitコマンド、コミット、ステージ、ネットワークや任意引数を許可しない。Aの実ペイン・CLIへの結線、差分と履歴は個別に進める。
- ワークツリーの状態は `runtime/git_history/worktree.rs::status` が `git status --porcelain=v1 -z` の限られた引数で取得し、`workspace-files::git_worktree::Changes` に正規化する。Gitの実行は `runtime/git_history/process` の既存のプロセス制限、設定、実行ファイル検出、出力上限、終了の所有に従う。
- `runtime/git_history/repository.rs::Repository::find` は現在、自身でルートを開く。Bの元依頼の固定実体を使うなら、同じ保持FDを渡す入口を追加して探索と各検査を共有する。読み取り前の固定プロジェクト照合と終了後の元依頼の再照合を独立に行い、普通のinspection authorityへの引き上げを避ける。
- B側の受け付けで現行のActor、引受、run、元アプリ、物理プロジェクトを既存のProjectAccessで確認する。固定ルート下に違うGit実体を差し込んだ場合と、実Gitの途中に元PJや元資格を失った場合を検証する。実Gitの回収までは既存操作枠またはそれと整合する専用枠を保持する。
- 既存の通常HTTPのGit入口は現行セッションとProject Inspection bindingを必要とし、端末Actorの汎用HTTPから拒否する。この条件を保存し、専用Bの型付き入口に限定する。

## 照合した実装

- [Git状態の取得](../../../crates/server/src/runtime/git_history/worktree.rs) [物理リポジトリの探索](../../../crates/server/src/runtime/git_history/repository.rs) [Git枠と所有](../../../crates/server/src/runtime/git_history/broker.rs)
- [子プロセスの引数とバイト上限](../../../crates/server/src/runtime/git_history/process.rs) [Git子の隔離](../../../crates/server/src/runtime/git_history/process/confinement.rs) [Git結果のパスと状態](../../../crates/workspace-files/src/git_worktree.rs)
- [固定作業先の認可](../../../crates/server/src/runtime/tasks/operator/machine/project_read.rs) [専用チャネルの入口](../../../crates/server/src/runtime/bridge/dispatch/operator.rs) [通常Gitの受け入れ](../20261118-native-workspace-git-working-tree/test-result.md)

既存Gitの通常入口は現行ログインとinspection bindingを通す。内部のリポジトリ探索と状態の処理だけを固定役割で再利用し、既存入口の認可を変更しない。Git枠は既存の2件、Bのoperator I/O枠も既存の2件。枠は待たずに取得する。Git枠が満杯の場合はbusyを返し、operator I/Oの枠は既存の受付結果に従う。旧サーバーの通信の変換やGitの互換分岐は不要。
