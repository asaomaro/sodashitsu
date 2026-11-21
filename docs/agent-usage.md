# 現在のペインの利用状況

LinuxのRustサーバーで、通常ログインのCookieを使う `POST /api/v1/agents/usage` から、現在のClaude Code・Codex・GitHub Copilot CLIの会話で観測できた利用量を取得できます。リクエストは `Content-Type: application/json` と現行のワークスペース、ペイン、runの完全なIDを使います。

```json
{"workspace_id":"0452ef55-ed70-4f22-9fd7-0c2b457f8f2e","pane_id":"b968dff2-ec10-4c20-8e91-ae553a22111c","run_id":"34ea47d7-caad-4239-b464-c906359ef450"}
```

| 応答 | 条件 |
| --- | --- |
| `recorded` | 現在の報告に対応する記録から数値を取得した |
| `unreported` | 現在のペインで親会話がまだ報告されていない、または親会話の報告が終了した |
| `unavailable` | 対応する記録が見つからない、または安全に開けない |
| `not_recorded` | 読めた範囲に有効なトークン値がない |

`partial` が真の場合は上限、読めなかった記録、途中の行などで一部の情報が欠けています。行や数値の不足により値を取得できない項目は `null` です。条件が変わって参照した親会話が失効した場合は `409 agent_changed` を返すため、現行のペインで再取得できます。

通常ログインまたは選択済み機器のTerminalClient WebSocketでは、同じ引数を `agent_usage` に送ります。指定したペインが稼働するサーバーの記録を使い、要求IDに対応する `result` を返します。応答を準備するまでにrunまたは報告が変わると `agent_changed` が返ります。送信待ちの応答が物理書込み前に失効した場合は、その接続が結果を返さずに閉じることがあります。

## 数え方

Claude Codeは `basis: "transcript"` で、読み取った記録の応答IDを重複なく合計します。親の数値と関連するサブエージェントの数値は `breakdown` に分けて返します。記録から確認できた分を表します。

Codexは `basis: "cumulative"` で、最も新しい有効な `total_token_usage` を返します。通常入力からキャッシュ分を差し引き、出力内の推論は別欄で示します。記録にある直近の文脈トークンと窓の上限を使える場合は `context` で返します。

GitHub Copilot CLIは `basis: "transcript"` で、完結した `session.usage_record` の呼出しを合計します。通常入力からキャッシュ読み書きを差し引き、推論は独立した欄で返します。 `context` は直近の呼出しの入力トークンと窓、 `updated_at` は有効な記録の最新時刻を表すUnixミリ秒です。AICは正の累計を `credits` に、プレミアム回数は最後に記録された値を `premium_requests` に返します。どちらもペインの会話に記録された値です。

## 記録の場所と上限

Claude Codeはサーバー起動時のHOMEの `.claude/projects` および絶対パスの `CLAUDE_CONFIG_DIR` 以下の `projects` を参照します。Codexは絶対パスの `CODEX_HOME` またはHOMEの `.codex` 以下の `sessions` を参照し、記録の先頭にある会話IDを照合します。GitHub Copilot CLIは絶対パスの `COPILOT_HOME` またはHOMEの `.copilot` の `session-state/<会話UUID>/events.jsonl` を使い、先頭の開始イベントと現在の会話UUIDを照合します。サーバーと同じ実行ユーザーが所有し、他ユーザーが書き込めない物理ディレクトリと単一リンクの通常ファイルが対象です。

読み取りは要求時にだけ行います。会話表示と共有する物理読取り枠は同時2件で、各要求の期限は4秒です。同じWebSocketの会話・利用状況は合わせて1件ずつ処理します。Claudeの親は先頭2MiB、子は最大16件で各512KiB、Codexは先頭の会話ID確認と末尾2MiBを読みます。応答に会話ID、ログの場所、会話文を含めません。記録は読み取り専用です。集計対象はペインの会話です。

Copilotは先頭から4MiBずつ読み進めます。完結した1MiB以下の行を集計し、 `scanning` が真なら次の要求で残りを読みます。512MiBの読取り範囲に達すると `updates_stopped` と `partial` を返します。記録が交換・短縮された場合や、同サイズでファイルの更新時刻または検証印が変わった場合は、先頭から集計し直します。増えた同一ファイルはCopilotの追記を前提に、既読部分の先頭と読取り点直前の各4KiBを照合してから続けます。中間を書き換えて末尾も伸ばした場合、両方の検証範囲が同じなら既読の集計が残ります。同サイズの書き換えでも検証範囲と観測時刻が同じ場合は同様です。
