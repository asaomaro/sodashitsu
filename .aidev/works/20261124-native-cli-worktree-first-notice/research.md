# 調査 · CLIからworktree分岐先への最初の知らせを選ぶ

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/cli/src/commands/agentFork.ts` は `noteStatus` と理由を人向け表示とJSONに出す。`cliArgs.ts::parseAgentFork` は `--no-note` をworktreeに限定し、通常は最終の進捗を待つ。Rustでは開始接続を保持して明示した通知だけを送るため、通知のない既定を保つ。
- [Rustサーバーの設計](../20261124-native-agent-fork-worktree-notice/design.md) は `agent_fork_worktree_start.first_notice` の真偽値と `agent_fork_notice_status` の別照会を定義する。開始接続を切ったあとは通知を再開しない。PTYの書き込み状態は列挙型で、照会は判明した操作と子の組に限る。
- 既存のRust CLI は `crates/sodactl/src/agent_fork.rs::Options.parse` と `agent_fork/flow.rs::Options.execute` で通常管理の認証、現在の子、既存の `--timeout`、実行後の診断を扱う。同じWebSocketで一度だけ開始し、準備状況を350ミリ秒ごとに読む。 `DEFAULT_WAIT` は11分。
- `crates/management-client/src/agent_fork.rs` と `agent_fork/worktree.rs` の厳密なUUIDとタグの受理、`Socket.call` の一要求と期限の仕組みを使える。TUIも `worktree::start` を呼ぶ。 `scripts/smoke_agent_fork.py` が配布CLIの実Gitケースと、通常接続・実PTYによる通知ケースを持つ。
