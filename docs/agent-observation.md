# 担当の観測（Rust版）

Rustサーバは、所有するPTYの現在の担当と画面から推定した状態を読み取るAPIを提供します。現在の端末を選び、ヘッダーの「担当情報」から確認できます。この機能の合格は、移行全体の完了を意味しません。

「担当情報」を開くか「更新」を押したときだけ観測します。停止中や実行状態が未確認の端末では、その理由を表示し観測しません。結果は確認時点の推定で、状態の根拠と確認時刻・サーバの期限を表示します。画面ではサーバの期限と要求開始から5秒の早い方で結果を失効させ、自動更新しません。通信中の「更新」は再送せず、遅い通信が実際に終わるまで同時要求を増やしません。

開くと見出しへフォーカスし、Tab/Shift+Tabで操作を選び、Enter/Spaceでボタンを押せます。Escapeまたは「閉じる」で起点へ戻ります。IME入力中のEscapeでは閉じません。確認結果は読み取り専用のテキストで、通常のコピーが使えます。キー・貼付・ホイールは端末へ送りません。

ペイン・実行・プロジェクト・稼働状態の変更、対象の消失、切断・ログアウト、ブラウザの背景化で表示を閉じ、結果を破棄します。戻っただけでは観測しません。遅い結果で再表示したり、別の入力欄へ移したフォーカスを戻したりしません。起点がなくなった場合は現在のヘッダー操作へ戻ります。他の管理ダイアログとは同時に開きません。

`POST /api/v1/agents/observe` に、現在の session Cookie と `application/json` で `workspace_id`・`pane_id`・`run_id` を指定します。値は完全な canonical UUID です。WebSocketや入力grantは不要です。body上限2KiBで、重複項目・余分な項目・PID・path・種類や状態の指定・旧aliasを拒否します。現在のworkspaceに所属するterminal paneと、実行中または実際に終了したrunだけを対象にします。

応答はversion `1`、相関する3つのUUID、`observed_at`・`expires_at`（Unix ms、5秒差）、`status`、`agent`です。`observed`の場合だけagentがあり、担当UUID・kind・state・evidenceを含みます。raw画面、会話、argv、PID、絶対host path、OSの自由なエラー文は返しません。応答上限4KiB、cacheはno-storeです。

| status | 意味 |
| --- | --- |
| observed | 対応するnativeプロセスを観測した。画面が不明ならstateはunknown |
| unrecognized | 調査した範囲で対応種を識別できなかった。不存在を意味しない |
| unknown | 不読・途中変化・不完全・曖昧などで判断できない |
| stale | 確認中のinput/output/resize/前面の変更、または期限超過により採用できない |
| not_running | 実Slotに現在の実行handleがない |
| unsupported | この実行基盤では観測を提供できない |

失敗前の担当をunknown/stale等へ残しません。固定エラーは401 authentication_required、400 agent_invalid、404 agent_not_found、409 agent_changed、429 agent_busy、503 agent_cancelled/agent_internalです。route/method/media/body/host/originの境界は既存HTTPに従います。

所有PTYの前面groupと、そのowned session/tty/祖先に結び付いたプロセスだけを読みます。任意PID/pathの探索APIは提供しません。PIDだけで担当IDを決めず、pinしたproc directory、birth、実行ファイルとcurrent runを照合します。同じ実体を連続観測した場合はUUIDを維持し、前面交代・exec・失効・不明・停止後は再利用しません。観測間に証拠を残さず起きた交代まで検出したとは主張しません。通常再起動で旧PIDへ接続せず、runや担当UUIDも復元しません。workspace等の通常保存は維持します。

種類が識別できてもモデルの準備完了を示しません。Claude/Codexの限定された画面と、他の対応種の画面ルールで根拠が一致した場合だけ状態を推定します。入力待ちの根拠を持たないルールでは `idle` を推測しません。画面の字やプロセス名は偽装できるため、認証・実report・指示の送信許可には使えません。無一致、認証・過去ログ・途中描画、未知の表示・言語・幅・設定はunknownです。一般Node等の引数全文から種類を推測しません。

明示的な観測要求だけでIOを開始し、未使用paneを常時pollしません。全体2、runごと1の観測枠、全体8開始/秒、同一runは250ms以上の間隔です。追加の観測待機queueは持ちません。観測画面はactive下部最大30行/256列/8192cell/32KiB（入力欄の確認は下部24行）、procは32 process/64 thread/深さ8/合計128KiB、単一材料4KiB、cooperative deadline1秒で有界です。proc childrenは走行中に欠落し得るため、見えなかったことを不存在の証明にしません。5秒の失効は保持した担当pinを解放するだけで、新しいIOを開始しません。

観測中もPTYの入出力・リサイズ・停止を処理し、結果を採用する時点でcaller・workspace/pane・PJ世代・run・画面revision・foreground・期限・停止を照合します。応答の送信時点や、その後のOS状態を保証するものではありません。取消や期限切れの応答後も、実IOが終わるまで枠とStateFilesの所有を保持します。停止はHubを待たせず、実owner/PTY/観測IOの終了まで停止結果を所有します。観測が残る対象の削除/Closeは公開前にBusyになり、停止自体は進みます。実IO終了後に再操作できます。終了待ちの取消やworker/owner故障が、回収成功の証拠になることはありません。

恒久検証は `./scripts/smoke --agent-observation-core` と `./scripts/smoke --agent-observation-runtime`。前者はcore/PTY/unsupported契約と実example、後者は実認証・HTTP・owner・終了の回帰と専用server/PTY/VTのprocess smokeです。private HOME/cwd/PATH/state/portを使います。fixtureのclaude/codexは専用cat/bashコピーで、本物のCLIやモデルを起動しません。Vue/DOMは `./scripts/smoke --agent-observation-ui` で、実サーバが配信する画面・API・キーボード・フォーカス・実clipboardと端末入力の分離を確認します。

Linuxの隔離fixtureで直接実行の形態、限定されたruntime・wrapperの証拠と画面ルールを確認します。fixtureは実配布CLIの版やログイン、モデルを再現したものではありません。他OS、正式PSS/CPU/性能比較、実CLI・実モデル・実アカウントは未検証です。JS拡張のNode、音声のPython、Vue維持とnative desktop方針を変更しません。Node版との引継ぎ・互換reader・初回移行処理はありません。

観測と対話起動の23種は、会話報告の3種（Claude Code・Codex・GitHub Copilot CLI）、会話のcore機能2種（Claude Code・Codex）、通常タスクの5種とは別の対応範囲です。各機能の許可は広がりません。

## CLIで現在の担当を確認する

通常の `SODA_SESSION` と接続先のURLを使い、接続先Linuxサーバーが所有するローカル端末を読み取れます。TLSの接続では必要に応じて `--ca-file` にCAファイルの絶対パスを指定します。

```sh
sodactl agent list --url "$SODA_URL"
sodactl agent read PANE --lines 20 --url "$SODA_URL"
sodactl agent wait PANE --until idle --timeout 60000 --url "$SODA_URL"
```

`PANE` は完全なUUIDか、全paneの中で一意な4文字以上の正規UUID接頭辞です。`list` は開始時に得た稼働端末の一覧を順に観測し、認識できた担当を表示します。通常のshellなど認識できない候補は除きます。観測不能や候補のrun変更を検出した場合は不完全な一覧を返しません。各行はそれぞれの観測時点を表し、列挙開始後に追加されたpaneや並びの変更まで一括して保証するものではありません。

`read` は現在の可視画面を上から順に取得します。`--lines` は末尾から1〜500行で、省略すると全可視行です。空行や空白も保持し、スクロールバックは含みません。取得前後の観測で同じrunと担当を確認しますが、その間だけの交代をすべて検出できるわけではありません。

`wait` は `--until idle|working|blocked` の状態を待ちます。`idle` は入力を待つ画面の観測であり、モデルの準備完了を保証しません。初回から指定の状態なら直ちに返し、状態が `unknown` の間は再観測します。`--timeout` は1〜600000ミリ秒、既定60000ミリ秒です。開始時のrunと最初に観測した担当を固定するため、途中で担当が変われば失敗します。別のコマンドでは対象を改めて解決します。

成功時は標準出力へ改行付きJSONを1件返します。`list` は `version` と `agents` の配列を返し、各要素に `workspace_id`、`tab_id`、`pane_id`、`run_id`、`observed_at`、`expires_at`、`agent` を含みます。真の空一覧は `agents:[]` です。`read` は `version`、`workspace_id`、`pane_id`、`run_id`、`agent_id`、文字列配列 `screen` を返します。`wait` は一致した観測応答を返します。時刻はUnixミリ秒です。画面を含む出力はエスケープ後4MiB以内です。

失敗時は成功結果を出さず、標準エラーへ通常のCLIエラーJSONを返します。終了コードは、成功 `0`、対象不在・担当変更・観測不能・待機期限・通信や不正応答 `1`、引数不正 `2`、認証拒否 `3` です。エラー名はそれぞれ `AgentTargetUnavailable`、`AgentTargetAmbiguous`、`AgentRunChanged`、`AgentInstanceChanged`、`AgentObservationUnavailable`、`AgentWaitTimeout`、`NetworkError`、`InputError`、`AuthenticationError` などです。一覧の全体期限は30秒、画面取得は10秒です。

専用の結合確認は、固定された `soda` と `sodactl` を置いた絶対パスを `SODA_TEST_FIXED_BIN_DIR` に設定して `./scripts/smoke --agent-monitor-cli` を実行します。私有の設定と実PTYを使用し、本物のモデルは起動しません。

## CLIから現在の担当へ指示を送る

```sh
sodactl agent prompt PANE --text '調査してください' --url "$SODA_URL"
sodactl agent prompt PANE --text '調査してください' --wait --until idle --timeout 60000 --url "$SODA_URL"
```

通常の `SODA_SESSION`・URL・CAを使います。`PANE` は完全UUIDか全paneで一意な4文字以上の正規UUID接頭辞です。本文はUTF-8で最大8192バイト、空白だけの本文とCR・LF・TAB以外の制御文字は拒否します。改行やタブを含む本文は端末の貼り付けモードを確認できる場合に限ります。

Claude CodeとCodexの空の入力欄が対象です。開始時に解決したrunと観測した担当を固定して1回送ります。サーバーは現在の前面と空の入力欄を確認し、本文とEnterを端末へ書き込みます。全書込の確認はPTYへの書き込みを意味し、担当が指示を受け付けたことや処理を完了したことを保証しません。画面やプロセスは偽装され得ます。

成功または送信結果を確認した場合、標準出力に `{version:1,target,expected_bytes,write,wait}` のJSONを1行返します。`target` はworkspace・pane・run・agentのUUID、`expected_bytes` は本文とEnter、または貼り付け制御を含む予定バイト数で、不明な場合は `null` です。`write.outcome` は `written`、`partial`、`unwritten`、`unknown` のいずれかで、`written` と `partial` は `bytes` を含みます。部分書込や不明の場合は再送せず、待機も開始しません。結果を確認してから次の操作を判断してください。

`--wait` は全書込確認後に同じrun・担当を観測します。既定は `idle`、`--until` で `idle|working|blocked` を選べます。`idle` に到達するには確認後に一度 `working` または `blocked` を観測する必要があります。活動を取り逃した場合は期限切れとなり、個別の指示と画面状態の因果関係は保証しません。`--timeout` は接続から送信・待機までの全体で1〜600000ミリ秒、既定60000ミリ秒です。`--until` と `--timeout` は `--wait` と併用します。

`wait.status` は `not_requested`、`not_started`、`reached`、`failed` です。`reached` は `observation`、`failed` は `error` を含みます。待機失敗時も確認済みの書込結果を残します。終了コードは全書込と指定時の到達で `0`、未書込・部分・不明や認証以外の実行／待機失敗で `1`、入力不正で `2`、認証拒否で `3` です。全書込後に認証が失効した場合も書込結果と `wait.status:failed` の `AuthenticationError` を返し、終了コードは `3` です。確実に送信前のエラーは標準エラーに通常のCLIエラーJSONを返します。

## 空いている端末で担当を起動する

```sh
sodactl agent start PANE --engine codex --name worker --url "$SODA_URL" --timeout 30000 -- --full-auto
sodactl agent start PANE --engine claude --url "$SODA_URL" -- 'argument with spaces'
```

通常の `SODA_SESSION` とURLを使い、必要なら `--ca-file` にCAファイルの絶対パスを指定します。`PANE` は全paneで一意な4文字以上の正規UUID接頭辞または完全UUIDです。対象は接続先Linuxサーバーが所有する実行中のローカル端末で、前面に所有rootの対応POSIX shellだけがある場合です。自分の呼び出し元のpaneには送れません。エンジンは固定の `pi`, `claude`, `codex`, `gemini`, `cursor`, `devin`, `agy`, `cline`, `opencode`, `copilot`, `kimi`, `kiro`, `droid`, `amp`, `grok`, `hermes`, `kilo`, `qodercli`, `qwen`, `letta`, `maki`, `muse`, `bob` の23種です。実行名は通常そのままで、`cursor` は `cursor-agent`、`kiro` は `kiro-cli` です。任意の実行名やパスは指定できません。`--` 以降はそのプログラムへの引数です。引数はUTF-8で最大64個、合計4000バイト以内、制御文字は使えません。空引数は保持されます。引数は個別に引用され、空白やshellメタ文字を含められます。実行パスも含めた引用後の起動行には別途4000バイトの上限があります。

サーバーは起動行の検査後、まずCtrl+C、次に行消去とコマンド・Enterを別々に書き込みます。行編集はCtrl+Cで中断しCtrl+E・Ctrl+Uで全行を消せる標準設定、またはcanonicalのCtrl+Uが全行を消す設定を対象とします。独自キーバインド、vi編集モード、独自のSIGINT trapは保証しません。各段の前にrun・所有・前面・手入力などを照合しますが、観測できない外部OS操作までは検出できません。

対象に送った結果は標準出力に `{version:1,target,engine,interrupt,command,readiness}` のJSONを1行返します。`target` はworkspace・pane・runのUUIDです。`interrupt` と `command` はそれぞれ `expected_bytes` と `write` を持ち、`write.outcome` は `written`、`partial`、`unwritten`、`unknown` のいずれかです。`written` と `partial` には `bytes` があり、期待バイト数が分からない段は `expected_bytes:null` です。Ctrl+Cだけが全書込され、コマンドが未送信になることもあります。受領を得られない場合は結果が不明になり得ます。部分や不明の後は自動再送しません。

両段の全書込を確認した場合だけ準備を観測します。同じrunで書込後に最初に観測した指定エンジンの担当UUIDを固定し、その担当の `idle` を待ちます。`unknown` は準備完了にせず、別エンジン・担当交代・消失・run変更・失効は失敗です。`readiness.status` は `not_started`、`ready`、`failed` のいずれかで、`ready` は `observation`、`failed` は固定の `error` 名を含みます。画面の根拠がなく期限に達した場合は `AgentReadinessTimeout` です。準備に失敗しても確認済みの書込結果と確定済みの名前は残り、自動再送しません。これは書込後の観測であり、そのプロセスが今回のコマンドから起動した因果関係の証明ではありません。

`--timeout` は接続から書込・準備確認までの全体で1〜300000ミリ秒、既定30000ミリ秒です。サーバーは要求受信から独立した4秒の書込期限と受領回収の猶予を持ちます。期限切れや通信断後は、確実な結果を得られなかった段を不明として扱います。終了コードは両段全書込と準備確認で `0`、実行・観測失敗や不明で `1`、引数不正で `2`、認証拒否で `3` です。確実に送信前のエラーは標準エラーに通常のCLIエラーJSONを返します。準備確認中の認証失効は書込結果を残し `readiness.status:failed` と `AuthenticationError` を返します。

専用の結合確認は固定済み配布物を置いた絶対パスを `SODA_TEST_FIXED_BIN_DIR` に設定し `./scripts/smoke --agent-start-cli` を実行します。私有HOME・state・tmpと実UID、loopback、実PTYを使い、実shellで引数の引用・行消去と偽エンジンの入力待ちを確認します。段間の手入力は `bash` 名の生受信fixtureでCtrl+C到達に同期して確認します。このfixtureはshellの行編集の証明には使いません。実モデル・実アカウント、他OS、独自のshell設定は対象外です。

## 現在の担当に名前を付ける

```sh
sodactl agent rename PANE --name worker --url "$SODA_URL"
sodactl agent read @worker --url "$SODA_URL"
sodactl agent wait @worker --until idle --url "$SODA_URL"
sodactl agent prompt @worker --text '調査してください' --url "$SODA_URL"
sodactl agent send-keys @worker enter --url "$SODA_URL"
sodactl agent rename @worker --name navigator --url "$SODA_URL"
sodactl agent rename @navigator --clear --url "$SODA_URL"
```

名前は先頭が英小文字、残りが英小文字・数字・ハイフン・アンダースコアのASCIIで、1〜32文字です。名前は全workspaceの現在の担当と有効な起動予約の間で一意です。担当名はpane labelとは別の、サーバーの実行中だけのメタデータで、保存されません。通常の `SODA_SESSION`・URL・必要な `--ca-file` を使います。既存担当の名前は `rename` で付ける・変更する・`--clear` で外すことができ、PTYへ文字を送りません。同名の再指定や未命名の解除は無変更として返します。成功時は `{target,name,changed}` のJSONを1行返し、`target` はworkspace・pane・run・agentの4 UUIDです。

`@NAME` は名前による明示参照です。`read`・`wait`・`prompt`・`send-keys`・`rename` に指定でき、UUIDや4文字以上の一意な接頭辞は従来どおりpaneの指定です。名前とUUID接頭辞が似ていても `@` の有無で区別します。各操作は名前を一度解決した担当UUIDに固定し、途中で名前が付け替えられたり担当が交代したりした場合に別担当へ送り直しません。`start` の対象は空shellのpaneです。

名前は同じ所有runと前面の実行像・種類に結び付きます。通常の観測期限が切れた間や一時的に判断できない間は、名前を現在として表示・解決せず占有を保持します。後の新しい操作で同じ実行像・種類・前面を確認すると、新しい観測UUIDに名前が再び結び付きます。以前の操作で固定したUUIDを取り替えることはありません。担当の終了・確認された別担当への交代・run変更・pane終了・サーバー再起動では名前を引き継ぎません。観測の限界はこのページの冒頭に記載したとおりです。

名前付き `start --name NAME` は不可逆入力の前に名前の競合を確認して予約し、コマンドの全書込後に最初に観測した指定エンジンへ確定します。競合時は入力前に失敗します。最初の有効な観測が別エンジンなら、後の別担当へ名前を付け直しません。指定エンジンの担当UUIDが確定した後、同じUUIDの `idle` を確認したときに成功します。名前付き起動のJSONには `initial_name` が加わり、`bound` は `name` と `agent_id`、`failed` は `name` と `error`、`not_started` と `unknown` は `name` を含みます。未書込や部分書込などで確定処理に進まなかったと分かる場合は `not_started`、送信後に確定を確認できない場合は `unknown` です。すでに `bound` が確認できていれば、準備確認やその後の通信が失敗しても既知の `bound` と二段の書込結果を残します。名前を指定しない起動では `initial_name` はありません。結果不明の後に自動再送は行いません。

`rename` の期限は接続を含め10秒です。起動時は `--timeout` の全体期限を予約・書込・確定と準備確認で共有します。終了コードは確定成功 `0`、競合・不在・対象変更・観測不能・期限・結果不明 `1`、引数不正 `2`、認証拒否 `3` です。結果不明の場合は現在の担当と名前を確認してから次の操作を判断してください。名前と画面は権限や処理完了の証拠ではありません。

Linuxローカルの実UID・私有HOME/state/tmp・実PTY・偽Codexを使う専用の結合確認は、固定配布物の絶対フォルダを `SODA_TEST_FIXED_BIN_DIR` に設定して `./scripts/smoke --agent-names` を実行します。実CLIと既存Web/TUIの表示・期限を確認します。実モデル・実アカウント、他OS、SSHは対象外です。

## 現在の会話を要約する

実行中の端末を選び、ヘッダーの「会話の要約」を開きます。現在のClaude CodeまたはCodexの報告に対応する保存済み要約があれば表示します。モデルを実行するのは「要約を作成」「要約を更新」「履歴から再作成」を押したときです。

「要約を更新」は追記分と前の要約を使います。「履歴から再作成」は現在読み取れる会話から作り直します。保存時刻、追記がある状態、読めた範囲の一部を使った状態を表示します。失敗や中止の後も、同じ会話の前回結果を読み直せます。別のペインや機器を選ぶと、その時点で元のウィンドウを閉じ、進行中の生成を取り消します。

「モデル設定」では接続中の機器の候補と取得時刻を確認できます。Claude Codeの候補はCLI初期化から読みます。Codexは既存のCLIの管理ソケットを使い、接続できない場合は同じ機器のファイルに保存された候補を表示します。モデルと推論を空欄にするとCLIの既定値を使います。「設定を保存」で、ローカル接続ではサーバーに設定を確定し、通知の要約にも使います。機器接続先の会話要約設定は現在のブラウザーに機器ごとに保存します。[通知の作業要約と返信](agent-reports.md#通知の作業要約と返信)

要約本文は読み取り専用のテキストです。ウィンドウの要素へフォーカスしている間は、そのキー入力、貼付、ホイールを端末に送信しません。Escapeまたは「閉じる」で選択中の端末の操作へ戻れます。
