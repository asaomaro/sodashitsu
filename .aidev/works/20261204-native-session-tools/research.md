# 調査: 会話別メモとToDo

## 調査の問いと事実

- Q1 何を移植するか。固定TSの実CLI、保存サービス、記録読取、両UIとその既存試験をrootが直読した。メモCRUD・検索/分類・下書き保護、会話単位の帰属とrevision検査、最新の明示ToDoスナップショット/標準Claude taskの参照が実在する。CLIは読取のみ。PJメモや要約で置換せず、旧保存やwireの互換も作らない。[一次P1](primary-notes.md#p1-固定tsの実装)
- Q2 対象とIOをどう限定できるか。Nativeには報告済み種類/session・runをBindingScopeで固定する会話読取、既存のレコード探索/開いたファイルの再検査、worker枠と公開時の権限保持がある。メモにも現在sourceと通常管理権限、ToDoには同じ既存record選択を使える。[一次P2](primary-notes.md#p2-現在nativeの再利用箇所)
- Q3 保存と結果不明をどう扱えるか。既存StateFiles/PreparedWriteにchecked namespace・final admission・置換後のOutcomeUnknownがあり、sourceごとの保存直列化と通常UIの下書き/遅延結果の保護がある。新機能専用の汎用保存・操作再送基盤は不要。[一次P2](primary-notes.md#p2-現在nativeの再利用箇所)
- Q4 現在の記録と境界。rootが公式Claude/Codex/Copilot資料を開いた。Claudeのtask一覧は共有IDで別名になり得る。Codex planはstep/status。CopilotイベントのagentIdは子の帰属を示す。確認した現在のNative報告3種と対応の取れる記録へ範囲を固定し、未確認の一覧IDや子のToDoを親へ推測適用しない。[一次P3](primary-notes.md#p3-外部の現在の根拠rootが原文を開いて確認)
- Q5 UIの規範。TSのsessiontoolsとNative要約・作業メモ、APG dialog/tabsを比較。Native要約の既存dialogは非modalであり、modalと誤認しない。採用する方式に対応するfocus/閉じる/未保存保護とキー遮断をdesignで明示する。[一次P5](primary-notes.md#p5-uiの一次照合)

## 実装アンカー

- A1 現行DTO: `crates/protocol/src/agent_conversation.rs::{Request,Page}`、`agent_report.rs::{ReportedEngine,SessionId,State}`。新規 `session_tools.rs` を追加する候補。固定TSの値・正規化は `packages/protocol/src/sessionTools.ts`、`SessionNotes.ts` と `AgentTodos.ts` を併読する。
- A2 保存: `crates/server/src/runtime/storage.rs::StateFiles::{load_summary_record_with_check,save_summary_record}`、`agent_summary/jobs.rs::{Service,Authority}` と `record.rs::Key`、`crates/persist/src/atomic.rs::PreparedWrite`。新規の会話メモ型と所有サービスから既存checked state namespaceを利用する候補。
- A3 ToDo: `crates/agent-usage/src/source.rs`、`source/{conversation,copilot}.rs` の `Sources::with_conversation_record` と `Record::still_named`、`crates/agent-usage/src/conversation.rs` の有界行処理。新しいsource/todosと正規化を同crateへ置き、`runtime/agent_usage.rs::Broker::{read_record,start_record_read}` へ結線する候補。
- A4 入口と公開: `crates/server/src/runtime/ws/conversation.rs::{Query,Prepared,start}`、`ws/publication.rs::Subject::AgentReport`。自paneは `runtime/pane_invocation.rs` と `crates/sodactl/src/pane_invocation.rs`、通常認証の選択読取は `crates/sodactl/src/agent_monitor.rs` と `agent_read.rs`、共有methodは `crates/management-client/src/lib.rs::Method`。メモ変更のscope/intent寿命は設計で確定し、読取権限を保存へ広げない。
- A5 Web: `web/src/components/ConversationSummary.vue`、`web/src/{client,agent-summary}.ts`。新規SessionTools部品・厳密readerを既存pane操作へ結線する候補。固定TS `SessionToolsWindow.vue` のdraft/generation/search/sort/save/deleteを参照する。
- A6 TUI: `crates/tui/src/view/tab/local_work{.rs,/state.rs}` と `connection/local_work.rs` のowner付き下書き・現在性・編集例。共通の通常表示の両様式へ同じ状態機械を結線する。固定TS `SessionToolsDialog.ts` のload/save/select/keyboard/renderを参照する。
- A7 実起動確認: 直前workの `scripts/smoke_agent_integrations_status.py` に私有HOME/TLS/CA/ログインの例、`scripts/smoke_cli_agent_names.py` と `smoke_terminal_agent_names.py` に私有PTY・固定候補・入力受付往復の例、Webの `playwright.agent-names.config.ts` に別worktree用の served DOM例。機能に必要な既存fixtureを再利用し、正式の全ケースはcommitted外部WTで一回にまとめる。

## 影響と設計への申し送り

1つの利用機能としてデータ・全通常クライアント・正式検証をまとめる。保存/権限/記録選択にcritical taskcheckを掛け、表示/fixtureのみはcrossへまとめる。再利用する既存処理を読んでから実装し、変更しない全面試験と新機能全guardの変異試験は追加しない。APIと保存schema、予算、原子的な承認点、結果不明の扱い、画面操作はdesignを正典とする。

未検証の外部形式や実サービスのタスクを推測する必要はない。rootの明示fixtureのみで現在3種と異常系を検証し、共有Claude一覧ID・非Linux・中継は対象外として記録する。
