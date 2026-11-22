# 調査 · Claude CodeとCodexの専用会話要約

TypeScriptの固定比較は `/workspaces/sodashitsu-main-live-assistant-agents` の `176b20258b2082fa92b70abebc07e08e3023caef`。

## F1 · 公開管理入口・既存の要約仕様

`packages/server/src/surface/methods/conversation.ts:19–28` は生成とキャッシュ取得を分ける。 `packages/server/src/conversation/SummaryService.ts:228–271,326–393` は、同一元会話・同一モデル設定で既読位置が合う場合に保存を再利用する。専用セッションIDが明示された実行は前回キャッシュを引き継がず、選んだ専用セッションへ入力する。引用データには前回の要約と役割付きの会話を入れ、日本語の要約指示と分離する。現在読み取れる末尾に加え、既読範囲に欠落があるかを結果に反映する。既存Rustの `agent_summary` がその判定と原子的キャッシュを受け入れ済み（`9e2f0faf`）。 `runtime/ws/conversation.rs` は接続・run・会話報告の検査、返信バイト列と最初の書込みのモデルになる。

## F2 · CLIの引数・設定・出力

固定の `SummaryService.ts:188–207,468–568,625–691` はClaudeのツール無効、空MCP、フック無効とJSON出力を指定する。Codexは状態配下の専用ホームへ、256KiBまでの認証と許可されたモデル・プロバイダー設定を取り込む。web検索無効、承認なし、read-only。CLIは専用作業ディレクトリで非対話実行し、収集済み本文は標準入力を使う。CodexはJSONLと `--output-last-message`、ClaudeはJSONの `result` と `session_id` を読む。モデル非対応とその他CLI失敗を定型エラーにする。両CLIの引数の基本形をローカルのコマンド `claude --help` と `codex exec --help` でも観測した。実アカウントのモデルへの送信はこの調査に含めていない。

`packages/protocol/src/desktopAssistant.ts:88–110` の努力設定はClaudeが `--effort`、Codexが `-c model_reasoning_effort="..."`。GPT系モデル名の小文字化は `SummaryService.ts:230–234,475–476`。固定の肯定・否定入力は `SummaryService.test.ts` と現在のRustの会話キャッシュ試験にある。

## F3 · 専用セッションの発行、排他、再利用

固定の `SummaryService.ts:165–186,236–260` は専用セッションの発行台帳を最大300件・64KiBで読む。元の作業会話、現在他のペインで使う専用候補、未発行・別エンジンのIDを拒否し、同じ専用セッションの同時使用を防ぐ。Codex専用ホームの継続は発行済みのIDを実行に使うために必要。Rustの新規インストール用の閉じた型と原子的なストアを追加する。既存の認証と通常会話のパスは実際の状態・報告から照合する。

## F4 · 終了まで保持する枠

固定の `SummaryService.ts:570–623` は120秒、stdout 512KiB、stderr末尾16KiB、終了を待つ。Sodashitsuの連携環境と元のCLIセッション環境を子に引き継がない。`crates/server/src/runtime/child_group.rs` は親をreapする前にプロセスグループを止め、PID再利用と区別する。 `runtime/project_exec/process.rs` は既存 `sodashitsu_persist::operation::Context` と非ブロッキングstdout/stderrの例。 `runtime/git_history/diff.rs:34–62` の封印済みmemfdは、有界な要約入力を通常ファイルに保存せずstdinで渡せる。

`runtime/agent_summary/jobs.rs` の `Plan::Generate(Input)` は実会話のスコープと枠を持つ。子の実行を予約所有者に採用させてから実際に開始する必要がある。子の終了前に生成の返答用futureだけが捨てられても、グループと読取りを回収するまでは予約を維持する。固定ファイルとプロセススタブ、実管理WSと別の有効なWSを使って各境界を試せる。
