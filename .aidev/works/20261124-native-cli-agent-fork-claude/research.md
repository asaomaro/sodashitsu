# 調査 · CLI の会話分岐

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/cli/src/cliArgs.ts` の `parseAgentFork` はtargetを必須とし、`--no-wait`、`--timeout`、`--json` を受ける。`commands/agentFork.ts` は送信の応答と既定の起動状態待ちを分ける。`--timeout` は開始の送信が確定した後の待機に使い、時間切れでも分岐を再実行しない。
- 固定版の `agentTarget.ts` は完全ID、既存のエージェント名、一意のID接頭辞を照合する。Rustの通常CLIは `crates/sodactl/src/graph_reads.rs` の `IdSelector` と `current_terminal` を持つ。通常管理WSの現在構成から一意な端末とrunを取得する。名前の操作は、Rust側のエージェント名管理を扱う作業で結線する。
- `crates/sodactl/src/agent_keys.rs` は `machines::Server::connect`、`ws_client::Socket::connect`、`current_terminal` を使う。 `crates/management-client/src/lib.rs` の `Socket::call_with_start` は送信開始前の期限、応答待ち、リモートエラーを分け、既存の通常URLとTLS・環境変数の認証を変える必要はない。
- 現行Rustの通常管理 `agent_fork_start` は固定の引数のみを送信し、操作UUIDと子、確定・不明・取消を返す。 `agent_fork_status` は同じ操作と子で状態を確認する。CLIは元の現在runを送るだけで、会話UUIDやコマンドを持つ必要はない。
- 固定配布と実PTYの試験は `scripts/smoke_agent_fork.py` の子の準備処理、固定Claudeフィクスチャの入出力、関係のある別接続を使えば、実際に待っているかと、子の生成数を確認できる。
