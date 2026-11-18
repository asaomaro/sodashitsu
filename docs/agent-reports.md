# Claude Code と Codex の会話報告

Linux で操舵室のペインから起動した Claude Code と Codex は、公式の開始・終了フックを使って会話IDを操舵室へ報告できます。ペインが稼働している間、通常ログインの HTTP からその実行の報告を確認できます。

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

## 報告を確認する

通常ログインのセッションCookieを使い、`POST /api/v1/agents/reported` に `application/json` で `workspace_id`、`pane_id`、`run_id` の完全な小文字UUIDを指定します。報告は同一サーバーで現在稼働中のrunに限り読み取れます。

| status | 結果 |
| --- | --- |
| `unreported` | 現在のrunで開始報告が届いていない。 |
| `reported` | `agent` に `engine`、`session_id`、開始・再開などの `source` がある。 |
| `ended` | 現在のrunで、その会話の終了報告を受け取った。 |

`unreported` または `ended` のとき `agent` は `null` です。次の開始報告が届くと `reported` に戻ります。古いrunは409、未ログインは401です。ペインが停止・削除されたりサーバーが再起動したりすると、以前の認証と報告は失効します。

フックはLinuxの標準入力パイプと `/proc/self/fd` を使い、標準入力からソケットまで500msで処理を打ち切ります。正規のフックコマンドは処理結果にかかわらず無出力・終了0で、会話や画面へメッセージを書きません。会話IDの参照には通常ログインが必要です。フックへの一般ログイン情報は不要です。

報告は現在のペインから届いた情報です。同じOSアカウントで認証材を読めるプログラムも同じrunの情報を送れるため、エンジンの身元、前面で動いているか、操作を受け付けられるかの判断には使いません。異なる会話の遅い終了は現在の報告を変えません。同じ会話IDを再利用した場合はサーバーで報告を確定した順になります。

`./scripts/smoke --agent-reports` は公式形式を実CLIへ入力し、二つの実ペイン、実Rustサーバー、通常ログイン、実ブリッジ、再起動を検証します。Claude CodeとCodexの実アカウントや設定導入後の動作は、この検証の範囲外です。
