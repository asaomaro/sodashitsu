# 構造設計 — ペイン内のローカル CLI 接続

## モジュールと依存

```mermaid
flowchart LR
    SOP[sodactl pane status --current] --> Unix[ローカル Unix endpoint]
    Unix --> Peer[カーネルが返す UID の照合]
    Peer --> Hub[既存 Hub の有界行列]
    Hub --> Slot[現行の pane / run / PTY / 認証材]
    Hub --> Result[当該 run の読み取り結果]
    Result --> Unix --> SOP
```

- `crates/protocol/src/pane_invocation.rs` に厳密な要求・結果・固定エラー・既知の環境変数名を置く。OS へのアクセスや認証判定を含めない。既存の `json::parse` に低い上限を渡し、正規 UUID と 64 桁の小文字 hex だけを受ける。行は最初の改行までを有限バッファに読み、接続1件につき認める操作は1件。次の行は処理しない。成功に資格は含めず、資格を保持する値は Debug を実装しない。
- `crates/server/src/runtime/pane_invocation` は Linux abstract socket の bind と起動名、同じ OS UID の検証、1024 bytes と2秒の入出力、16枠と実接続タスクの終了を所有する。同じUIDを実ソケットから確認し、厳密に入力を読んだハンドラーだけが非公開のコンストラクターで照合済みの要求を作る。Hub の入場はこの型と絶対期限を必須とし、HTTP や拡張コードは照合済み要求を作れない。外部HTTP ルーターや SSH ブリッジの actor や汎用 `Operation` へ接続しない。
- `runtime/panes` に目標 pane/run と認証材に限定した Hub の仕事を追加する。現在の slot で起動中・停止保留前の所有者を照合し、他の pane への走査は行わない。複数の起動経路では、一つの関数から新規 run の資格発行と spawn 環境を組み立て、成功したときだけ run と slot へ結び付ける。消滅した run は再利用しない。期限・接続終了は待ち手を停止する。受理した仕事は Hub が保持し、応答の受信側が閉じた、絶対期限超過、またはサービス停止のいずれかなら slot を照会せず終結する。停止で処理しない残件は受信側の破棄まで Hub が所有し、Hub と待受けの両方を join する。
- `crates/sodactl/src/pane_invocation.rs` は `pane status --current` を既存の machine/HTTP dispatch と分ける。正規のアドレス、ローカル UID、実行ごとの環境、応答の ID、絶対期限を照合し、成功は JSON を標準出力へ書く。秘密や入力本文を診断に使わない。Linux 以外では該当入口の非対応だけ返す。

## ライフサイクル

初期化中は bind した listener の所有をローカルに保持し、その起動名だけを Hub の初期値に渡す。必要な他サービスの初期化に成功してから、listener を受付タスクに移して既存 transport の join に接続する。初期化途中のエラーでは未稼働の listener を drop する。公開用のファイルは作らない。

通常終了と障害時は既存 Clients の停止通知で受付を閉じ、task を join する。同時に Hub が保有する期限付き照会・PTY の終了を既存の停止手順で観測する。受け口だけの失敗が他のサービスの cleanup を短絡しないよう各終了結果を保持し、全体が揃ってから成功を返す。

## 作業単位

共通 DTO、サーバーと PTY の起動・停止、CLI と全結合の順に作る。新規の起動・状態保存機能には広げず、親分割は作らない。認証・状態・IOを変更するタスクは独立点検し、ドキュメントは全体の点検に含める。

接続の枠と投入済み Hub 照会の枠はそれぞれ16件。後者は応答への関心を失った処理にも Hub が回収するまで残り、共有行列32件の全枠をローカル接続が占めない。PTY 所有者が自身の制御受付を閉じた時点で、新規の照会も失効する。通信中は送信側を開き、応答の終端はサーバーの切断で確認する。
