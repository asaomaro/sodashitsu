# 追加指示の実入力の調査メモ

- 操作元Aの `crates/server/src/runtime/operator_requests/machine.rs::Pending` は起動要求を扱う間、普通の CallerGrant/ConnectionGrant、現在回線の Pin、Bの対象と引受値を所有する。起動済みの正確な `Activation::Launched(Location)` と同時に、それらを保持し続ける規則と上限、確定後のAの停止とBの接続の終了を定義する必要がある。
- `runtime/panes/hub.rs::Hub` はWS入力、認証済みペインの報告、実PTY run、停止を一つの所有者で処理する。入力待機の `WaitingGeneration` は現在runの中の値。次の実入力は同じrun、明示された現行の待機、現在の通常権限を再照合し、その待機を消費してからキューへ受け渡す。停止と通常入力が報告を失効させる。受領値が確定するまでHubを待機させる必要はない。
- `sodashitsu_pty::Pty::try_write_tracked` の `InputWrite` はカーネルに渡ったバイト数を返す。全量なら `sent` の根拠にできる。一部は再送せず不明として扱う方針を候補とする。未書込みは失敗、受領喪失は不明。LFなど制御文字を含むBの指示本文をそのままキーボードレーンに使わず、64KiBの本文はAの管理する私用ファイルに保持する。端末にはエンジンの入力欄へ、生成した固定の短い案内のみを送る。既存の最初の指示ファイルの置き場所・回収処理が再利用できるかを調べる。
- 現在のBは `TakePrompt` の一回返却と `FinishPrompt` の相関・終端確定を持つ。実行と報告の合否は別。Bの元の起動依頼に結び付く現行受付期間は10分。旧版の長期稼働と繰り返しの追加指示の扱いは別の統合条件として追跡する。
- この環境の `codex-cli 0.166.0` は `codex queue --thread UUID --message TEXT` と専用の `--remote unix://PATH`、TUIの `--remote` を提供する。公式資料の仕様ではキュー受付は会話のロードや動作を保証せず、`--resume` は失敗してもコマンド成功になる。現行ペインと同じ専用App Serverから `thread/loaded/list`、スレッド状態を取得できる構成では、同じ実行と承認待ちを分けて調べられる。共有daemonや停止済み会話へのキュー投入を `sent` と見なさない。 [Codex CLIコマンド](https://learn.chatgpt.com/docs/developer-commands?surface=cli#codex-queue) [App Serverのスレッド状態](https://learn.chatgpt.com/docs/app-server#track-thread-status-changes)
- Claude Codeの `Notification: idle_prompt` は応答後約60秒で、入力と裏の担当がない場合に発生する。既存の15秒の受理期限では、長く待機済みの担当へ後から指示が届いた場合を保証できない。自動化の次段はこの制約を実エンジンの受付条件として検証し、特定済み端末の確認なしに入力しない。 [Claude Codeの通知](https://code.claude.com/docs/en/hooks#notification)

## 既存の境界

- `runtime/tasks/operator/machine.rs::Record::check_action` の起動前 `Check` は、起動結果が確定した依頼で失敗する。 `runtime/machines/proxy/operator.rs::Relay::operator` が起動前の照合に同じ通常WebSocketを求める。追加指示についてはBで引渡し済みの同じIDとrunに限定した新しい再照合が必要。
- `runtime/panes/operator_jobs.rs::install_operator_pane` がAの実PTYを現在のSlotへ取り付ける。 `runtime/panes/owner.rs::{Handle::binding_run, BindingRun::ended}` で、そのrunの回収と停止を追跡できる。
- `runtime/machines/scope.rs::Pin::check` は元の接続、期限、通常ログイン、現在世代を比較し、 `changed` から退役の通知を待てる。 `runtime/caller.rs::CallerGrant::owner_current` はログインの時刻を延長せず確認できる。
- `runtime/operator_requests/machine.rs::WorkingDirectory` はAのstate以下のprivateなマシン・workspaceの作業領域を調べて作る。元の作業先とディレクトリの変更を検出する。ファイルの公開は `crates/persist/src/atomic.rs::PreparedWrite` にある一時ファイル、単独のbasename、CreateOnlyの機能を再利用できる。
- 旧版の `packages/server/src/work/WorkAgentLauncher.ts` は同じ担当インスタンスを固定し、3秒おきに接続先へ尋ねる。入力直前に同じclaimをもう一度確認した。 `WorkAgentRequests.ts::prompt` は受領済みの指示を保持しつつ、保留がなくなると別名を受理する。動きの比較に使い、旧APIや保存形式を読み込まない。
