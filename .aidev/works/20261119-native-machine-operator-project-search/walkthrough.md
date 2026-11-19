# 接続先ファイル検索のレビューガイド

1. Aの現在の担当ペインで `sodactl work file search --query TERM` を呼ぶ。CLIと実行内ソケットが同じ検索条件を照合し、既存のファイル操作の枠と期限を使う。 [CLI](../../../crates/sodactl/src/project_read.rs) [実行内受付](../../../crates/server/src/runtime/pane_invocation/project_read.rs)
2. Bが元のActor、依頼、引受、run、物理PJを照合する。検索要求と結果をすべての検索条件に結び付け、返却時に現在の認証とPJを照合する。 [Bの受付](../../../crates/server/src/runtime/tasks/operator/machine/project_read.rs) [Bのコーデック](../../../crates/tasks/src/machine_operator/project_search.rs)
3. 走査と本文は同じ固定ルートFDからたどる。子の途中失効で結果を破棄し、その時点で元のルートを再確認する。 [固定FDでの検索](../../../crates/workspace-files/src/fs/search.rs)
4. 実プロセスの試験ではAにも検索語がある状態で、4つのPTYからBの名前と本文だけを取得する。同時枠、停止、切断、プロジェクトの差し替えを含む。 [検証記録](test-result.md)

```mermaid
flowchart LR
  CLI["同梱CLI・現在の担当ペイン"] --> P["A: 実行内ソケット"]
  P --> SSH["既存のシステムOpenSSH"]
  SSH --> B["B: 同じ依頼・引受・run"]
  B --> FD["固定ルートから子FDを保持して検索"]
  FD --> |"検索条件と結果"| B
  B --> |"権限を再確認して返す"| SSH
```

子のFDは、名前一覧・項目の型と実体・本文取得・直下の子を開く間に共有する。ディレクトリを開いておく数は走査の深さで制限する。観測した名前の不一致があると、部分結果を破棄する。
