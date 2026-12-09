# 会話とサブエージェントの報告

Linuxで操舵室のペインから起動したClaude Code、Codex、GitHub Copilot CLI、Antigravity CLI、Muse Code、Grok CLI、Cursor Agentは、公式の開始フックで会話IDを操舵室へ報告できます。Claude CodeとCodexは終了も報告します。Claude Codeは、現在の会話のサブエージェントの開始・終了も報告できます。ペインが稼働している間は、通常ログインのHTTPからその実行の報告を確認できます。

## ペインの前面にいるエージェントを確認する

Linuxの操舵室でペインを選び、［担当情報］を開きます。Claude Code、Codex、Bob Shell、GitHub Copilot CLI、Antigravity CLI、Muse Code、Grok CLI、Cursor Agentの種類を表示できます。同じ確認は、機器接続先で選んだペインでも利用できます。

表示の根拠を確認できたときは、その時点の待機・作業中・確認待ちを表示します。前面の種類を確認できても、画面に根拠がなければ状態は「不明」です。［更新］で現在のペインを確認し直せます。担当情報は読み取り用で、指示や再開の権限は各操作が判定します。

## 入力待ち通知の判断を共有する

Linuxの操舵室は、Claude Codeの `Notification/idle_prompt` 報告から現在の入力待ちを識別します。同じ待機の報告が重複しても通知IDは同じです。ペインへの入力、会話変更、実行終了でその通知IDへの更新を失効させます。

同じLinuxの操舵室では、`codex --no-daemon` で起動した前面のCodexの完了も通知します。Codex CLI 0.172.0で確認しています。下のCodexフックを登録し、ペインのPATHでは操舵室と同じ配布物の `sodactl` を使ってください。同じ作業の提出と終了の報告を受け、元の前面と空の入力欄を確認できた場合に通知が出ます。作業の再開や通常入力で解消します。機器接続では入力待ちを利用できます。完了は同じ操舵室への通常接続で受け取れます。

通常ログインのWebSocketでは、`notification_current` にworkspace、pane、runのIDを送ると現行通知を取得できます。`notification_update` に同じ対象、通知ID、`deferred`（先送り）または `resolved`（対応済み）を送ると、判断を保存して確定時刻を返します。同じ操舵室への別の接続は、`notification_state` で確定一覧を取得し、`notification_subscribe` で `notification_changed` を受け取れます。結果が不明なときは再接続後に確定一覧を読み直せます。

保持中の対応済みは後着の先送りでも維持します。履歴は確定時刻から7日未満かつ最大512件です。再起動しても保持期間内の判断を参照できます。新しいペインの実行や会話には新しい通知IDが付くため、古い判断をそのまま適用しません。

### Web画面の通知

Webの［通知］から現在の入力待ちと完了を確認し、対象ペインを開く、先送りする、対応済みにする操作ができます。初回接続と再接続では、現在の通知を一覧に同期します。接続中に新しく発生した通知は、対象ペインが画面に隠れている場合に受け取れます。

［通知設定］で画面内通知とOS通知を切り替えます。初期値は画面内通知オン、OS通知オフです。OS通知は［OS通知を許可］を押し、ブラウザーの確認に応じてください。操舵室が背景にあるときは、設定で有効にした画面内通知とOS通知を使えます。設定はブラウザーの同じOriginのタブ間で共有します。

画面内通知の［閉じる］を押すと先送りを共有します。表示枠から外れた通知や、画面内通知をオフにしていた間に届いた通知は、そのブラウザーの［見送り履歴］から見返せます。履歴は機器とワークスペースごとに、ペインごとの最新1件を発生時刻順で最大50件、7日間表示します。同期を待つ間も履歴は確認できます。解消が確認できた通知は一覧から外れます。


### 通知の作業要約と返信

同じLinuxサーバーに通常接続したWeb画面で、Claude CodeまたはCodexのペインを選び、［会話の要約］→［モデル設定］を開きます。種類・モデル・推論設定を選び、［通知の要約を使う］をオンにして［設定を保存］を押すと、確定した設定をWebとGTKの通知で使います。モデルと推論を空欄にするとCLIの既定値を使います。未設定またはオフなら生成せず、簡潔な通知を表示します。要約用CLIには、それぞれの利用環境で認証が必要です。

通知の画面内表示と一覧に、現在の通知に対応する一言が出ます。OS通知が許可され配信条件を満たした場合は、条件成立から最大15秒待ち、間に合えば一言を、失敗・無効・期限の場合は簡潔な内容を一度表示します。後から要約ができてもOS通知は追加せず、現在の画面内表示だけを更新します。生成した一言はブラウザーの見送り履歴に保存しません。

同じサーバーのGTK通知一覧では、現在の行の［作業要約・返信］を開けます。待機中・生成中・無効・取得失敗はその状態を表示します。生成できた場合は一言と、資料から確認できた「目的」「実施内容」「検証」「残る課題」「判断事項」を表示します。各節の参照IDと［原文・詳細］を照らし、通知情報、取得できた会話抜粋、既存要約を確認してください。資料の一部・省略・古さや会話未取得も表示されます。根拠を得られなかった節は出ません。モデルの文章は誤ることがあるため、送信前に資料を確認してください。

返信案は自動送信されません。［返信案を使う］で編集欄に取り込み、必要なら編集して［担当 … に送信］を押します。編集欄が空でない場合、返信案への置換には確認が必要です。要約を無効にしていても、現在の通知と元の担当を確認できれば、本文を手入力して送れます。通知・会話・作業場所・実行・設定・接続が変わると生成内容と送信先の確認は失効しますが、編集した本文は残ります。

送信前には、同じ通知・実行・担当の前面と空の入力欄を確認します。送信を受け付ける前に拒否された場合は、対象を確認して再度操作できます。受け付けた送信は同じ通知に対して重ねて行わず、結果が不明でも自動再送しません。一部送信では端末へ書き込まれたバイト数を表示します。結果不明や一部送信の場合は［元の端末を確認］を使い、同じ実行を開けるときに内容を確認してください。受付済みの結果は同じ認証セッションと試行の組で照会でき、処理中または確定結果を返します。確定結果の控えは最大128件、確定後10分間の揮発性データで、サーバーを再起動すると消えます。

同じ現行通知と設定からの要約要求はWebとGTKで共有されます。会話要約と共通の実行枠は2つ、通知要約の保持は最大128件、実行枠を待つ時間は最大180秒、モデル実行は最大120秒です。対象は同じLinuxサーバーへの認証済み通常管理接続で、SSH接続先や公開経路からの通知要約・返信には対応しません。会話抜粋は最大12発言・各650文字、既存要約は最大4000文字を資料にします。取得できなかった内容やフックの通知本文を補って作ることはありません。

### 既存Vueの要約実行先（候補画面）

［設定］の「会話・通知の作業要約」ではClaude Code・Codex・Muse Code・Antigravity CLI・GitHub Copilot CLI・Grok・Cursorを選び、同じサーバーへ設定を保存します。元の会話の種類と要約の実行先は独立です。通常配布への切替と全体受入は検証中です。

Claude CodeとCodexは要約専用セッションを管理します。他の実行先は毎回独立して生成し、要約本文と成功日時を保存します。要約セッションIDを指定して再開することはできません。Cursorは生成時にモデル指定が必要で、SDKの[任意導入](linux-release.md#cursorで会話や通知を要約する場合)と専用認証を使います。AGYの実行にはLinuxのbubblewrapが必要です。モデル候補を取得できなくても、保存済みモデルは使用できます。Copilotの一覧はCLI 0.0.362の公開定義を基にした参考候補で、現在の契約での利用可否とeffortは未取得です。

実行先を追加しても、元の会話の取得やターン終了の対応範囲は増えません。原典と同じ画面・操作を使い、作業ペインには生成用の指示を送りません。

### ターン終了時の会話要約

同じLinuxサーバーへの通常接続で、［設定］の要約エージェントを選び、［ターン終了後に要約を自動更新］をオンにします。設定はサーバーで共有・保存され、ブラウザーを閉じても有効です。初期値はオフです。自動生成はモデルの利用を増やします。

Claude Codeは下の親フック、Codexは既存の完了確認を使い、同じ会話と実行の終了を確認してから要約を更新します。既存の要約と追加の会話を使い、作業中の会話へ指示を送ることはありません。解除や要約設定の変更は処理中の生成も失効させ、保存済みの要約は残します。通知用の一言を生成する設定は別です。

## 設定

同じマシンで `sodactl` がエージェントを起動するペインの PATH にあることを確認してください。下の `hooks` 配列は既存項目と併せて追加できます。設定の書き換えは利用者が行います。

### Claude Code

ユーザー設定の `~/.claude/settings.json` の例です。引数を分けたコマンドフックを登録します。[Claude Code のフック仕様](https://code.claude.com/docs/en/hooks)

```json
{
  "hooks": {
    "SessionStart": [
      {
        "matcher": "startup|resume|clear|compact|fork",
        "hooks": [
          {"type": "command", "command": "sodactl", "args": ["agent", "report-hook", "--engine", "claude"]}
        ]
      }
    ],
    "SessionEnd": [
      {
        "hooks": [
          {"type": "command", "command": "sodactl", "args": ["agent", "report-hook", "--engine", "claude"]}
        ]
      }
    ],
    "Notification": [
      {
        "matcher": "idle_prompt",
        "hooks": [
          {"type": "command", "command": "sodactl", "args": ["agent", "report-hook", "--engine", "claude"]}
        ]
      }
    ],
    "UserPromptSubmit": [
      {
        "hooks": [
          {"type": "command", "command": "sodactl", "args": ["agent", "report-hook", "--engine", "claude"]}
        ]
      }
    ],
    "Stop": [
      {
        "hooks": [
          {"type": "command", "command": "sodactl", "args": ["agent", "report-hook", "--engine", "claude"]}
        ]
      }
    ],
    "SubagentStart": [
      {
        "hooks": [
          {"type": "command", "command": "sodactl", "args": ["agent", "report-hook", "--engine", "claude"]}
        ]
      }
    ],
    "SubagentStop": [
      {
        "hooks": [
          {"type": "command", "command": "sodactl", "args": ["agent", "report-hook", "--engine", "claude"]}
        ]
      }
    ]
  }
}
```

自動の会話要約では、親エージェントの `UserPromptSubmit` と `Stop` に同じ `prompt_id` があり、同じ会話・ペインの実行・前面の担当を確認できた場合に完了を確認します。`SubagentStop` は子の終了用です。`prompt_id` を出さない Claude Code では自動更新は成立せず、通常の入力待ち通知や手動要約は引き続き使えます。ユーザーによる中断や `StopFailure` はこの自動完了に含まれません。既にフックを登録している場合は親の `Stop` を追加してください。

### Codex

ユーザーの `$CODEX_HOME/hooks.json`、未設定の場合は `~/.codex/hooks.json` の例です。設定を追加したら Codex の `/hooks` で、定義を確認して信頼します。[Codex のフック仕様](https://learn.chatgpt.com/docs/hooks)

```json
{
  "hooks": {
    "SessionStart": [
      {
        "matcher": "startup|resume|clear|compact|fork",
        "hooks": [
          {"type": "command", "command": "sodactl agent report-hook --engine codex"}
        ]
      }
    ],
    "UserPromptSubmit": [
      {
        "hooks": [
          {"type": "command", "command": "sodactl agent report-hook --engine codex"}
        ]
      }
    ],
    "Stop": [
      {
        "hooks": [
          {"type": "command", "command": "sodactl agent report-hook --engine codex; printf '{}\\n'"}
        ]
      }
    ],
    "SessionEnd": [
      {
        "hooks": [
          {"type": "command", "command": "sodactl agent report-hook --engine codex"}
        ]
      }
    ]
  }
}
```

### Antigravity CLI（AGY）

採用Vueの候補画面で、設定の「エージェント連携」のAntigravity CLIから導入・解除できます。同じLinuxサーバーへの通常接続が対象です。サーバーのHOMEにある `~/.gemini/config/hooks.json` の `sodashitsu.SessionStart` に次の項目を登録します。ペインのPATHでは同じ配布物の `sodactl` を使ってください。

```json
{"sodashitsu":{"SessionStart":[{"type":"command","command":"sodactl agent report-hook --engine agy"}]}}
```

無関係な名前空間・イベント・項目は保持し、解除はこの項目だけを取り除きます。`sodashitsu.enabled` が `false` の場合は無効のまま保持し、導入を拒否します。既にある項目の解除は可能です。「導入済み」は登録の存在を示し、フックの実際の発火を保証しません。不明な同名コマンドや重複、読めない設定を推測して修復しません。設定は256KiBまでです。[AGYのフック仕様](https://antigravity.google/docs/hooks/)

開始フックの `conversationId` にUUIDが必要です。報告元の祖先にいる実際のAGYプロセスとペインの前面を確認して受理します。終了・前面の喪失を確認すると現在の報告を退役し、以後は新しい開始報告が必要です。画面の会話購読中は約1秒ごとにこの失効を確認します。判定できない一時的な観測失敗だけでは報告を消しません。

会話と履歴は `~/.gemini/antigravity-cli/brain/<会話UUID>/.system_generated/logs/transcript.jsonl` の `USER_INPUT` と `PLANNER_RESPONSE` を読みます。履歴からの再開は固定の `agy --conversation <会話UUID>` です。記録は読み取り専用です。期間の数値とツール内訳は[利用分析](agent-usage.md)で確認できます。AGYのターン終了による自動要約、利用枠・ステータスライン・forkは別の対応範囲です。

実際の前面のAGYが単独の `--conversation <会話UUID>` で起動した場合は、その実行体で一度だけ会話を参照し、報告の根拠を `resume` と表示します。正規の開始フックは同じIDでも優先し、以後の引数で上書きしません。履歴からAGY自身を端末のルートとして直接起動した場合も、起動時に確保した所有プロセスの証拠を使って報告を確認します。この証拠から一般の端末入力やforkを許可しません。

直接起動した実行体の変更は、次の確定した担当観測で古い会話参照を失効させます。起動時の所有証拠を取得できなかった場合、その一回のフックは保留・再送せず受理しません。後の観測から正規の再開引数を確認できる場合は、引数に基づく参照を利用できます。

### Muse Code

採用Vueの候補画面で、設定の「エージェント連携」のMuse Codeから導入・解除できます。同じLinuxサーバーへの通常接続が対象です。サーバー起動時の絶対パスの `XDG_CONFIG_HOME/muse/settings.json`、未設定または空なら `~/.config/muse/settings.json` に次の開始フックを登録します。

```json
{"schema_version":1,"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"sodactl agent report-hook --engine muse","timeout":5}]}]}}
```

既存のモデル・管理フック・他イベントを保持し、解除はこのコマンドだけを取り除きます。未対応schema、重複や異なる同名コマンドは推測して修復しません。設定は256KiBまでです。結果が不明な場合は状態を読み直し、自動再送しません。「導入済み」は登録の存在で、発火の確認とは別です。[Museのフック仕様](https://meta-models.github.io/muse-code-sdk/next/guides/extend/hooks/)

Museはフックの環境を制限するため、操舵室のsocket・pane・run・capabilityがすべて欠落した開始報告だけ、同じユーザー・端末・sessionの実親プロセスから必要な4項目を読みます。最初の認識済みエージェントがMuseで、そのプロセスがジョブのリーダーの場合に限定します。部分的な環境は補わず、サーバーが実際の前面と現在runを確認して受理します。別プロセスグループのフックに対応しますが、別sessionのフックや内側の非leader Museは対応しません。

現在の会話IDは公式SessionStartのUUIDv7を使います。現在の前面プロセスが正規の `muse resume <UUID>` で起動された場合も、そのプロセスについて一度だけ会話参照を取り込み、後から届くフック報告を優先します。この参照から直接入力の許可は発行しません。終了・前面喪失後の報告退役はAGYと同じです。会話・履歴は `XDG_DATA_HOME/muse/sessions/YYYY/MM/DD/<UUID>/session.jsonl`、未設定または空なら `~/.local/share/muse/sessions/…` を使います。現行の年/月/日ディレクトリ内から同じUUIDの記録を上限付きで調べ、重複や探索途中の結果を選びません。分岐したUUIDの日付と保存日が異なる場合も、保存先のファイル名と会話streamを照合します。履歴の作業フォルダーは同じ会話の現行metadata、再開は固定の `muse resume <UUID>` です。記録は読み取り専用で、Museの自動要約・期間分析・利用枠には対応しません。

子の一覧では、確定したモデルと同じ子会話から取得したeffortを表示します。親子の所属と記録を照合し、effortは取得から30秒以内の確認済み値を再利用することがあります。既存メニューの「別ペインで相談（fork）」では、同じ場所か新しいworktreeへ会話を分岐します。新しい会話のID・同じ子プロセス・待機中の入力欄を確認できた場合にだけ、選択した最初の通知を送ります。Muse側の信頼確認は利用者が操作します。可視範囲に端末のソフト折返し（起動コマンドを含む）がある場合など、入力欄を検証できない状態では通知の送信が見送られます。送信結果が不明な場合、自動では分岐や入力を繰り返しません。

### GitHub Copilot CLI

`$COPILOT_HOME/hooks/soda-agent-report.json` に開始フックを登録します。`COPILOT_HOME` を設定していない場合は `~/.copilot/hooks/soda-agent-report.json` です。次はLinuxの例です。

```json
{
  "version": 1,
  "hooks": {
    "sessionStart": [
      {
        "type": "command",
        "bash": "sodactl agent report-hook --engine copilot",
        "timeoutSec": 10
      }
    ]
  }
}
```

Copilot CLIが渡す `session_id` または `sessionId` を使います。両方がある場合は、同じUUIDの文字列が必要です。開始時に動かす `sodactl` をCopilot CLIから見える `PATH` に入れてください。

起動直後にはフックが届かず、最初の入力後に届く場合があります。正規の `copilot --resume <UUID>` で起動した現在の前面プロセスからも、その個体について一度だけ会話参照を取得します。後から届く確認済みのフックを優先し、終了・前面交代後に古い引数から参照を復活させません。会話参照だけで入力は許可しません。

既存メニューの「別ペインで相談（fork）」から、同じ場所か新しいworktreeへ分岐できます。Copilot自身の分岐処理で新しい会話を作り、そのIDと作業フォルダーを確認して再開します。最初の通知は、新しい会話・同じ子プロセス・空の入力欄を確認できた場合にだけ送ります。信頼確認は利用者が操作します。未知のモデル表示、入力欄の取得不能、可視範囲のソフト折返しなどでは通知を見送ります。送信後の結果が不明な場合、自動で分岐や入力を繰り返しません。

### Grok CLI・Cursor Agent（候補画面）

候補の連携設定から親会話の開始フックを導入・解除できます。Grokはサーバーの `HOME/.grok/hooks/soda-agent-report.json` の `hooks.SessionStart` に入れ子のコマンドを、Cursorは `HOME/.cursor/hooks.json` の `hooks.sessionStart` に開始コマンド、`hooks.afterAgentResponse` に `sodactl agent report-hook --engine cursor --after` を登録します。新規設定には `version: 1` を出力します。有効な設定に開始コマンドだけがある場合は「更新が必要」となり、更新で利用量の報告を追加します。実行するコマンドは `sodactl agent report-hook --engine grok` または `--engine cursor` です。他のフックは保持し、内容を安全に識別できない場合は変更を拒否します。静的な導入済み表示は、実CLIでの発火・到達の確認を意味しません。

本文は、Grokではサーバーに設定した `GROK_HOME`（既定 `HOME/.grok`）の `sessions/<group>/<UUID>/chat_history.jsonl`、Cursorでは `CURSOR_DATA_DIR`（既定 `HOME/.cursor`）の `projects/<group>/agent-transcripts/<UUID>/<UUID>.jsonl` を読みます。CLIとサーバーで同じ保存先を使ってください。同じ会話を一意に確認できない場合や探索上限に達した場合は取得しません。Cursorの旧配置は読みません。

既存Vueの過去セッションでは「すべて」を選び、見出しやIDで検索して別ペインへ再開できます。再開先は現在の管理対象プロジェクトまたは基準ペインの起動場所です。記録に表示した作業場所を新しい起動許可には使いません。現在の会話IDを取得できても、利用量・ToDo・子エージェント・fork・完了通知の対応範囲は自動的には増えません。通常配布への切替と全体受入は検証中です。

## 追加入力の待機報告

Claude Codeは `idle_prompt` で入力待ちを報告します。応答から約60秒、キー入力やバックグラウンドの担当の稼働がない時に通知が届きます。操舵室は報告から15秒以内に直近の待機を使います。それを過ぎると、現在の会話の報告を候補に、同じ前面の担当と空の入力欄を確認した場合だけ指示を送ります。通常入力の受理、会話の開始・終了、`UserPromptSubmit`、ペイン停止で待機情報を取り消します。Codexでは、同じ会話・turnの `UserPromptSubmit` と公式 `Stop` がそろい、現行runの前面と空の入力欄が確認できると待機候補を使います。`stop_hook_active=true` は同じturnの待機を撤回します。再着信の判定に、同じ会話で最大256のturn IDを保持します。以降はその会話の追加入力を停止します。公式フックの通知本文や会話プロンプトは送信しません。 [Claude Codeの通知](https://code.claude.com/docs/en/hooks#notification) [CodexのStopフック](https://learn.chatgpt.com/docs/hooks#stop)

待機報告は端末を所有するサーバー内の確認に使う情報です。公式形式からの変換とローカル認証を検証しています。Claude CodeとCodexでは、この報告を接続先の拡張から同じ担当へ追加指示を送る処理で使います。Codex CLI 0.166.0で、`/hooks` と同じ信頼済み設定で動作を確認しました。Stopのコマンドは、Codexに空のJSONを返します。 [操作元の追加指示](operator-requests.md#同じ担当への追加指示)

## 報告を確認する

通常ログインのセッションCookieを使い、`POST /api/v1/agents/reported` に `application/json` で `workspace_id`、`pane_id`、`run_id` の完全な小文字UUIDを指定します。報告は同一サーバーで現在稼働中のrunに限り読み取れます。

| status | 結果 |
| --- | --- |
| `unreported` | 現在のrunで開始報告が届いていない。 |
| `reported` | `agent` に `engine`、`session_id`、開始・再開などの `source` がある。 |
| `ended` | 現在のrunで、その会話の終了報告を受け取った。 |

`unreported` または `ended` のとき `agent` は `null` です。次の開始報告が届くと `reported` に戻ります。古いrunは409、未ログインは401です。ペインが停止・削除されたりサーバーが再起動したりすると、以前の認証と報告は失効します。

### サブエージェントを確認する

同じCookieと対象を `POST /api/v1/agents/subagents` に送ります。子の開始が届くまでは `status` が `unreported`、`count` が `null` です。開始が届くと `reported` になり、すべての子の終了が届けば `count` は `0` になります。`agents` は開始を受け付けた順の `agent_id` と `agent_type` の一覧です。会話本文とファイルパスは送信しません。

最大256件を保持し、最初の64件を返します。65件以上を保持している間は `list_truncated` が `true` になります。上限に達した状態で新しい開始が届くと `count_incomplete` がその会話中 `true` のままになり、`count` は保持している件数を表します。同じrunの同じ会話を再開すると、報告を保持します。親会話が終了するか別の会話に切り替わると報告を初期化します。

子報告はClaude Codeに対応しています。HTTPの報告参照には、同じサーバーへの通常ログインが必要です。親報告と子一覧は合わせて4件まで同時に処理し、5件目には429を返します。期限は2秒です。

採用Vueの候補では、同じLinuxサーバーへ通常ログインし、対象ペインで `Ctrl+B`、続けて `Shift+S` を押すと既存の子一覧を開けます。Muse・Antigravity CLI・Copilotの子は、現在の親会話に対応する正式な記録から確認します。未取得や未知の状態を0件と表示しません。一覧の「終了した子」から、記録で確認した終了履歴を選べます。現在の件数が不明でも履歴を独立して確認できます。通常配布と全体受入は検証中です。

| 種類 | 子の会話に表示する内容 | 子自身の利用量 |
| --- | --- | --- |
| Muse | 親からの目的と、正式に結び付いた子が提出した公開結果 | 確認できた入力・出力・キャッシュ |
| Antigravity CLI | 親との所属を確認した子が、親宛てに送信を要求したメッセージ | 完了した子の記録にある数値 |
| Copilot | 終了履歴に対応する公開メッセージ。稼働中の本文は対象外 | 未対応 |

子の窓の「利用状況」は親の合計を流用しません。欠測は実測0と区別し、Museでキャッシュが不明な場合は通常入力も未取得のままです。親や子の記録の確認が取れなくなった場合は選び直します。これらの閲覧対応は、子への直接送信や会話の分岐への対応を意味しません。

フックはLinuxの標準入力パイプと `/proc/self/fd` を使い、標準入力からソケットまで500msで処理を打ち切ります。入力は通常32KiBまで、Claude Codeの `SubagentStop`・親の `Stop` とCodexの `Stop` は128KiBまでです。正規のフックコマンドは処理結果にかかわらず無出力・終了0で、会話や画面へメッセージを書きません。フックへの一般ログイン情報は不要です。

報告は現在のペインから届いた情報で、同じOSアカウントで認証材を読めるプログラムも同じrunの情報を送れます。AGYの開始では実際の前面にいるAGY祖先も照合し、確認できない報告で現在の会話を置き換えません。これは提供元のプログラムの真正性や、入力を受け付けられる状態を保証するものではありません。異なる会話の遅い終了は現在の報告を変えません。同じ会話IDを再利用した場合はサーバーで報告を確定した順になります。

`./scripts/smoke --subagent-reports` は公式形式を実CLIへ入力し、親と子の報告、二つの実ペイン、実Rustサーバー、通常ログイン、実ブリッジ、再起動を検証します。Claude CodeとCodexの実アカウントを使ったフック発火や、画面上の表示は未検証です。

### 現在の会話の本文を読む

通常ログインの `/api/v1/ws`、またはSSH接続先の現在のTerminalClientで `agent_conversation` を呼びます。`params` に `workspace_id`、`pane_id`、`run_id` と、開始報告の種類を `kind`、会話IDを `session_id` に指定します。種類は `claude`、`codex`、`copilot`、`agy`、`muse`、`grok`、`cursor` です。記録はペインを動かしているサーバーで読みます。

Copilot CLIでは、実行先サーバーに設定した絶対パスの `COPILOT_HOME`、またはサーバーの `$HOME/.copilot` を使います。その下の `session-state/<会話UUID>/events.jsonl` の開始イベントを照合し、現在の主会話の発言を読みます。 `COPILOT_HOME` を使うときは、Copilot CLIとサーバーに同じ場所を設定してください。 同じ記録を使うトークン、AICとプレミアム回数の取得方法は [現在のペインの利用状況](agent-usage.md) にあります。

返信の `messages` は古い順で、各行は `id`、`role`、`text`、記録にある場合は `at` を持ちます。`next` があるときは、その値を `params.cursor` に入れて次のページを読みます。`next` が `null` になった後で追記を確認するときは、そのページの `end` を `params.cursor` に入れます。書き込み途中の最終行は改行を待ってから返ります。一部を読み飛ばした場合や本文を切り詰めた場合は `partial` が `true` です。

一回につき抽出後100件、読取り窓1MiB、過大な一行の探索は16MiBまでです。本文は1件8192 UTF-16コード単位までで、枠に収まるところでページを区切ります。実ファイルの上限は2GiBです。同時読取りは1接続につき1件、サーバー全体では利用状況のHTTPと合わせて2件で、期限は4秒です。

`agent_changed` が返った場合は現在のrunと会話報告を確かめ、カーソルを省略して読み直します。`agent_not_found` は現在の報告または対象の記録が無い場合、`capacity` は読取り枠が埋まっている場合です。サーバーは種類と会話IDの組を現在の報告と照合して記録を選びます。

### 過去の会話を探して再開する

通常ログインの `/api/v1/ws` または現在選択中のSSH接続先で `agent_sessions` を呼びます。 `params` の `kind` に `claude`、`codex`、`copilot`、`agy`、`muse`、`grok`、`cursor`、`query` に見出し、作業フォルダー、会話IDなどの一部、`limit` に1〜200を指定できます。すべて省略でき、件数の既定は100です。

結果の `sessions` は更新時刻の新しい順です。各行に `kind`、`session_id`、`title`、`cwd`、Unixミリ秒の `updated_at` があります。 `cwd` は記録に無い場合に `null` です。見出しは最初の利用者発言を150 UTF-16単位まで表示し、発言を取得できない場合はIDの先頭8文字を返します。検索は大文字と小文字を区別しません。最新の候補300件までの先頭を参照し、件数・探索・WebSocketの応答枠で省略があるときは `partial` を返します。読み込んだ一覧を最大5秒再利用します。

`agent_resume` には、一覧の `kind` と `session_id`、基準ペインの `workspace_id`、`pane_id`、`run_id` を指定します。設定済みのプロジェクトを優先し、未設定の場合は基準ペインの起動ディレクトリーを使います。端末内の `cd` で移動した作業先を指定するには、プロジェクトを設定します。成立すると、応答の `workspace_id`、`tab_id`、`pane_id`、`run_id` に新しく起動したペインの識別子が入ります。

記録が見つからない場合は `agent_not_found`、記録・基準run・作業先が変更された場合は `agent_changed`、エンジンを起動できない場合は `agent_start_failed` です。構造保存後に起動が成立しなかったペインは停止状態で残ります。起動が確定した後に応答が失われた場合は、ペインの状態を読み直して成立を確認できます。

一覧と再開は一接続で合わせて一件を受け付けます。キャッシュの更新は一件、記録の物理読取りは利用状況・現会話の閲覧と合わせて二件です。再開は担当の起動と共用で全体二件です。期限・容量・接続の失効時は、既に所有した読取りや起動の結果が確定するまでその枠を保持します。

### 現在の会話を転送用に書き出す

通常ログインまたは選択中のSSH接続先で `work_export_start` を呼びます。現在の `workspace_id`、`pane_id`、`run_id`、`kind`、UUIDの `session_id` を指定します。Claude CodeとCodexの主会話に対応します。実ファイル32MiBまでの完結したJSONL行を固定し、結果の `id` と `meta.bytes`、`meta.sha256` を返します。

同じWebSocketで `work_export_read` に `id` とバイト単位の `offset` を送ります。結果の `data` を標準base64から戻し、そのバイト数だけ位置を進めます。一片は最大64KiBです。終端では `done` が立ち、終端の位置で再要求すると空の完了片になります。片を順に連結し、開始結果のサイズとSHA-256に照合できます。同じ位置の再取得で同じデータが返ります。

Claudeでは同じプロジェクトの対象Markdownメモを、最大32件、各64KiB、総計512KiBまで含めます。開始時の `meta.memories` に名前とバイト数が入ります。それぞれの本文には片の読取りに `memory` とその名前を加えます。 `meta.warnings` には書込み途中の行を除いた `incomplete_tail`、メモの上限 `memory_limit`、読めないメモ `memory_unreadable`、Codexの全体メモを除外した `codex_global_memory_excluded` が入る場合があります。

開始した同じ接続で、送信元のrunと報告が変わらない間は最長5分間読めます。同時4件まで保持します。処理中の要求は一接続につき一件、片の要求は一接続につき毎秒64件までです。開始の要求期限は10秒、片は4秒です。 `capacity` が返った片は間隔を置いて同じ位置を要求できます。 `transfer_timeout` は要求の期限切れ、`agent_not_found` は対象の記録・転送が無い場合や、別の接続または5分の期限が切れた転送、`agent_changed` は送信元の変更です。接続し直した場合は開始からやり直します。

スナップショットはサーバーの私有状態ディレクトリー上の匿名FDに置きます。この機能はLinuxと匿名一時ファイルを作成できるファイルシステムを使います。現在の書き出し結果は転送元の記録やエージェントの実行状態を変更しません。

## 別の作業先への会話の受け取り

受け取り先は作成専用のディレクトリー公開に対応するLinux GNUビルドとファイルシステムを使います。非GNUのLinuxビルドは開始要求に `transfer_unsupported` を返します。受け取り先サーバーで作業先PJを設定し、書き出し側と受け取り側にそれぞれ認証済みWebSocketを開きます。受け取り先がSSHなら、その接続先を選んでからWebSocketを開きます。操作の途中で接続先を切り替えた場合は、開始した側の受け取りIDを再利用できません。

1. 書き出し応答の `meta` を変更せず、受け取り側で `work_import_start` に `{workspace_id, expected_folder, meta}` を送ります。 `expected_folder` は受け取り先の設定済みPJのパスです。応答の `id` と `directory` を保存します。
2. `work_import_chunk` に `{id, offset, data}` を送ります。本体、次に開始メタデータに並ぶ順でメモを送ります。メモは `memory` に宣言された名前を入れ、各資源の位置は0から始めます。 `data` は書き出し側で得た最大64KiBの標準base64です。長さ0のメモは片を送りません。次の要求では応答の `offset` を使います。
3. 全片を送ったら `work_import_finish` に同じ `id` を送ります。成功時は `directory` が返ります。完成先は `.soda/agent-memory/<元ペインUUID>/handoff-<受領UUID>/` です。 `transcript.jsonl`、 `SODASHITSU-HANDOFF.md` と宣言済みメモがまとまって公開されます。元の記録と既存の完成物を上書きせず、会話記録の生のバイト列とSHA-256を保ちます。

開始が受理されてからの転送期限は5分で、開始・片・完了を待つ個別の期限は各10秒・4秒・30秒です。書き出しと受け取りはサーバーごとに合計4件までです。上限内の受取り片の入力を形式検査で拒否した場合は、元の接続から正しい位置で続けられます。実際の書込みに失敗した場合は、そのIDで続けられません。

完了応答を失った場合、または `transfer_result_unknown`、 `transfer_sync_unknown` を受けた場合は、同じ接続先とPJを選び直し、開始応答で確保した相対 `directory` の `SODASHITSU-HANDOFF.md` を既存のPJファイルの読取りで開けます。 `transfer_sync_unknown` は配置の成立を確認し、その後の同期確認に失敗した場合です。開始から自動でやり直すと受け取りが重複するため、保存先の確認を先に行います。

### 受領した会話を標準履歴に登録する

アーカイブ保存後に、受け取り側の認証済みWebSocketで `work_import_install` に `{workspace_id, expected_folder, receipt_id, meta}` を送ります。`receipt_id` は受け取り開始時の `id`、`meta` は書き出し応答のメタデータです。受け取り時と同じPJを設定した接続先を選びます。要求は16KiB、待機は30秒までです。登録はサーバーごとに同時に1件までで、書き出し・受け取りと共通の4件枠も使います。

`installed` の応答には `directory`、`native_path`、受け取り側で再開に使える引数配列 `resume_argv` が含まれます。配列の最後の引数には、受領フォルダー内の案内とメモを読む指示が入ります。登録だけではエージェントは起動しません。会話を一覧から選ぶ場合は、受け取り側の `agent_sessions` で会話IDとPJを照合した後、別途 `agent_resume` を使えます。

既存の会話IDは `existing` を返します。履歴先が書込み不可の場合や、変換後のCodexの先頭行が既存の64KiBの読取り枠を超える場合は、`unavailable` を返します。いずれの場合も `directory` のアーカイブから会話を確認できます。登録時は、設定されたPJパスの各階層をリンクを辿らずに確認します。新しい標準履歴の作業フォルダー欄を書き換え、受領原文・メモ・既存の履歴を保持します。

登録応答を失った場合、または `transfer_result_unknown` や `transfer_sync_unknown` を受けた場合は、同じ接続先を選び直して `agent_sessions` で会話IDとPJを確認します。受領アーカイブは登録とは独立して読めます。

### CLIで会話を引き継ぐ

`sodactl work handoff` はAの現在のペインの会話を、Aで選んだマシンBの設定済みPJへ送ります。Aにログインした `SODA_SESSION`、現在のworkspace・pane・runのUUID、BのマシンとworkspaceのUUIDを使います。マシンの一覧には `sodactl machine list`、選択先のworkspaceの確認には `sodactl state --machine UUID` を使えます。

```sh
sodactl work handoff --url "$SODA_URL" \
  --workspace "$SOURCE_WORKSPACE" --pane "$SOURCE_PANE" --run "$SOURCE_RUN" \
  --machine "$TARGET_MACHINE" --target-workspace "$TARGET_WORKSPACE"
```

確認済みHTTPSまたはループバックHTTPを使います。独自CAを使うHTTPSでは `--ca-file` に絶対パスを指定できます。Bの標準履歴登録はGNU Linuxが対象です。

終了コード0のJSONは `installed`、`existing`、`unavailable` のいずれかです。どの場合も `directory` がBの受領場所で、`installed` では `native_path` と案内付きの `resume_argv` も得られます。`warnings` は書き出し時に元記録について返った情報です。エージェントを再開するときは、Bで案内を確認してから別操作で起動します。

エラーは入力2、認証3、その他1です。受領IDを得た後に中断した場合は、1行のJSONに対象と `receipt_id`、`directory`、失敗した `stage`、`archive_status` と `install_status` を返します。`unknown` は公開の成否が不明、`sync_unknown` は配置済みで同期が不明、`confirmed` はアーカイブを確認済みです。同じBの同じPJを選び直し、アーカイブの案内と会話IDで履歴を確認できます。

## エージェント連携の状態を確認する

通常ログイン後、接続先サーバーの静的な状態を確認できます。独自 CA の HTTPS では `--ca-file` に CA ファイルの絶対パスを指定します。

```sh
sodactl agent integrations --url "$SODA_URL"
sodactl agent integrations --url "$SODA_URL" --json
```

`--json` は `agents` の下に `claude`、`codex`、`copilot`、`agy`、`muse`、`grok`、`cursor` を返します。`cli` は `detected`（あり）、`not_detected`（なし）、`unknown`（不明）、`hook` は `installed`（導入済み）、`needs_update`（更新が必要）、`not_installed`（未導入）、`unknown`（不明）です。不明の行があっても確認自体は成功します。

CLI はサーバー起動時の PATH で静的に探します。フックはサーバーが参照するユーザー設定、Claude の `CLAUDE_CONFIG_DIR/settings.json`、Codex の `CODEX_HOME/hooks.json`、Copilot の `COPILOT_HOME/hooks/soda-agent-report.json` を調べます。各変数が未設定または空の場合は HOME の `.claude`、`.codex`、`.copilot` を使います。設定や更新は上記の各エージェントの手動手順に従ってください。個別ペインの PATH、プロジェクトや管理者の設定、信頼承認、実際の発火や報告の認証・到達は確認しません。

AGYの静的確認は同じHOMEの `.gemini/config/hooks.json` を読みます。候補の設定画面の導入・解除では、この固定ファイルを現在の内容と照合して書き換えます。変更の結果が不明な場合は状態を読み直してください。通常配布への切替と全体受入は検証中です。
