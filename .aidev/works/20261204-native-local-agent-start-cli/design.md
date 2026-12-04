# 仕様 · 通常CLIで空き端末の担当を起動して確認する

## 方針と対象

現在のLinux端末にある所有shellを選び、指定エンジンを今のPTY・runで起動する。通常管理WSの入力受付と既存PTYの追跡書き込みを使う。Ctrl+Cとコマンドを別々に追跡し、CLIはコマンド全書込を確認した後に新しい担当を観測する。

- 新規 `crates/protocol/src/agent_start.rs` と `crates/sodactl/src/agent_start.rs`、`management-client/src/lib.rs::Method`、CLIの `main.rs`。選択・自端末の確認・観測は `graph_reads::current_fork_source`、`agent_keys::reject_self`、`agent_monitor::observe` を使う。
- サーバーは `runtime/ws.rs::Method` と通常入力の `ws/agent_keys.rs::Pending`、`runtime/panes/{mod,hub,owner}.rs` に入口を追加し、二段の小さい起動処理を `panes/agent_start.rs` に置く。shell採取は `pty/linux/observation.rs` の既存probeの内部判定を共有する。利用例は `docs/agent-observation.md`。

## 依拠する既存の事実

- [一次照合 P1–P6](primary-notes.md)。`ObservationProbe::root_shell_directory` は前面が所有root PGID、プロセスがroot一つ、実行名が `posix_shell_name` の条件を確認する。`ObservationSample::pin_images` と `ProcessObservation::take_input_image` は所有プロセスの実行像を持ち、`ProcessImage::same_image` は採取した同一性を比較する。
- `ForkChild::wait_for_shell`、`ForkWrite::{prepare,with_current}`、`PromptVerification::start_fork_input` は静穏出力・同run・有限準備・追跡入力の既存経路。`ws/agent_fork.rs::fork_command` のPOSIX単引用符エスケープと `InitialLaunch::{interactive,revalidate}` の実行ファイル解決を使う。
- 普通接続は `agents::Context::{bind,bind_held}` がworkspace世代を保持し、`BindingScope::publish_run` が通常grantと所有runを確認する。`PendingInput::{expected_bytes,wait}` が実書き込みの結果を返す。`agent_monitor::observe` は相関した現在観測を取得する。既存通常入力のサーバー上限は `crates/server/src/runtime/ws/agent_keys.rs::{SEND_TIME,RECEIPT_GRACE}` に定義がある。[P6](primary-notes.md)

## CLIとワイヤー

```text
sodactl agent start PANE --engine claude|codex --url URL [--ca-file ABS] [--timeout MS] [-- ARG ...]
```

`PANE` は全paneで一意な4文字以上の正規UUID接頭辞または完全UUID。通常の `SODA_SESSION`、URL、CAを使う。`--timeout` は1〜300000ミリ秒、既定30000。CLIは接続準備を始める時点から準備確認まで、自分の単調時計で一つの期限を使う。`call_with_start` の送信・応答と後続の観測をその残り時間に収める。サーバー側は通常WSで要求を受け付けた時点から独立に4秒を計り、以後の書き込みを許さず、既存と同じ250msの受領回収猶予を置く。CLIは応答待ちが期限切れならWSを閉じ、サーバーは切断を観測した時点でgateを失効させて後続書き込みを止める。通信遅延があるためCLIとサーバーの停止時刻には差があり得る。送信後に受領証を得られない段の結果は `unknown` とする。

- WS `agent_start` は `{workspace_id,pane_id,run_id,engine,argv}`。UUIDは正規・非nil・互いに異なる。`engine` は `claude` または `codex` とし、既存 `agent_report::Engine` で検証する。`argv` はUTF-8の文字列最大64個、合計4000バイト以下。空引数を保持し、制御文字を拒否する。エンベロープ上限12KiB、返信上限1KiB。サーバーが解決した絶対実行ファイルと全引数を個別に単引用符で囲み、`'` は既存forkと同じ方法で表現する。引用後のコマンド行は4000バイト以内。検証と解決をCtrl+Cより前に終える。
- WSの返信はターゲット3UUIDと `engine`、`interrupt` と `command`。各段は `{expected_bytes,write}` で、`write` は既存 `agent_keys::Outcome`。`interrupt.expected_bytes` は段を受け付ける時点でCtrl+Cの1バイトと分かり、確実な未受付は `null`、`command.expected_bytes` は引用後のコマンド行のバイト数に、行消去2バイトとEnter1バイトを加える。通常入力では行長+3、ブラケット貼り付けでは貼り付け枠12バイトを加えて行長+15とする。実行ファイルのパス長はサーバー依存のため、CLIは段ごとの契約上限と `written` の期待数一致、`partial` の正の厳密な範囲を照合する。未受付の段は `expected_bytes:null`。通信喪失で結果を合成するときは、確認できない段を `unknown`、期待数を `null` とする。`written/partial` は既知の期待数が必須。Ctrl+Cの全書込がなければ `command` は `unwritten`。返信全体を失った場合は両段の結果が不明になり得る。
- 対象を固定して送ったCLI結果は `{version:1,target,engine,interrupt,command,readiness}` のJSON1行。`readiness` は `{status:"not_started"}`、`{status:"ready",observation:Reply}`、`{status:"failed",error:エラー名}`。確実にWS送信前なら通常のstderr JSON。本文・引数・サーバー上の実行パスやshell画面を出力に含めない。終了0は両段全書込と準備確認、1は実行・観測失敗または不明、2は引数不正、3は認証拒否。部分的な結果やready失敗でも既知の書き込み結果を残す。

## 起動の所有と順序

1. CLIは通常WSの稼働端末解決と既存の自ペイン拒否を通す。サーバーは通常caller/grantで `BindingScope` を一度取得してworkspace世代・pane/run・手入力世代を固定する。ownerで同じ活性runと空き入力枠を確認し、既存 `active_prompt` を予約して二段を同じ受付に留める。二段の間も枠を占有する。
2. 既存probeのsingleton判定を間違いなく満たす前面を、既存の有界な観測workerの制限下で採取する。同じ採取からrootの像とディレクトリを保持する。`InitialLaunch::interactive` に現在のディレクトリを渡して固定エンジンを解決し、出力stampと手入力世代を照合してCtrl+Cを1バイトのtracked writeで送る。`prepare_with` で実書込直前にも同じroot像・前面を再確認する。
3. Ctrl+Cの全書込後、少なくとも200msを空け、期待する出力をownerが取り込む。静穏な出力sequenceから同じ所有root shell・像・ディレクトリを再採取し、launcherを `revalidate` する。同じ手入力世代と権限、新しい出力stampを確認してから、Ctrl+E・Ctrl+Uの順に送ってカーソルを行末に移動し、元のカーソルより後ろの文字も含めて既存行を消す。行消去の2バイト、コマンド行（ブラケット貼り付け対応時は枠付き）、Enterを一つのtracked writeで送る。書き込み直前の物理確認を各段で行う。shell種別と前面の証拠を使い、エージェント用画面判定をこの段には使わない。対応環境は、Ctrl+Cで現在の行入力を中断でき、Ctrl+E・Ctrl+Uが行末移動と行消去として機能する既定の行編集、またはCtrl+Uが行全体を消去するcanonical `VKILL` の端末。前面プロセスの名前と実行像で確認できるのはshellの実体までである。カスタムキーバインド、vi編集モード、独自のSIGINT trapなどで同じ制御結果になるかは未検証とし、書込受領証を行消去成功の証拠に使わない。
4. 試行全体のmaster gateと段ごとの `InputGate` を分ける。masterの失効と接続・runの失効は、各書き込みの同期的な権限確認に順序付ける。取消・停止・手入力・サーバー期限、およびサーバーが観測した切断で、各段の後続書き込みを抑止する。試行完了・取消時はmasterを失効させ、進行中の段の各実書込がmasterを照合する。段のgateは既存の手入力・出力保護に使う。PTYの書込みcallbackはphase gateを保持するので手入力mutexを取らず、手入力世代のatomic照合と同じphase gateによる直列化を使う。第一段を確認した後の拒否・期限・受領喪失でも既知の `interrupt` を応答組み立てまで保持する。確定したprefixは部分、受付後に確証のない結果は不明とし、自動再送しない。外側WS期限が試行futureをdropしても、WS completionと共有するStart固有の小さい段別結果状態から既知の第一段を取り出して返す。受付可能性はenqueue前、確定結果はwrite callbackのロック外で記録する。

## 準備確認

コマンド全書込の返信を検証してから、同じworkspace/pane/runを約500ms間隔で観測する。新しい担当がまだ認識されない間は残り期限まで待つ。最初の有効な観測で指定engineとagent UUIDを固定し、同じ担当の `idle` を確認する。準備確認の結果は、全書込の応答後に同じrunで最初に観測した指定エンジンが入力待ちであることを示す。観測したプロセスが今回のコマンドで起動した子であることまでは証明できない。別engine、担当の消失・交代、run変更、認証失効は失敗。`unknown` を準備完了にせず、未検出、検出後の準備未確認、観測不能と期限を固定エラー名で示す。`ForkReader` の別権限や通知・forkレジストリは不要で、既存通常観測の同一性・鮮度を使う。

## 受け入れ基準との対応

- AC1: 通常sessionと隔離されたPOSIX shellの実PTYにargvを記録するfixtureエンジンを起動し、engineと引数を実プロセスで観測する。CLI/WS入力fixtureで曖昧・自端末、実PTYで停止・別job・非対応shellの無入力を確認する。
- AC2: 隔離PTYの第一段直後に手入力、前面や出力の変化、停止・失効を起こし、受領証・実際の入力prefix・追加要求なしを比較する。中断の1バイトが全書込され、二段目が受理前に止まるケースでは `interrupt.write=written(1)`、`command.write=unwritten`、`command.expected_bytes=null` を確認し、実PTYにもコマンド本文が届いていないことを観測する。通常keys・prompt・forkの共有部分を対象とする。
- AC3: 通常観測fixtureの応答を順序付け、同じUUIDの入力待ちと別engine/消失/交代・期限を確認する。準備エラーのJSONと書込結果の両方を観測する。
- AC4: protocol/management client/CLIの入力と応答fixtureで引用後4000バイト、制御文字、期限、通常認証、3UUID/engineと段の結果相関、終了コードを検証する。
- AC5: `scripts/smoke_cli_agent_keys.py`、`scripts/smoke_agent_monitor_cli.py` の私有HOME・state・loopbackと実CLIの起動方式を再利用し、固定配布物の正式smokeをコミット済み別worktreeで一回行う。実shell→argv→入力待ち、別job拒否、二段途中の変更と結果保持を確認する。

## 作業の分け方

1. 型付きprotocol、通常入力、shell証拠、CLIと限定試験を結線し、入力所有・認証・二段結果の独立taskcheckを行う。関連crateと既存の共有入力・forkの該当試験に絞る。
2. 隔離実PTYの正式smokeと文書を揃え、入口・fixture・手順をcrossで照合する。test工程でコミット済み別worktreeの正式結合を一回行う。
