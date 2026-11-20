# 会話とサブエージェントの報告

Linux で操舵室のペインから起動した Claude Code と Codex は、公式の開始・終了フックを使って会話IDを操舵室へ報告できます。Claude Code は、現在報告されている会話のサブエージェントの開始・終了も報告できます。ペインが稼働している間、通常ログインの HTTP からその実行の報告を確認できます。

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

フックはLinuxの標準入力パイプと `/proc/self/fd` を使い、標準入力からソケットまで500msで処理を打ち切ります。入力は通常32KiBまで、Claude Codeの `SubagentStop` とCodexの `Stop` は128KiBまでです。正規のフックコマンドは処理結果にかかわらず無出力・終了0で、会話や画面へメッセージを書きません。フックへの一般ログイン情報は不要です。

報告は現在のペインから届いた情報です。同じOSアカウントで認証材を読めるプログラムも同じrunの情報を送れるため、エンジンの身元や、前面で動いていて操作を受け付けられるかを独立に確かめる仕組みではありません。異なる会話の遅い終了は現在の報告を変えません。同じ会話IDを再利用した場合はサーバーで報告を確定した順になります。

`./scripts/smoke --subagent-reports` は公式形式を実CLIへ入力し、親と子の報告、二つの実ペイン、実Rustサーバー、通常ログイン、実ブリッジ、再起動を検証します。Claude CodeとCodexの実アカウントを使ったフック発火や、画面上の表示は未検証です。

### 現在の会話の本文を読む

通常ログインの `/api/v1/ws`、またはSSH接続先の現在のTerminalClientで `agent_conversation` を呼びます。`params` に `workspace_id`、`pane_id`、`run_id` と、開始報告の種類を `kind`、会話IDを `session_id` に指定します。Claude CodeとCodexに対応します。記録はペインを動かしているサーバーで読みます。

返信の `messages` は古い順で、各行は `id`、`role`、`text`、記録にある場合は `at` を持ちます。`next` があるときは、その値を `params.cursor` に入れて次のページを読みます。`next` が `null` になった後で追記を確認するときは、そのページの `end` を `params.cursor` に入れます。書き込み途中の最終行は改行を待ってから返ります。一部を読み飛ばした場合や本文を切り詰めた場合は `partial` が `true` です。

一回につき抽出後100件、読取り窓1MiB、過大な一行の探索は16MiBまでです。本文は1件8192 UTF-16コード単位までで、枠に収まるところでページを区切ります。実ファイルの上限は2GiBです。同時読取りは1接続につき1件、サーバー全体では利用状況のHTTPと合わせて2件で、期限は4秒です。

`agent_changed` が返った場合は現在のrunと会話報告を確かめ、カーソルを省略して読み直します。`agent_not_found` は現在の報告または対象の記録が無い場合、`capacity` は読取り枠が埋まっている場合です。サーバーは種類と会話IDの組を現在の報告と照合して記録を選びます。

### 過去の会話を探して再開する

通常ログインの `/api/v1/ws` または現在選択中のSSH接続先で `agent_sessions` を呼びます。 `params` の `kind` に `claude` または `codex`、`query` に見出し、作業フォルダー、会話IDなどの一部、`limit` に1〜200を指定できます。すべて省略でき、件数の既定は100です。

結果の `sessions` は更新時刻の新しい順です。各行に `kind`、`session_id`、`title`、`cwd`、Unixミリ秒の `updated_at` があります。 `cwd` は記録に無い場合に `null` です。見出しは最初の利用者発言を150 UTF-16単位まで表示し、発言を取得できない場合はIDの先頭8文字を返します。検索は大文字と小文字を区別しません。最新の候補300件までの先頭を参照し、件数・探索・WebSocketの応答枠で省略があるときは `partial` を返します。読み込んだ一覧を最大5秒再利用します。

`agent_resume` には、一覧の `kind` と `session_id`、基準ペインの `workspace_id`、`pane_id`、`run_id` を指定します。設定済みのプロジェクトを優先し、未設定の場合は基準ペインの起動ディレクトリーを使います。端末内の `cd` で移動した作業先を指定するには、プロジェクトを設定します。成立すると、応答の `workspace_id`、`tab_id`、`pane_id`、`run_id` に新しく起動したペインの識別子が入ります。

記録が見つからない場合は `agent_not_found`、記録・基準run・作業先が変更された場合は `agent_changed`、エンジンを起動できない場合は `agent_start_failed` です。構造保存後に起動が成立しなかったペインは停止状態で残ります。起動が確定した後に応答が失われた場合は、ペインの状態を読み直して成立を確認できます。

一覧と再開は一接続で合わせて一件を受け付けます。キャッシュの更新は一件、記録の物理読取りは利用状況・現会話の閲覧と合わせて二件です。再開は担当の起動と共用で全体二件です。期限・容量・接続の失効時は、既に所有した読取りや起動の結果が確定するまでその枠を保持します。
