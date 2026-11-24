# 調査 · 通常CLIのworktree分岐

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/cli/src/cliArgs.ts` は `agent fork TARGET --worktree BRANCH` を引数で指定する。`packages/cli/src/commands/agentFork.ts` は明示した枝を一度送信し、起動直後を返す設定と、子の結果まで待つ設定を分ける。
- Rustの `crates/sodactl/src/agent_fork.rs` は一意なUUIDの選択、通常管理接続、子の準備照会、準備の期限、結果の出力と終了コードを実装済み。切断時の開始再送はない。`crates/management-client/src/agent_fork.rs` の厳密な応答型を同じ場所の分岐と共用する。
- Rustのサーバーは通常管理WebSocketで `agent_fork_worktree_preview` と `agent_fork_worktree_start` を組にし、確認値を要求する。作成済みのパスがある結果と、作成の効果が不明で予定パスしか分からない結果を別に返す。共有状態の子の準備照会は同じ入口を使う。 [サーバー設計](../20261124-native-agent-fork-worktree-create/design.md)
