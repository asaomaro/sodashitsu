# 操作元Aの編集結線の調査メモ

- Rust CLIは `sodactl work file read --edit --path PATH` で、同じ依頼に結び付く本文、version、document_idを取得する案。書き込みは `work file write --path PATH --document-id ID --version HASH < FILE`、結果は `work file status --path PATH --document-id ID`。通常の読み取りと編集用の読み取りの本文予算をそれぞれ維持する。版・票・位置は取得した値を送る。
- 現行実ペインの `ProjectReadLease` と `runtime/pane_invocation/project_read.rs::serve` が実runと開始確定を照合してから読取・一覧・検索を受理する。同じ所有で編集の三操作を追加できる。Node SDKは元の依頼、RustのsodactlはAの実行内ソケットで編集を行う。
- A→Bの `runtime/machines/proxy/operator.rs` はBへのtyped Request/Reply、`Exchange::Operator` と保持ログイン、run fence、`OperatorFailure::Before/Refused/Unconfirmed` を使う。既存の低レベル通信・所有の共通部分にBの3ルートを結線する。書き込みの応答喪失は不明であり、Aの停止前に結果がない場合はBの同じ票を使用する状態照会だけを案内する。自動再送しない。
- 現行pane invocationの拒否語彙に `OutcomeUnknown` と `Conflict` を必要に応じて加える。通常の操作の既存語彙を維持し、保存成功を確定と出すのはBの終結状態を見た場合だけ。
- 編集の512 KiBはJSONを最大6倍にエスケープする。Aの `stdin` は認証前に完全なUTF-8かと512 KiB＋1バイトで先に制限でき、受け付けるUnixソケットのNDJSONは処理種別に限った最大行を利用。A/Bの共通の実処理枠、上限の大きい応答、8秒の既存A deadline、PTY停止との関係を調査する。

## 送信境界と確認結果

- `Relay::run_job` は物理Muxのデータ開始フラグを、send fenceを閉じた後に読む。まだ送信していない異常は `Before`、送信済みの異常は `Unconfirmed` になる。保存では既存の観測器を維持する。操作途中のローカル期限やrun停止で先に観測を打ち切る場合は、未送信を証明できない分だけ不明とする。
- ペインの起動照合には `panes/hub.rs` の `project_invocation` と通常の `current_invocation` に同じ許可リストがある。プロトコルの操作判定を共有し、許可する6操作の漏れや通常ソケットへの分岐を防ぐ。
- 外部結合は既存の `smoke_machine_operator_project_read.py` のシステムOpenSSHとPTYのハーネスを再利用できる。Linux固有のソケットを使用し、元のインストール・プロセスと作業用の設定領域にアクセスしない。

## ローカル通信の注意点

- CLIの保存行を書き始める前に見た認証拒否と、書き始めた後に見たEOF・期限切れ・不正な応答を区別する。後者ではローカルサーバーが書き込みを受け取ったか確認できないため結果を不明とする。Bから正常に得た受付拒否はそのコードを使う。
- ソケットの保存行ではBに送った本文とそのSHA-256を保持し、確定応答の版を確認する。状態照会は本文を持たないので、票・位置・閉じた状態の検証を行う。装飾説明を省き、保存の受付状態と確定した結果をJSONの状態値で表す。
- Aでrun・ログインが止まった場合は元のrunからの結果送信も止める。失効を検知してからも、既に開始したSSH要求の保持枠はRelayがチャネルの退役または物理接続の終了まで持つ。

## 照合した実装

- [ペイン内ソケット](../../../crates/server/src/runtime/pane_invocation.rs)、[固定PJのソケット処理](../../../crates/server/src/runtime/pane_invocation/project_read.rs)、[起動の照合](../../../crates/server/src/runtime/panes/hub.rs)
- [共通Access](../../../crates/server/src/runtime/operator_requests/project_read.rs)、[リレーの上流ルート](../../../crates/server/src/runtime/machines/proxy/operator.rs)、[所有と送信の境界](../../../crates/server/src/runtime/machines/proxy.rs)
- [既存CLI](../../../crates/sodactl/src/project_read.rs)、[操作のヘッダ](../../../crates/protocol/src/pane_invocation.rs)、[Bの編集要求](../../../crates/tasks/src/machine_operator/project_edit.rs)
- [実PTYとOpenSSHの検証](../../../scripts/smoke_machine_operator_project_read.py)
