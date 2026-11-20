# 調査 — 担当ペインから接続先で非対話コマンドを実行する

## 実装アンカー

- 操作元の担当スコープは元依頼・Bの起動run・認証済みSSHの固定先・Aの現行ペインと保持ログインを持つ。既存のファイル編集では最初と応答後に現行性を照合し、同じ送信ゲートと物理チャネル保持枠を使う。 [Aの担当スコープ](../../../crates/server/src/runtime/operator_requests/project_read.rs)
- Bへ一件ずつ送信する物理中継は、受付を送信前の拒否と応答不明に分け、開設中と送信中の終了でも物理チャネルの回収まで枠を所有する。開始と停止はBの状態を変え、照会は結果を観測する。 [既存編集の中継](../../../crates/server/src/runtime/machines/proxy/operator.rs)
- Aのペイン専用受け口は有界の1行文書を読み、認証済みペインの現行runで返却する。ファイル・GitのCLIが、専用のローカル接続と結果一件の前例を持つ。 [受け付けと送信](../../../crates/server/src/runtime/pane_invocation/project_read.rs) [既存のCLI](../../../crates/sodactl/src/project_read.rs)
- B側は同じ実行IDの開始・照会・停止、最大300秒、二つの実行枠、応答上限800 KiB、標準出力とエラー各64 KiBを持つ。Bの一般HTTPエラーは公開直前の権限失効でも出るため、状態を変える命令を送信してからの一般エラーは結果不明を含む。 [Bの文書型](../../../crates/tasks/src/machine_operator/project_exec.rs) [Bの専用受け口](../../../crates/server/src/runtime/bridge/dispatch/operator.rs)
- 同梱CLIにはTokioのsignal・時間・ローカル接続がある。ペイン内接続とコマンド期限を切り離し、短い照会で長い実行を観測できる。 [同梱CLIの依存](../../../crates/sodactl/Cargo.toml)

## 実装時の注意

- 一件の開始で使うIDを操作前に決め、送信結果が分からない場合の照会に使える形で返す。既定の作業位置はBの固定PJの根 `""` とする。AのCWDは受け付けた相対作業位置に影響しない。
- 一件ごとにAとBで資格とIDを照合する。`ctrl_c` で停止を依頼し、通信結果が確定しないときは同じIDを返す。短時間の確認と物理回収の枠は各回の照会が終了するたびに返す。
- 最大の両ストリームが1行JSONに収まることを、制御文字の実出力で確認する。失効を確認した応答は正常結果として公開しない。
