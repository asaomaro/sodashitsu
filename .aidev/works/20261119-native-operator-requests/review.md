# レビュー記録 — 操作元への起動依頼

## 上流文書の点検

requirements、design、architecture、tasksの独立点検で指摘は0件だった。

## タスク点検ログ

### T1 R1

CHECK: ok
FINDINGS: 0

各操作の厳密な欄、秘密の型と出力、完全なID、一回限りの引受、一覧の上限を確認した。

### T2 R1

CHECK: ok
FINDINGS: 0

通常ログインの発行元、現在のrunと物理PJ、設定世代、claimの直列化と接続による照合、期限とI/O枠を確認した。

### T3 R1

CHECK: ok
FINDINGS: 0

通常HTTPの前処理、本文の上限、同じ通常ログインのWS、bridgeへの非公開、停止と台帳の終了順を点検した。実WSの競合と切断後の資格を実HTTPから確認した。

### T4 R1

CHECK: ok
FINDINGS: 0

配布用起動入口、実PTYと別Cookieの二つのWebSocket、通常のPJ設定と停止、ローカルの依頼と実ブリッジの拒否、利用手順を確認した。
