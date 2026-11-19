# レビューガイド — 操作元で起動した担当による接続先ファイルの閲覧

Aで起動した担当が `sodactl work file read --path` を実行すると、引き受けた依頼元Bのプロジェクトから最大64 KiBのUTF-8を返す。

```mermaid
sequenceDiagram
    participant C as 操作元Aの担当とCLI
    participant A as 操作元AのRustサーバー
    participant B as 接続先BのRustサーバー
    C->>A: 予約されたpane、run、capabilityを照合
    Note over A,B: 同じrunの取り付けとBの起動確定を待つ
    A-->>C: AとBで現行の登録への受付
    C->>A: プロジェクト相対位置
    A->>B: 同じ物理接続で専用Operator要求
    B->>B: 元の依頼・元アプリと物理PJを照合して同じFDから読む
    B-->>A: 読取りIDと本文
    A->>A: 元のログイン・接続・実行を再照合
    A-->>C: 要求した相対位置と本文
```

- Aの現在の資格は、起動を確定した結果とBの応答から登録する。操作用画面の接続が閉じても、元の通常ログイン、回線、runが有効な期間は使える。 [Aの登録](../../../crates/server/src/runtime/operator_requests/project_read.rs) [Aの確定通知](../../../crates/server/src/runtime/operator_requests/machine.rs)
- Bの元PJは安定ハンドルと同じFDを使って確認する。ファイルを読んだ後も元の依頼・アプリ・物理実体を再確認する。 [Bの処理](../../../crates/server/src/runtime/tasks/operator/machine/project_read.rs) [ファイルI/O](../../../crates/workspace-files/src/fs.rs)
- ローカルの受付から本文の送信までは最大8秒。同時枠は2件。呼び出しを取り消しても、RelayはSSHチャネルを回収するまで元の枠を保持する。runの終了と物理の書き込みは同じゲートで順序付ける。PTY所有者は自然終了でも、制御チャネルを閉じる前にゲートを閉じる。 [ソケット](../../../crates/server/src/runtime/pane_invocation/project_read.rs) [Relay](../../../crates/server/src/runtime/machines/proxy.rs)
- 実OpenSSHの試験はAとBに同名の別内容を置く。Bの両SDKからの起動、64 KiBの本文、Aの停止、Bの拡張停止、元の物理PJの置換、物理回線の停止を検証する。 [検証記録](test-result.md)
