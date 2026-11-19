# 点検記録 — 追加指示の入力結果

## タスク点検ログ

### T1

CHECK: ok
FINDINGS: 0

固定の結果と4対象の相関、内部runや引受を伏せるDebug、現行のSDKの終端結果を点検した。Rust109件、Node SDK14件、TypeScript型検査とサーバーの静的検査が成功した。

### T2

CHECK: ok
FINDINGS: 0

現在の元アプリ、Actor、引受、run、指示を照合して終端結果を一度保持する。同じアプリから確定か未確定かを取得でき、切断後の履歴照会と新しい報告を区別できる。対象サーバー試験63件が通過した。

### T3

CHECK: ok
FINDINGS: 0

Aの通常ログインと現行Pinで結果用の専用Relayを通す。実OpenSSHの試験用クライアントと両SDKを使い、終端、未確定の切断、結果応答の未読、同じrealmでの再接続による拒否を確認した。

### cross

CHECK: ok
FINDINGS: 0

専用の結果を確定する条件、切断後の確定済みと不明、現在PJと元アプリの照会、A Relayの権限、実SSHで観測した両SDKを横断点検した。

## Round 1

- [should] 物理PJの観測後に長く停止し、その間にディレクトリを置換すると、古い観測で終端の確定または履歴の照会が成功する。最終観測を遅延の後に行い、現在の対象を確定する処理と同じworkerで扱う。根拠は `runtime/tasks/operator/machine.rs:307`、同 `:377`、`operator/prompt.rs:168`。 [conv:-]

### T4の修正点検

CHECK: ok
FINDINGS: 0

待機の後に物理PJを確認し、同じ所有処理から現行アプリとActorを再照合して確定または照会する。最終観測待ちの間の置換を両方で拒否した。旧実装の両負対照と対象9件を確認した。

### cross 再点検

CHECK: ok
FINDINGS: 0

専用通信が確定する内容、台帳を照会する主体、物理PJの最終観測と現在の権限、現行のSDKで返す三種類の状態を横断点検した。観測が終わる前の待機中にPJを置換したとき、確定と照会を返さない。

## Round 2

- [should] 同じworkerにまとめても、物理PJを観測した後に元アプリの権限・Source・台帳のロックを待つ区間が残る。最後の物理照合はそれらの取得後に行う。根拠は `runtime/tasks/operator.rs:724`、`runtime/tasks/targets.rs:69`。 [conv:-]

### T5の修正点検

CHECK: ok
FINDINGS: 0

現行アプリ、Source、台帳を取得した後に名前の照合を行い、物理PJを置換した場合は同じ台帳で失効する。安定ハンドルの取得はロック外。既にcrossを2回記録しており、追加差分の横断確認は最終独立レビューのR3で扱う。
