# レビューガイド — 操作元の担当起動

通常ログイン済みの画面から操作IDと現在の遠隔接続を渡すと、操作元は依頼を一度だけ引き受けてPTYを起動する。公開の受付で実行できるプログラムや作業ディレクトリを選ぶ欄は持たない。

```mermaid
sequenceDiagram
  participant View as 操作元の画面
  participant A as 操作元サーバー
  participant B as SSH先のサーバー
  participant Hub as 操作元のペイン管理
  View->>A: 選択した依頼を承認
  A-->>View: 操作IDと受付状態
  A->>B: 固定した接続で一度だけ引受
  B-->>A: 保持済みの指示と引受値
  A->>Hub: 専用ワークスペースを保存
  A->>B: 引受値と現在の対象を照合
  A->>Hub: 固定CLIで起動し、現在のペインに取り付け
  View->>A: 同じ画面から操作IDを照会
  A-->>View: 状態と起動先
```

- 操作IDは画面と選択に結び付く。Bから引受の応答を得られない場合は結果不明を保持し、同じ依頼を別操作IDで送らない。[受付と照会](../../../crates/tasks/src/machine_launch/ledger.rs)
- 作業先は操作元の状態領域にある。物理ディレクトリを照合し、固定したCLIに本文を単一の引数として渡す。確定前にBとAの両方を再確認する。[ジョブと物理作業先](../../../crates/server/src/runtime/operator_requests/machine.rs)
- 構成の保存、実PTYの開始、起動済みプロセスの取り付けと回収を既存のローカル経路と共有する。永続化するペインは通常シェルの構成を持つ。[実PTYの所有](../../../crates/server/src/runtime/panes/operator_jobs.rs)
- 配布検証では実OpenSSHの両SDKから起動し、再起動後の通常シェルまで実際に開いた。既存のVueが新しい機能の広告を受理することも確認対象にした。[検証記録](test-result.md)
