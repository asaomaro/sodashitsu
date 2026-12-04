# root一次照合

## P1 固定TSの実装

参照は読み取り専用 `/workspaces/sodashitsu-main-live-assistant-agents`、HEAD `176b20258b2082fa92b70abebc07e08e3023caef`。rootが以下を直読した。

- `packages/server/src/conversation/SessionNotes.ts` の source/file/read/list/save/delete/check。保存キーは種類＋会話IDで、ペイン自体のラベルやPJメモではない。UUID、revision、タイトル・本文・タグ・グループ、作成/更新時刻。新規/更新/削除、revision競合、会話切替の拒否、同じ会話の別ペイン・再起動での再読込。既存テストも直読した。TSの保存ファイルやhash方式の互換読込は実装しない。
- `packages/server/src/conversation/AgentTodos.ts` の normalized/todoSnapshot/readAgentTodos と既存テスト。会話記録中の最後の明示スナップショット（空を含む）で置換し、行の不正/上限時にpartial。ClaudeのセッションID配下task JSONを読み、あれば記録より優先する。完了も表示。原記録を書かず、取得前後にsourceを照合する。TSは正規化時に複数CLIを含むがNative報告3種を超える拡張は今回不要。
- `packages/cli/src/commands/sessionTools.ts::runSessionTools` はnotes/todosのJSON読取だけ。同paneはpane.sock、他対象は通常認証。書込CLIは新設しない。
- `packages/web/src/components/SessionToolsWindow.vue` と `packages/tui/src/modes/SessionToolsDialog.ts`。メモの検索・分類と一覧選択、編集/保存/削除、未保存保護、ToDoの再取得。TUIの両描画様式で同じ操作を使う。`packages/protocol/src/sessionTools.ts` に現在TSの値制限。これらは移植時のロジック参照であり旧wireの再現要件ではない。

## P2 現在Nativeの再利用箇所

- `crates/server/src/runtime/agent_usage.rs::Broker::{conversation,read_record,start_record_read,run}` は `BindingScope::check_report` で報告元を固定し、既存slot/OperationPoolで非同期読取後も現在性を確認する。`ws/conversation.rs::{Query,Prepared,start}` と `ws/publication.rs::Subject::AgentReport` が現在run/報告/接続を保護して公開する。ToDo読取はこの系を拡張する候補。
- `crates/agent-usage/src/source/conversation.rs::Sources::with_conversation_record` は許可された種類＋会話IDから既存選択を使い、`Record::still_named` で読み終わりを照合する。Copilotは `source/copilot.rs::matching_header` で冒頭session.startのsessionIdを検証する。独立した自由パスreaderや探索基盤を作らない。
- `runtime/storage.rs::StateFiles::{load_summary_record_with_check,save_summary_record}` はchecked namespace、既存pool、`PreparedWrite::commit_with_final_check` と置換後不確実結果のモデルを持つ。メモはその所有/commit構造を参照し、受理した保存intentをWS/dropで失わないよう設計する。要約と別の現行メモschema・型付きkeyを使う。
- `runtime/work_binding/memory.rs` はPJの `.soda` メモなので会話メモの代替ではない。既存の有界atomic保存と値版の扱いは参照できる。
- `web/src/components/ConversationSummary.vue` / `web/src/client.ts` に現行source監視・現在性・厳密reader・操作中のUIと、通常操作での結果不明を扱う例がある。`crates/tui/src/view/tab/local_work.rs` と `connection/local_work.rs` に両通常TUI・現在対象固定・複数行編集の例がある。新しい汎用ダイアログ基盤を前提にしない。

## P3 外部の現在の根拠（rootが原文を開いて確認）

- [Claude Code interactive mode](https://code.claude.com/docs/en/interactive-mode) のTask list節。ToDoは完了を含む進行表示で、`CLAUDE_CODE_TASK_LIST_ID` を指定すると `~/.claude/tasks/` の名前付き一覧を共有する。会話IDとtask一覧IDの一致は普遍ではない。現在の報告に含まれない個別paneの環境を推測して共有一覧を選ばず、確認できるsession単位の読取範囲を文書化する。
- [Codex plan.rs](https://github.com/openai/codex/blob/main/codex-rs/core/src/tools/handlers/plan.rs) と [plan_tool.rs](https://github.com/openai/codex/blob/main/codex-rs/protocol/src/plan_tool.rs) をraw本文で確認。`update_plan` のfunction argumentsはplan配列、各項目はstepとstatus、statusはpending/in_progress/completed。計画モードの文章をチェックリストに推測変換しない。
- [Copilot streaming events](https://docs.github.com/en/copilot/how-tos/copilot-sdk/features/streaming-events) のevent envelopeとtool execution節。persisted `tool.execution_start` はdata.toolNameとargumentsを持つ。envelopeのagentIdはサブ担当由来を区別する。子のtoolイベントを親会話の最新ToDoと誤認しない。SDKのイベント構造は判読の根拠であり、未確認のtool名や保存列を勝手に増やさない。

## P4 設計で閉じる事項

現行メモの保存schema/値版とcommit admission、保存結果不明の照会/再読込、通常WS・pane内読取の権限とsource固定、ToDoの原記録とtaskファイルの予算・partial/unavailable、Web/TUI/CLIの同一契約。試験は変更箇所・壊れ得る利用操作へ対応させ、実結合はcommitted別worktreeで一回にまとめる。

## P5 UIの一次照合

rootが [WAI-ARIA dialog modal](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/) と [Tabs](https://www.w3.org/WAI/ARIA/apg/patterns/tabs/) を開いた。modalを選ぶなら初期フォーカスを内部へ移し、Tabを内部に保ち、Escapeと閉じるボタン、呼出し元への復帰を揃える。取得に待ちがあるタブは手動確定が適する。現在Nativeの `ConversationSummary.vue` は `dialog.show()` の非modalで見出しへfocusし、IME中のEscapeを抑止し、unmountで閉じる。既存がmodalだとは誤認せず、採用する様式と閉じ方・未保存保護・フォーカス復帰をdesignで明示する。TSのsessiontools、Nativeの要約、APGで比較した範囲を超えて、新しい汎用tabs/window基盤は作らない。

## P6 保存を承認する既存の箇所

rootが `runtime/panes/work_binding.rs::BindingScope::publish_report_for_session` を直読した。`target.with_current` の中で認証session ownerを確認し、runをlockし、報告世代の `while_open` 内で渡された同期処理を行う。元socketのleaseへ依存しない受理済み処理の既存経路。`persist::atomic::PreparedWrite::commit_with_publication` はnamespace/temporary検査後、呼出元のpublication closure内で実際のrenameを実行し、cleanupはその外で行う。単なる「rename直前の別チェック」と混同せず、メモのcommit設計ではこの既存の承認点を再利用できる。

## P7 「両通常TUI」の意味の訂正

rootが `docs/tui.md` の通常起動、`scripts/smoke_terminal_work_inspection.py::session(explicit)`、既受入work `20261204-native-local-work-inspection-controls/design.md`「通常TUIの画面と入力」を直読。Nativeで受け入れてきた二つの通常入口は `soda`（引数なし）と `soda --state-dir ABS` で、classic/modernという描画設定ではない。今回の上流文書で誤って「両描画様式」と書いた箇所を「両通常起動経路」へ訂正した。存在しない設定や新しい描画様式を移植の必須範囲に追加しない。両入口は同じ新しい窓の操作を使い、私有HOME/XDGとstateを対応させて正式fixtureで確認する。
