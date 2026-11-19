# 拡張から新しい作業ペインへ依頼する

Rust／Node 拡張から、プロジェクト内の指示ファイルを確認し、同じタブの新しい作業ペインへ担当エージェントを起動できます。Linuxでは、操作元に向けた起動依頼を作成し、利用者が一覧を確認して承認または拒否できます。承認した依頼は操作元の新しいペインで起動します。

現在の実行中拡張に `agent-start` が許可され、起動基盤が接続されている場合だけ、hello／`ext.features` に次の5操作が出ます。呼出時にも実行中の権限、現在の自分の main／追加view、そのインスタンスの明示プロジェクトを検査します。アプリ／ビューの設定方法は[アプリ](app-runtime.md)、実行基盤は[ホスト](extensions-host.md)を参照してください。

|操作|params|結果|
|---|---|---|
|`task.kinds`|`{pane_id,instance_id}`|`{kinds:[{kind,available}]}`|
|`task.prepare`|`{pane_id,instance_id,kind,task_file}`|既知の `task_id` と現在状態|
|`task.start`|`{task_id}`|同じ依頼の現在状態|
|`task.status`|`{task_id}`|同じ依頼の現在状態。新規起動無し|
|`task.cancel`|`{task_id}`|未確定の取消要求と現在状態|

ID は完全な非nil UUID、field は表の snake_case のみです。未知のfield、旧名、任意program／args／ownerは受け付けません。params は16KiB・depth4・128nodes以内、状態の返信は32KiB以内です。

`task_file` はプロジェクト内の相対パスです。絶対パス、空要素、`.`／`..`、バックスラッシュ、コロン、NULを拒否します。4096 UTF8 bytes・64要素以内、対象は64KiB以下・空でないUTF8/NUL無しの通常ファイルだけです。symlink、特殊ファイル、読出し中の置換やプロジェクトの入替えを検査します。

`prepare` は内容の snapshot を保持し、ペインもプロセスも作りません。`start` はその確認済み内容を初期指示として渡します。後で同名ファイルを書き替えても、古い依頼が別内容を読み直して起動することはありません。変えた内容で依頼する場合は、準備の取消と新しい依頼を明示してください。

種類は順に `claude`／`codex`／`muse`／`agy`／`copilot`。available はサーバ PATH に実行体があることだけを示します。依存、ログイン、モデルの準備や作業完了は保証しません。初期指示は direct argv で、前3種類は位置引数、agy は `--prompt-interactive`、copilot は `-i` へ渡します。シェル文字列や承認を省く追加flagへ変換しません。プロセスはサーバのOS利用者として動作し、拡張やCLIをOS sandboxへ隔離する機能ではありません。初期指示は同じOS利用者からコマンドラインで見える場合があります。

## 状態と、結果が分からない場合

結果は次の10fieldをすべて持ちます。`pane_id`／`run_id`／`error` は値無しのときも明示nullです。

```json
{"task_id":"11111111-1111-4111-8111-111111111111","kind":"codex","task_file":"tasks/request.md","state":"ready","pane_id":null,"run_id":null,"error":null,"save_effect":"none","cleanup_incomplete":false,"cancel_allowed":true}
```

|state|意味|
|---|---|
|`preparing`／`ready`|準備中／準備完了。起動していません|
|`queued`／`creating`|受付済み／未起動ペインの保存・公開を処理中|
|`committed`|起動を確定済み。まだプロセスが存在する証拠にはなりません|
|`started`|OSの起動指示が成功。CLI／モデルの準備や作業完了ではありません|
|`failed`／`cancelled`／`unknown`|失敗／取消済み／結果不明|

`save_effect` は `none`／`replaced`／`unknown` で、起動結果とは別です。`cleanup_incomplete` は一時資源の回収結果です。作成中の `pane_id` は保存予定のIDで、保存が無かったと確定した最終結果ではnullへ戻ります。保存済みや結果不明の場合は既知の生成IDを残します。失敗や取消で生成済みペインを勝手に削除しません。

未起動ペインを先に保存してから現在の許可・対象・取消・期限を再確認し、起動を確定します。取消要求が保存中なら、保存結果が確定するまで作成中のまま残る場合があります。起動確定後の `cancel` は状態を巻き戻さず、`cancel_allowed:false` です。動いている担当の停止は通常のペイン操作を使います。

同じ現在対象・kind・ファイルの非terminalな `prepare` は同じIDへまとめます。別kindとの競合は `task_conflict`、上限や一時的な更新競合は `task_busy`。他ownerや失効した対象、未知・期限切れのIDは利用できません。`task.start` の既知ID再送は同じ結果で、lookupだけから新しい担当を作り直しません。

SDKも作者例も自動retry／自動pollをしません。開始の返信が失われたら、保持したIDで明示 `status` を呼んでください。準備の返信が失われた場合、開始は要求していません。取消の返答が不明なら取消済みとは表示せず、開始を抑止して状態を確認します。確認結果がまだReadyなら、取消の明示再要求ができます。

records は全体64／runごと8、準備IOは同時2／待ち8、Hub受付は通常操作と共有32です。準備IOの返信期限5秒、開始受付から確定まで15秒、recordの期限15分。長いOS処理の所有は呼出取消や公開待ち時間の終了だけで失わず、終了・不明を区別します。状態確認で期限を延長しません。

## SDKと作者例

Rust は `sodashitsu_extension_sdk::task` の現在DTOと `Client::task_kinds/task_prepare/task_start/task_status/task_cancel` を使います。Node は `taskKinds/taskPrepare/taskStart/taskStatus/taskCancel(session, params, options)`、型は `TaskTarget`／`TaskPrepare`／`TaskRef`／`TaskStatus` です。[Rust SDK](extension-sdk.md)と[Node SDK](node-extension-sdk.md)も参照してください。選択したkind／ファイルや既知IDと一致しない返信はProtocolエラーになります。

[実Rust例](../crates/extension-sdk/examples/task.rs)は `cargo build --release -p sodashitsu-extension-sdk --example task`、[実Node例](../packages/extension-sdk/examples/task.mjs)は通常のNode.jsで動かします。Node例の隣には共通の `task.html` も置いてください。Rust例はビルド時に同じHTMLを埋め込みます。

登録例です。programはビルドした実行体の絶対パスへ置き替えます。

```json
{"schema_version":1,"extensions":[{"id":"task-example","execution":{"kind":"native","program":"/absolute/path/task","args":[]},"allow":["agent-start"],"main_view":{"title":"タスク依頼","display":"sdk-task","mobile_display":null,"terminal_display":null,"requires_project":true},"views":[{"id":"task","title":"タスク依頼ビュー","placements":["right"],"targets":["pane"],"assistant":false,"requires_project":true,"terminal":null}]}]}
```

Node例の execution は `{"kind":"javascript","script":"/absolute/path/task.mjs","args":[],"node":"/absolute/path/node"}` です。`script-html` は不要です。例は、現在の自分のmainまたはnon-band viewの先頭一面を表示対象にします。複数面を同時に表示する例ではありません。

「エージェントの種類」と「指示ファイル」を選んで「指示を準備」し、起動先・担当・ファイルを確認して「新しい作業ペインで開始」を選びます。種類を暗黙に選び直しません。Tabとnative controlのEnter／Spaceで操作でき、Escapeで面の見出しへ戻ります。受理後は「状態を確認」で更新します。面をたたんでも受付済みの仕事は消えません。最近のIDはrunのメモリ内に最大8件残し、古い面の遅い結果を新しい対象へ適用しません。

拡張の再起動で表示用のメモリは初期化されます。サーバの通常保存には新しいペインのcwdと `/bin/sh` を記録し、一回分の初期指示やCLI argvは記録しません。通常復元／ペインの開始から元のタスクを自動再実行しません。

`./scripts/smoke --tasks` は隔離fixtureのCLIを使います。実モデルやユーザー設定を使って性能やモデル処理を保証するテストではありません。他OSと正式な資源比較は未検証です。

## 操作元に起動を依頼する

拡張が動く側のSodashitsuで、現在の自分のアプリ、明示したPJ、承認済みの `agent-start` を使って、操作元にClaude CodeまたはCodexを依頼できます。受理した指示は64 KiB以下のUTF-8の通常ファイルです。受付側に担当CLIを導入せずに依頼を作れます。ローカルの `task.start` で担当を起動する経路と同じ準備枠を使います。

| NDJSONの操作 | 入力と効果 |
| --- | --- |
| `task.operator_request` | `pane_id`、`instance_id`、`kind`、`task_file`。同じ依頼の再要求は同じ受付結果を返す |
| `task.operator_status` | `request_id`。自分の現在の依頼の状態を取得 |
| `task.operator_cancel` | `request_id`。準備中または保留中の依頼を取り消す |

種類は `claude` または `codex` です。依頼の受付と引受の状態は `preparing`、`pending`、`claimed`、`failed`、`cancelled`、`rejected` です。起動結果は下記の `task.operator_status` で確認できます。受付時点のファイル内容を保持し、同じ名前を後から書き替えても古い依頼の内容は変わりません。新しい仕事には別のファイル名を使います。依頼は10分で失効します。拡張の実行終了や権限取消、対象の移動、物理PJの変更があれば使用できなくなります。

別のファイルで依頼したとき、同じ対象に有効な保留があれば `task_conflict` を返します。従来の物理PJが変わったことや開けなくなったことを確認すると、古い依頼を `failed`（`target_changed`）にして新しい依頼の受付条件を確認します。物理PJの照合枠が埋まっている場合や照合が時間切れになった場合は `task_unavailable` を返し、保留を維持します。

Rust SDKは `OperatorRequest::new` と `Client::task_operator_request`、`task_operator_status`、`task_operator_cancel` を使います。Node SDKは `taskOperatorRequest`、`taskOperatorStatus`、`taskOperatorCancel` を使います。例は `user:fixture` のような実際の登録キー、相対指示ファイル、受付記録の絶対パスを引数に受け取り、現在の自分のアプリの依頼を一度作ります。 [Rustの例](../crates/extension-sdk/examples/operator_request.rs) [Nodeの例](../packages/extension-sdk/examples/operator-request.mjs)

接続先の拡張は、操作元が同じ物理接続で結果を報告できた場合に `task.operator_status` で `launched`、`failed`、`unknown` を取得できます。`launched` は操作元のペインにCLIが取り付けられた時点の結果です。`failed` は固定の理由を返し、たとえばCLIが見つからない場合は `engine_unavailable` です。操作元から結果を受け取れなかった場合は、拡張側で起動成功とは判定しないでください。照会できるのは、元の拡張とアプリが同じ作業先を使っている間です。例に照会トリガーと結果ファイルの絶対パスを追加できます。空のトリガーファイルで自分が作った依頼を照会し、トリガーに依頼IDを一つ書くとその依頼だけを照会します。

同じSodashitsuへの通常ログインで `POST /api/v1/work/extension-operator-request` を使います。`{"action":"list","workspace_id":"…"}` は現在の依頼を最大4件返します。 `next_after_request_id` があれば、次の要求に `after_request_id` として渡します。`{"action":"reject","request_id":"…"}` は同じログインで開いたWebSocketの `Soda-Connection-Id` を加えて拒否します。応答に指示本文や起動の資格は含まれません。

`./scripts/smoke --extension-operator-requests` で、実Rust例、実Node例、通常HTTPとWebSocketを使った一覧・拒否・失効を確認できます。

### 別マシン間の受け渡し

操作元と接続先の間では、専用チャネル `operator-requests` で一覧、引受、引受の照合、起動結果の通知を区別します。一覧は対象ワークスペースの公開項目を最大4件返します。引受は受理時の最大64 KiBの指示と引受値を返し、照合は対象のIDだけを返します。要求と応答の対象、JSONの項目とサイズを確認します。指示と引受値は診断に表示しません。

接続先サーバーは `operator-requests-v1` を広告し、端末操作の権限を持つ物理接続から専用チャネルを受け付けます。通常HTTPと通常HTTP中継からは専用経路に到達できません。引受後は `claimed` を拡張に返し、取消の対象から外れます。引受に使った物理接続や作業先が失効した場合、古い引受値では照合できません。操作元の画面での承認手順は[担当起動依頼](operator-requests.md)を参照してください。`./scripts/smoke --machine-core` は配布ビルドでこの通信契約と実ブリッジの経路を確認します。

操作元の通常ログインからは `POST /api/v1/work/machine-extension-operator-requests` に `scope_id`、`connection_id`、`workspace_id` を指定して一覧を取得できます。次のページには `next_after_request_id` を `after_request_id` として渡します。操作元の内部クライアントは引受と照合に同じ通常ログインの現在のWebSocketを求めます。これらの操作を受け取る公開ルートは追加していません。

引受の送信前に接続が変わった場合は実行前エラーを返し、接続先の確定した拒否とは区別できます。送信後の切断などで結果が確認できない場合は、同じ引受を自動で再送しません。操作元での起動は、画面で承認した依頼と、その接続で取得した引受を使います。起動結果の通知は同じ接続と通常ログインで一度試みます。通知の応答を受け取れない場合も、操作元の起動結果は保持されます。`./scripts/smoke --machine-operator` は両SDKと実OpenSSHを使ってこの接続経路を確認します。

### 追加指示を受け付ける

接続先の拡張は、起動成功を受け取った元の依頼に追加指示を登録できます。元の `pane_id`、`instance_id`、`request_id` を指定し、同じ物理接続とプロジェクトが有効な間に呼びます。

| NDJSONの操作 | 追加の入力 |
| --- | --- |
| `task.operator_prompt` | `task_file`。現在のPJ内にある64 KiB以下で空でないUTF-8の通常ファイル |
| `task.operator_prompt_status` | `instruction_id`。受付が返した追加指示のID |

受付が返すのは `request_id`、`instruction_id`、プロジェクト相対の `task_file`、`state` です。同じ依頼と相対ファイル名の再要求は、同じ指示IDと現在の受付状態を返します。受付中と引渡し中を合わせて一件までで、別名を同時に要求すると `task_conflict` になります。前件が確定したら別名で次の指示を登録できます。確定済みと処理中を合わせて一つの依頼につき最大16件を保持し、新しい17件目は `task_busy` になります。元の依頼は作成から10分で失効します。拡張の実行が終わるか物理接続や作業先が失効すると、保有した本文を回収します。確定した指示の状態は、元のアプリと物理PJが期限内で現在の間に照会できます。

Rustは `Client::task_operator_prompt` と `Client::task_operator_prompt_status`、Nodeは `taskOperatorPrompt` と `taskOperatorPromptStatus` を使います。作者例では、現在のアプリと依頼を指定した一件のJSONをトリガーファイルへ書けます。`action` を `prompt` または `prompt_status` にし、残りの欄を対応するSDKの入力にします。

`queued` は接続先での受付、`delivering` は専用の引き渡し処理が本文を取得した状態です。新しい指示が受け付けられるまでは、同じ依頼で本文を再取得できません。

操作元が結果を確定した場合、同じ指示に `sent`、`failed`、`unknown` が記録されます。確定済みの結果は応答を読む前に切断しても照会できます。引き渡し後に結果の通知を受け取れず接続が失効した場合、`unknown` を返します。現行アプリと物理PJを照合できない間は結果を返しません。物理PJの置換を確認すると旧履歴は失効します。Claude Codeでは、操作元が新しい入力待機を確認するたびに一件の指示を受け取り、私用ファイルを読む案内を同じPTYへ一度送ります。 `sent` は案内の全バイトをPTYに書いたことを示します。実行結果は操作元のペインで確認できます。 [待機の設定](agent-reports.md#追加入力の待機報告)
