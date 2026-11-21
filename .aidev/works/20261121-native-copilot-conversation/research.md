# 調査 · GitHub Copilot CLIの現在の会話

## 調査の問い

- 現行のCopilot CLIの開始通知と本文は、どのファイル・項目にあるか。
- Rust版の現在会話へ追加するとき、発行前の照合や入力・転送の判定はどこで行われるか。

## 判明した事実

旧版は固定コミット `176b20258b2082fa92b70abebc07e08e3023caef` のソースとfixtureを参照した。

- `packages/server/src/agent/AgentIntegrationInstaller.ts:290–302` は `hooks.sessionStart` に専用のコマンドを導入する。設定は `~/.copilot/hooks/soda-agent-report.json`。同版の `.aidev/works/20260923-other-agents-session-resume/research.md:84–96` は専用home、bashコマンドと2つのstdin形式を記録している。 `packages/server/assets/agent-hook-report.cjs:184–211` はJSONの `session_id` と `sessionId` を扱う。Rustの現行フックは `crates/sodactl/src/agent_hook.rs::linux::read_hook` でFIFOから期限付きで読み、 `pane_invocation` のrun資格で報告する。
- `packages/server/src/conversation/ExtraAgentRecords.ts:15–77,211–224,237–273` と `ConversationService.ts:103–108` が、Copilot記録の正確なパス、親子判定、本文、時刻を定めている。ルートは処理するサーバーの `COPILOT_HOME`、既定は `$HOME/.copilot`。 `session-state/<UUID>/events.jsonl` を開き、 `user.message` と `assistant.message` の `data.content` を採る。ルートまたは `data` の `parentToolCallId` が真であれば飛ばす。時刻は `timestamp`。既存の通常本文と外部リンク拒否のfixtureは `ExtraAgentRecords.test.ts:103–147`、開始行の `session.start.data.sessionId` は `packages/server/src/composeServer.copilotTerminalHistory.integration.test.ts:24` と `agent/CopilotTerminalHistory.test.ts:15`。Rustのルート内一致確認に後者の形式を使える。
- Rustの `crates/agent-usage/src/source.rs::Search` と `Record` は所有者・リンク・上限・デバイスとinodeを確認する。 `crates/persist/src/file.rs::ParentDir::open_child` はリンクをたどらない。 `ParentDir::entry_metadata` は前後に名前を再確認する。 `crates/agent-usage/src/source/conversation.rs::Sources::read_record` は同じファイルの固定読み取り、カーソルの改行境界、変更検知と発行前の名前照合を行う。 `crates/agent-usage/src/conversation.rs::page` は1MiBの窓、1ページ最大100件、未完結行を次の読取りに残す。入力と応答の上限は `crates/protocol/src/agent_conversation.rs` が定義する。
- `crates/server/src/runtime/agent_usage.rs::Broker::conversation` は現在報告のengine・sessionと比較する。 `crates/server/src/runtime/ws/conversation.rs::start/deliver` は既存のログインと選択スコープを使い、送信直前に `BindingScope::publish_report` でrun・報告・接続を照合する。同じUUIDがAとBに存在しても、Bの物理読取りはB側のブローカーに行く。実接続fixtureは `scripts/smoke_agent_conversation.py` と `scripts/smoke_agent_import.py::session_pair`。
- 現在の `agent_report::Engine` の文字列パーサーを、現在会話のほか `agent_transfer.rs::Start/Manifest`、 `agent_history.rs`、 `sodactl/src/handoff/target.rs` が共有している。 `agent_report.rs::Event::parse` と `Reports::apply` には入力待ちや担当入力のイベントもある。engineの報告を広げる変更では、これらの受付側にも既存の対応範囲を明示する必要がある。
- 親台帳T8.07は現在会話のサーバー・WSを受入済みとし、表示をT9・T13で扱っている。今回にも通常の会話読取り契約があり、Vueの会話画面の開発は親計画の表示工程に従う。

## 影響範囲と実現性

実行先のRust CLI、プロトコル、現在会話の記録選択・本文抽出、実経路テスト。既存の読取り境界とファイル保護を使える。現在の環境でCopilotの実アカウントを使う試験は計画していない。固定版と同じ開始通知・記録を隔離PTYから処理して、AとBの実サーバーとOpenSSH、loopbackの通常ログインを確認できる。

## 実装アンカー

- A1 · `crates/protocol/src/agent_report.rs::Engine/Event/Reports`、同 `agent_conversation.rs::Request`、 `crates/sodactl/src/agent_hook.rs::parse_hook`。
- A2 · `crates/agent-usage/src/source.rs::Sources/Search/Record`、同 `source/conversation.rs::with_conversation_record`、 `conversation.rs::message_text/page`。
- A3 · `crates/server/src/runtime/ws/conversation.rs::deliver` と `runtime/agent_usage.rs::Broker::conversation`、 `crates/server/src/runtime/panes/tests/agent_conversation_ws.rs`。
- A4 · `crates/protocol/src/agent_transfer.rs::Start/Manifest` と `agent_history.rs`、 `crates/sodactl/src/handoff/target.rs`、 `crates/server/src/runtime/panes/owner` の入力経路。
- A5 · `scripts/smoke_agent_conversation.py`、 `scripts/smoke_agent_history.py::observe_retired_scope`、 `scripts/smoke_agent_import.py::session_pair`。

## 設計への申し送り

Copilot開始報告・現在の本文の対応と、別操作の対応engineを個々に確認する。記録の開始行によるセッション照合は、初回と続きの両方で、本文と同じファイルから行う。ツール呼び出しの親付きイベントを読む条件は固定版を参照し、既存ページ規約を使う。
