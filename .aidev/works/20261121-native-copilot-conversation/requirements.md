# 要件 · GitHub Copilot CLIの現在の会話

## 背景と目的

固定TypeScript版はCopilot CLIの開始フックから現在の会話を確認し、実行先が管理する記録から本文を読む。Rust版の現在会話の入口で、ローカルや機器接続先のCopilot CLIペインを使う利用者が、その実行で報告された会話の本文を確認できるようにする。親計画T8.08の一部を扱う。

## ユーザーストーリー

- US1 · Copilot CLIを複数のペインで利用する人として、ペインで現在進めている会話を表示したい。取り違えを防ぎ、端末上で以前の出力を探す手間を減らせる。（AC1、AC2）
- US2 · 遠隔マシンのCopilot CLIを使う人として、ローカルと別の実行・会話として同じ方法で確認したい。run、報告や物理接続が変わったときも、新しい会話と以前の本文が混ざらずに済む。（AC2、AC3）

## 対象範囲と入力

- セッション開始の公式フックと現在会話のページ読取り。利用状況、子の別記録、後日の再開・転送は別の上位機能として作業を追跡する。
- 固定TypeScript版は `176b20258b2082fa92b70abebc07e08e3023caef`。 `packages/server/src/agent/AgentIntegrationInstaller.ts:290–302` の `hooks.sessionStart` 用フック、 `packages/server/assets/agent-hook-report.cjs:184–211` の `session_id` と `sessionId`、 `.aidev/works/20260923-other-agents-session-resume/research.md:84–96` のCopilotの入力形を参照する。
- 本文の出所は同じ版の `packages/server/src/conversation/ExtraAgentRecords.ts:15–77,211–224,255–273` と、現在の履歴イベントのfixture `composeServer.copilotTerminalHistory.integration.test.ts:16–26`。実行先サーバーが `COPILOT_HOME` を読み、既定は `$HOME/.copilot`。専用の `session-state/<UUID>/events.jsonl`、 `session.start.data.sessionId`、 `user.message`、`assistant.message`、`parentToolCallId` のケースを用いる。
- Rust側の通常ログインと実SSHの試験は `scripts/smoke_agent_conversation.py`、旧scopeは `scripts/smoke_agent_history.py::observe_retired_scope`、現在の実行に属する開始報告は `scripts/smoke --agent-reports` と `crates/server/src/runtime/panes/tests/agent_reports.rs` に倣う。ページの上限、`end` と `next` は `crates/protocol/src/agent_conversation.rs`、途中行とファイル交換は `crates/agent-usage/src/source/conversation/tests.rs` を参照する。

## 機能と制約

- 配布用 `sodactl` がペイン内の現在の実行から、UUIDの開始報告を受ける。2種のフィールドが同時に来る場合は一致した一意のIDだけを採用する。報告が無い、別run、別会話、停止済みを現行の権限と応答形式で区別する。
- 実行先の環境が決めるCopilotの根から、当該IDのファイルを開く。呼出し元にファイルの任意指定を与えない。根・セッションの位置、ファイルの実体、セッションIDが対応しているとき、ユーザーとアシスタントの本文を現行のページ・順序・サイズ上限で返す。子の紐付きがあるイベント、ツールや利用量、末尾の途中行を本文に含めない。
- 現行の読み取り並行数・I/O上限と返却するページの上限を守る。旧run・会話、途中の移動・置換、リンク、古いページ位置、旧機器scopeを再照合する。報告は現在本文への読み取りに使い、入力・再開・転送の既存権限は個別操作が管理する。

## 受け入れ基準

- [ ] AC1: 隔離PTYから `session_id` 単独、`sessionId` 単独、同じUUIDを両方に持つ入力を配布CLIへ送り、現在runに対応する報告を読む。有効な報告の後に空・非UUID・相反する2値を送った場合は既存UUIDが保持される。runを入れ替えた直後に旧runの資格で送っても新runの報告は `unreported` のまま。新runに別会話を報告した後は旧runと旧会話の本文要求が `agent_changed` になる。
- [ ] AC2: 固定イベントの型で番号を持つ主会話101件を作る。短い本文で最初のページは番号1〜100、`next` は100番目の完結行直後で `end` と一致。次のページは101だけ、`end` はその完結行直後、`next` はnull。役割・本文・時刻を照合し、子・使用量・ツール・末尾途中行を除く。別IDの開始行と根の外へのリンクは記録無しとして本文を返さない。旧カーソルの記録が置き換われば `agent_changed` で本文を返さない。
- [ ] AC3: Aは専用 `COPILOT_HOME`、Bは別のHOMEと既定ルートを使い、同じ会話UUIDで異なる本文を保存する。Aの通常ログインと実OpenSSHで選んだBから各本文を読み分ける。本文応答の受付前に報告を変えると `agent_changed` で本文が無い。物理接続を切った後は旧scopeへの要求が拒否され、開き直したBからだけ現在の本文を読める。Copilotから `work_export_start` と担当入力の準備を試し、書き出しを返さず、入力の受付やPTYに試験文字列の出力が無いことを確認する。Claude CodeとCodexの既存の報告・本文・転送も回帰試験で確認する。
