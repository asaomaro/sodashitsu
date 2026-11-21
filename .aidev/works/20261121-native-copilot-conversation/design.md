# 仕様 · GitHub Copilot CLIの現在の会話

## 概要

ペイン内のCopilot CLIが公式の開始設定から会話UUIDを報告する。通常ログインまたは現在の機器接続から、既存の `agent_conversation` でその実行の会話を読み取る。親計画T8.08の現在会話の読取りを進める。設定例は既存のフックと同じ `docs/agent-reports.md` に載せる。画面は親計画T9・T13が扱う。

## 設計方針と対象

- `crates/protocol/src/agent_report.rs` と `crates/sodactl/src/agent_hook.rs` でCopilotの開始報告を扱う。実行環境・期限・run資格の確認は既存の入口で行う。
- `crates/agent-usage/src/source.rs` と `source/conversation.rs` に実行先設定とCopilot記録を加える。 `crates/agent-usage/src/conversation.rs` は固定版の項目を役割・本文に変換し、今のページ処理を使う。
- `crates/protocol/src/agent_transfer.rs`、 `agent_history.rs`、 `sodactl/src/handoff/target.rs`、 `runtime/panes/prompt_input.rs` と各操作の対応を確認する。現在報告・読取りで使う型にCopilotを加え、入力・過去履歴・転送・SDKが受ける既存の `Engine` 型を保つ。テストは `crates/server/src/runtime/panes/tests/agent_conversation_ws.rs`、 `scripts/smoke_agent_conversation.py` の実経路を使う。

## 依拠する既存の事実

- 固定TypeScript版 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/agent/AgentIntegrationInstaller.ts:290–302`、 `packages/server/assets/agent-hook-report.cjs:184–211` および `.aidev/works/20260923-other-agents-session-resume/research.md:84–96` でCopilotの設定とstdinの形を確認した。
- 同版の `packages/server/src/conversation/ExtraAgentRecords.ts::{extraRoot,locateExtra,extraRecord,openExtra}`、 `ExtraAgentRecords.test.ts:103–147`、 `packages/server/src/composeServer.copilotTerminalHistory.integration.test.ts:24` に記録の選び方、本文の抽出、開始行の具体例がある。
- `crates/agent-usage/src/source/conversation.rs::Sources::read_record` は固定FDの読み取り、カーソル改行境界、file identityと名前の確認を行う。 `crates/agent-usage/src/conversation.rs::page` と `crates/protocol/src/agent_conversation.rs` に応答の型と上限がある。
- `crates/server/src/runtime/agent_usage.rs::Broker::conversation`、 `runtime/ws/conversation.rs::deliver` は現在報告とengine/sessionを比較し、送信直前にログイン、run、報告世代、物理接続の有効性を照合する。
- `crates/protocol/src/agent_transfer.rs::Start/Manifest` と `crates/protocol/src/agent_history.rs`、 `crates/server/src/runtime/panes/prompt_input.rs::PromptScope` は会話の読取りと別の入口を持つ。 `runtime/work_binding/document.rs::CommittedAgent` の復元でも、担当入力で扱うengineの範囲を保つ。

## インターフェースと振る舞い

- CLIは `sodactl agent report-hook --engine copilot`。Copilotの `hooks.sessionStart` 下のbashコマンドとして設定する。32KiBまでの標準入力JSONを既存の500msの期限内で読む。トップレベルの `session_id` と `sessionId` の少なくとも一つが必要。フィールドが存在したらASCIIハイフン付きの正規形（8-4-4-4-12桁）を要求する。小文字・大文字・混在を受け、nilは拒否する。両方なら文字列まで一致したUUIDを要求する。報告のUUIDの元の文字列を記録ディレクトリー名として使い、開始行のUUIDとも文字列で照合する。開始の出力は `engine=copilot` と `source=startup`、会話ID。フックに渡る任意のパス・作業ディレクトリー・出所は扱わない。現在runの資格以外の報告は受け付けない。
- Copilotのwire開始報告と会話のrequestは、CopilotのUUIDをもう一度検査する。報告と読取りで使う `ReportedEngine` は既存の `Engine` またはCopilotを表す。Copilotのwire開始は専用の型付き開始イベントに変換し、`source=startup` だけを認める。既存の型で受ける終了・入力待ち・turn・子イベントはClaude Code/Codexの現行条件に従う。担当入力、過去履歴・再開、転送と登録、handoff CLI、担当の作業先bindingは既存の `Engine` を使う。実行の報告を照合する箇所では既存型に属するengineとの一致を要求する。Copilotの利用量は現在の応答で `unavailable`。
- 実行先プロセスが開始時に読んだ `COPILOT_HOME` が絶対パスなら、その下の `session-state` を使う。未指定または空の場合は絶対パスの `HOME/.copilot/session-state`。明示された相対パスは記録利用不可。 `ParentDir` と `Record` を使い、ルート、リテラルのUUIDディレクトリー、 `events.jsonl` でリンクをたどらない。所有者、単一リンク、ファイル型、現在の名前の一致を既存の境界で検査する。
- 本文を読む前に、同じ固定FDの先頭から最大1MiBを読み、最初の改行を含めてその上限内で完結する1行目を確かめる。1MiBちょうどの最後のバイトが改行なら対象とする。改行無し、不正JSON、別の型・別UUIDを記録無しとする。有効な行は `type=session.start` と `data.sessionId` が当該会話のUUID文字列であることを要する。カーソル付きでも確認する。既に開いた記録が移動・交換された場合はその要求を変化扱いにする。古いカーソルで同じ名前の新ファイルを読めないことも従来のrevisionで確認する。
- 本文は `user.message` と `assistant.message` の `data.content`。文字列以外と空白だけの本文は行を飛ばす。ルートか `data` の `parentToolCallId` が固定版の真偽判定で真なら除く。 `timestamp` が無いか文字列以外なら時刻だけを省く。文字列は既存の `conversation.rs::record` と同じく有効なUTF-8境界の64バイトまでを収める。本文が上限を超えれば `text_at_limit` が収められる範囲で切り、ページを `partial` とする。出力には現行のメッセージID、役割、本文、時刻だけを載せる。ファイル上限2GiB、1ページ100件、本文の既存のUTF-16 8192単位、応答最大1MiB、未完結行と読取り時間は現行基準で扱う。ウィンドウを越える行の操作予算は既存の `page` を使う。
- WebSocketの要求 `agent_conversation` は既存の `workspace_id,pane_id,run_id,kind,session_id,cursor?`。 `kind` に `copilot` を加える。通常時は固定したファイルから順に返す。旧run・旧会話・置換後の旧カーソルは `agent_changed`、報告なし・記録なしは `agent_not_found`。機器の現在scopeと送信時の報告照合は同じ入口で行う。

## 受け入れ基準と検証

- AC1: 孤立PTYの配布CLIで2種の単独キーと同じUUIDの両キーを報告し、通常ログインから現在runを読む。入力なし、空、UUID以外、二値の衝突および旧run資格を拒否する。run交代直後と新会話を報告した後の状態を観測する。
- AC2: 固定イベント形に101件の時刻・役割・連番を入れ、最初の100件と最後の1件、各 `end` と `next` のoffsetを実際のバイト位置と照合する。子の両位置、利用量、ツール、途中行、別IDの開始、リンク、開いた後の置換、置換後の古いカーソルを既存の読取りテストと実サーバーで確認する。
- AC3: Aの専用 `COPILOT_HOME`、Bの専用HOMEの既定記録に同じUUIDで異なる本文を記録する。通常ログインと実OpenSSHの各本文、応答エンコード後かつWS送信前の `Broker::before_publication` で報告を変えて再開し、`agent_changed` と結果本文無しを観測する。実SSHを切断すると旧scopeに結果本文が無く、Bへの新scopeだけから現在のB本文を読めることを観測する。同じ実行の `work_export_start` と担当入力準備を拒否し、試験文字列がPTYに届かないことを確認する。既存の `scripts/smoke --agent-reports`、`--agent-conversation`、`--agent-session-handoff`、`--machine-operator-ready-screen` でClaude Code・Codexの報告・本文・転送・入力を回帰確認する。
