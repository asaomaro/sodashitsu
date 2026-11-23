# 調査 · 担当のCLI読取り

## A1 · 固定TypeScriptの通常CLI

固定 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/cli/src/commands/agent.ts::runAgentGet` は認証済み `hello` から選んだ担当を返す。`commands/agentUsage.ts::runAgentUsage` は認証して対象を選び、サーバーに集計を依頼する。本作業のRust CLIも認証と対象を確定し、集計・担当の判定はサーバーの実装を使う。現行の完全な対象IDとJSONは [A2](#a2--現行の読取りapi) を出所にする。

## A2 · 現行の読取りAPI

`crates/server/src/runtime/http/agents.rs` は通常ログインから `POST /api/v1/agents/observe|usage|subagents` を提供する。同一の `sodashitsu_agent_observation::Request` がワークスペース、ペイン、runの完全なUUIDを扱う。観測用 `Reply` は4096バイト上限のparseと対象を提供する。利用量の `crates/protocol/src/agent_usage.rs::Reading` は8192バイト、サブエージェントのHTTP応答は24 KiBに制限する。応答はversion 1と要求に対応する3つのIDを返す。拒否は通常の認証、使用するスコープと実行を検証した結果。[担当](../../../docs/agent-observation.md) [利用状況](../../../docs/agent-usage.md)

## A3 · 候補のCLIと検証

`crates/sodactl/src/main.rs` の現行の `agent` 入口はLinuxペイン内の `report-hook`。外側の通常管理CLIは `crates/sodactl/src/client.rs` がURLとCA、認証セッション、応答バイト上限とJSON形式を検証する。`scripts/smoke_agent_observation_runtime.py` の隔離実PTYで観測を確認できる。利用量とサブエージェントは既存実fixtureのホスト上の試験記録とペイン内report-hookを使う。実アカウントや実モデルには接続しない。
