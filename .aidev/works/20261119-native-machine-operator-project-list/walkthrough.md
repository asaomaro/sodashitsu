# レビューガイド — 接続先の固定プロジェクトのディレクトリ一覧

操作元Aの担当が `sodactl work file list` を実行すると、元の依頼先BのPJのルートを一覧する。 `--path` でサブディレクトリを選べる。

```mermaid
sequenceDiagram
    participant C as 担当のCLI
    participant A as 操作元A
    participant B as 接続先B
    C->>A: 現在のrunと以降の一覧要求
    A->>B: 同じ元のPinと実行で専用の一覧
    B->>B: 元の物理PJの同じFDから列挙
    B-->>A: 位置と相関のある一覧
    A-->>C: 現行runに検証済みJSON一件
```

- 現在のrun・実行内capability・元の通常ログインと物理回線、8秒、2件の処理枠、SSHの回収を既存の本文読み取りと共有する。 [受付と枠](../../../crates/server/src/runtime/operator_requests/project_read.rs)
- Bは元Actorと元アプリ、引受、run、保存した実体を確認し、固定したFDから既存の規則で一覧する。サブディレクトリの位置の失効を観測した時点で一覧全体を止め、元のPJを照合する。 [Bの処理](../../../crates/server/src/runtime/tasks/operator/machine/project_read.rs) [ファイルI/O](../../../crates/workspace-files/src/fs.rs)
- 出力は既存の一覧の型で、順序と種類、部分応答、相対位置を照合する。2000項目と名前の合計128 KiBをエスケープした場合にも応答の上限に収まる。 [専用通信](../../../crates/tasks/src/machine_operator/project_list.rs) [ローカル応答](../../../crates/workspace-files/src/pane_listing.rs)
- 実OpenSSH・同梱CLIとA/Bを使用し、両SDKから起動した4ペインで8件の一覧を確認した。本文と一覧に2枠を使用した時の3件目、Aにある別のファイル、終了や置換による失効を検証した。 [検証記録](test-result.md)
