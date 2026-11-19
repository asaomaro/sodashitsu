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

### cross R1

CHECK: ok
FINDINGS: 0

作成元の設定・物理PJ・runを、通常ログインと実WSの引受、結果報告の一回性、返す情報と上限、停止と実起動まで横断して確認した。

## 最終独立レビュー R1

REVIEW: changes
FINDINGS: 3

- [should] 引受に使った実WebSocketの切断が進行中の物理照合を中断しない。 — 根拠: `runtime/operator_requests.rs` [conv:-]
- [should] 実台帳の101件目、引受済み期限、I/O枠と処理中の取消の観測がない。 — 根拠: `runtime/operator_requests/tests.rs` [conv:-]
- [should] 安定したファイルハンドルを提供するファイルシステムの条件と、非対応の場合の応答が利用手順に無い。 — 根拠: `docs/operator-requests.md` [conv:-]

### T5 R1

CHECK: ok
FINDINGS: 0

同じ実WebSocketに対応するwatchを物理照合に結び付け、2枠の回収と同一台帳の100件・引受期限、Linuxのファイルシステム前提を点検した。

### cross R2

CHECK: ok
FINDINGS: 0

現行の資格と物理PJの検査、繰り返さない引受、実接続が消えたときのworker、停止・期限と公開応答が同じ単位で扱われることを確認した。

## 最終独立レビュー R2

REVIEW: approve
FINDINGS: 0

製品 `cbcceb4` の実WebSocket切断時の終了と枠回収、100件・引受期限・2枠、対象ファイルシステムと応答を確認した。要件5件、隔離配布用のRust736件・実起動2本と負対照の生ログを照合した。
