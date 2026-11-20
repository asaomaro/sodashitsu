# 構造 — 接続先の担当用コマンドの受付・照会・停止

```mermaid
flowchart LR
    SSH["実OpenSSHのOperatorRequests端末Actor"] --> Route["開始・照会・停止POST"]
    Route --> Access["同じ元依頼・run・claim・固定PJを確認"]
    Access --> Index["依頼ごとのIDと入力ハッシュを照会"]
    Index -->|"既存IDの照会・開始再送"| Reply["現行scopeの相関応答"]
    Index -->|"既存IDの停止"| Stop["所有者に停止を伝える"]
    Stop --> Reply
    Index -->|"受付前の新規開始"| Reserve["同じ受付区間で専用2枠のうち1枠を確保し、IDを登録"]
    Reserve --> Reply
    Reserve --> Gate["子の起動直前に同じ依頼・ActorとIDを再確認"]
    Gate --> Child["固定したBのcwd FDでシェル起動"]
    Child --> Finish["物理回収後に結果を登録"]
    Finish --> Details["全体で上限を持つ結果の詳細"]
    Details --> Reply
    Retire["元依頼・固定PJ・物理回線の失効、サーバー終了"] --> Stop
    Stop -.-> Child
```

既存Task BrokerのRecordsは実行IDを重複させない中心とする。開始の予約と現在状態の取得は同じロック区間で行う。未受付、同じIDへの状態照会、別内容の衝突を区別する。受付後の通信失敗で所有者を破棄しない。物理回線自体の終了と、受付に使った個別HTTP要求が終了することを区別する。結果詳細の件数超過は詳細だけを削除し、元依頼のIDとハッシュは保持する。

稼働中の各実行は停止用の参照と結果待ちを分ける。元レコードが失効したら保持済み出力・状態を退役させ、その時点で停止する。回収までは実行専用枠とサーバ終了時にjoinする所有参照を保持する。画像・音声や拡張機能の実行基盤を使わない。

通常のファイル処理は実行専用枠に依存しない。状況照会と受付前照合は既存の短時間PJ検証で、実シェルと長い期限は実行基盤が扱う。実行中の認可失効は長い期限に任せず、既存の状態変化または有界な監視で検出する。

責務の入口は `crates/tasks/src/machine_operator` の専用文書、`runtime/bridge/dispatch/operator.rs` の専用端末ルート、`runtime/tasks/operator/machine` の依頼と状態、`runtime/project_exec` の実プロセス。Aの依頼・保持ログインとCLIは別の作業で結線する。
