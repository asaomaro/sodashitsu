# タスク — セッションのメモとエージェントの ToDo

## 実装方針

会話を選んで作業メモを残し、参照し直すまでを一つの work で扱う。共有のサーバー・記録読取、通常クライアント、正式検証と利用手順の3タスクに分ける。サーバーとクライアントを単独で提供しても受け入れ条件を満たせないため、別 work や子 work には分けない。[要件](requirements.md) [設計](design.md) [調査](research.md)

## 作業順序と依存関係

下の `依存:` に従う。共有型の担当は T1 内で `session_tools` の公開 Rust 型・method 定数・parse/encode helper と ToDo 読取りの受け渡し型を先に共有する。T1 内で記録判読とサーバー／protocol は重ならないパスに割り当てる。T2 内で Web と Rust クライアントは別パスを所有する。T3 の fixture・手順は承認済みの公開仕様から準備できる。正式な実行は全実装をコミットした後の test 工程に置く。

担当者は限定したパスの編集と試験準備を行う。主担当が一次ソース・依存照合、すべてのコマンドの実行、aidev の状態・承認・チェック更新、scope 変更、Git を所有する。完了したタスクは必要な検証・点検の後、個別にコミットし作業ブランチへその都度 push する。同じファイルを複数人が同時に書かない。[PJ規約](../../../AGENTS.md)

## リスクと点検

- T1 は重要な保存・権限・report 所有を変更するため、独立 `taskcheck` を実施する。保存前の検査と実 rename、認証セッションと元のソケットの寿命、旧 report の公開と自ペインの読取権限、ToDo の根拠と上限を確認する。
- T2 はクライアント側の編集中本文、結果不明、対象と接続の交代、キーと端末入力の所有を変更するため、独立 `taskcheck` を実施する。見た目や説明に限る部分はこの点検の対象から外す。
- T3 の fixture・手順・登録は独立 `taskcheck` の対象にせず、`cross` でタスク間の契約と通常入口の不整合を確認する。全差分と受け入れ証拠は fresh な別コンテキストの独立最終レビューで確認する。製品修正が入った場合は修正差分と影響範囲に対して再検証・再レビューを行う。

## テスト方針

| 変更箇所 | 壊れ得る利用操作 | 限定検証 |
| --- | --- | --- |
| T1 の共有 DTO、記録選択と通常／自ペイン server 入口 | 古い報告や版で保存される、切断時に実際の効果を誤る、別ペインが読める、記録を空や親 ToDo と誤認する | 既存の `agent_conversation_ws`、`agent_reports`、`source/conversation` の fixture を流用し、追加した `session_tools`・ToDo 判読と変更が及ぶ現行会話／pane invocation 経路の試験を関連範囲で一度ずつ実行する |
| T2 の Rust クライアントと Web | CLI が違う経路や DTO を使う、下書き・フォーカス・旧応答が漏れる | `sodactl`、`sodashitsu-management-client`、`sodashitsu-tui` の対象 test と既存の近接 route／所有の回帰、Web の新規デコーダー・下書き状態の Vitest を一度ずつ実行する |
| T3 の配布入口と fixture | 単体試験が通っても実 CLI・TTY・ブラウザの通常導線で使えない | 作業中は fixture の構文・専用登録・CLI ヘルプを限定確認する。全ケースはコミット済みの作業ツリーを外部に取り出し、配布する `soda`・`sodactl`・Web 資源の組で正式 `./scripts/aidev smoke` を一回実行する |

- Rust は既存の release target を再利用し `cargo test --release --locked` と `cargo fmt -- --check`、Web は既存の build・型確認と影響する試験を使う。変更しない全 server/TUI/OS の全面検証を固定セットに加えない。通常の拒否、取消、結果不明、資源上限を試す。既存不具合の修正に回帰テストを追加した場合は規約に従い修正前の失敗を確認する。新機能の全ガードを変異させる検証は計画しない。[PJ規約](../../../AGENTS.md) [負対照の規約](../../conventions/regression-negative-control.md)
- 正式スモークは隔離した HOME・state・port、私有 CA／認証、明示した会話報告と記録 fixture を使う。実 CLI の stdout・stderr・exit、実 TTY の描画と PTY 入力、served Web の DOM・フォーカスまたはブラウザで観測したフレームを判定に使う。前提づくり用の別 WS や固定待ちをブラウザ側の反映判定に使わない。証跡は対象 HEAD、差分有無、コマンド・exit、配布物・fixture の識別とログ参照に絞る。[E2E 規約](../../conventions/e2e-observe-browser.md)
- 個別タスクの試験として全結合ケースを再実行しない。正式 test、cross、独立最終レビューと修正再レビュー、strict 検査を通した後、親台帳と既存の進捗定義を照合する。`python3 scripts/migration-progress.py --check` と前回 JSON の比較を行い、重み・基準を維持し実証範囲だけを反映する。履歴を保持して main へ統合し、main を push する。

## タスク

- [x] T1: 通常認証と自ペインの共有読取、会話メモ保存、ToDo の記録判読を実装する
      対象: `crates/protocol/src/{session_tools.rs（新規）,pane_invocation.rs,lib.rs}`、`crates/server/src/runtime/{session_tools.rs（新規）,storage.rs::StateFiles,agent_usage.rs::Broker,mod.rs::Shared}`、`runtime/ws.rs::{Method,parse_request}`、`runtime/ws/conversation.rs::{Query,Prepared,SourceSubscriptions}` と `publication.rs::Subject::AgentReport`、`runtime/pane_invocation.rs` の操作分岐と `runtime/panes/{mod.rs,hub.rs::invocation_slot,work_binding.rs::BindingScope}`。記録側は `crates/agent-usage/src/source.rs::Sources` と `source/{todos.rs（新規）,conversation.rs::with_conversation_record,copilot.rs::matching_header}`。試験アンカー `runtime/panes/tests/{agent_conversation_ws,agent_reports}.rs`、`source/conversation/{tests,copilot_tests}.rs`。根拠 research A1–A4、primary P1–P4
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8
  - 共有型・wire 定数と読取結果型を先に共有する。通常管理の source watch（接続1枠）、読み取り・変更、input/output 予算と自ペインの read-only 封筒を結線する。現行 run／report revision と自ペイン proof を発行・照合し、応答の実公開まで守る。
  - checked state root の会話別保存、CAS、枠、actual rename の認証・報告 publication、受理済み変更の drain と不明扱いを実装する。再起動／同会話再開、異種別分離、保存上限、並行更新、A→B→A、実置換前の失効、切断時の受理済み変更、置換後不明、異常な保存や別ペイン権限を限定試験にする。
  - 3種の最新 ToDo と Claude 標準タスクを既存の選択・worker に載せる。空／部分／取得不可、破損・上限、子イベント、原ファイル差替え、報告の交代、既存記録の非変更を限定試験で確認する。

- [ ] T2: 通常 Web・端末版・CLI の操作を共有契約に結線する
      対象: `web/src/{client.ts,agent-summary.ts（参照）,components/WorkspaceSession.vue,components/SessionTools.vue（新規）}`、`crates/tui/src/{connection.rs::Endpoint,connection/fork.rs（参照）,view/tab.rs::{Signals,Viewer},view/tab/local_work.rs（参照）,view/tab/local_work/state.rs（参照）,view/tab/local_workspace/editor.rs::Editor,input.rs::{Action,Overlay}}` と新規セッション窓／接続実装、`crates/management-client/src/lib.rs::{Method,Socket}`、`crates/sodactl/src/{main.rs::USAGE,agent_session_tools.rs（新規）,agent_monitor.rs（参照）,pane_invocation.rs,client.rs}`。根拠 research A4–A6、primary P1–P2・P5
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  - Web のペイン操作と modal、両通常端末版の同じペインメニュー・オーバーレイを結線する。検索・分類・複数行編集、削除確認、ToDo 更新、閉じた際のフォーカスと背後への入力遮断を提供する。source／接続／画面世代ごとに遅着結果を排除し、未保存・確定処理・結果不明の再取得を区別する。対象変更や失敗後も元の下書きを保ち、自動再送せず、別対象へ適用しない。
  - `agent notes`／`agent todos` を結線し、通常認証による明示対象と自ペイン限定経路を分け、完全な対応応答だけを DTO JSON 1行として出力する。引数、権限、応答照合、終了コードと stdout を限定試験で確認する。

- [ ] T3: 配布経路の正式検証 fixture と利用手順を揃える
      対象: `scripts/smoke` の専用入口、`.aidev/config.yml::smokeCommands`、既存 `scripts/{smoke_agent_integrations_status.py,smoke_agent_monitor_cli.py,smoke_terminal_work_inspection.py}` の私有 state・TLS・実TTYの再利用箇所と session tools 専用ケース、`web/{playwright.agent-names.config.ts,tests/agent-names-ui.spec.ts}` を参照する served Web のケース、`docs/{sodactl,tui}.md` と会話操作の利用手順。根拠 research A7、design「受け入れ基準との対応」
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC8, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  - 同じ隔離 fixture と配布組で、通常 CLI の自ペイン・認証済み明示読み取り、両通常 TUI と実ブラウザのメモ一覧・CRUD・検索／分類、下書き・削除取消、ToDo 最新と空／部分／取得不可、交代とフォーカス・入力復帰を観測できる正式入口を用意する。再起動／再報告で保存済みメモを読み、拒否の exit と内容非出力、元記録と端末入力の非変更を確かめる。actual rename 直前と置換後不明の決定的な検査は T1 の隔離試験に置き、正式 fixture に製品内部の障害注入 API を要求しない。
  - 利用手順に操作と対象の範囲、CLI の書式・出力、ToDo の現在の根拠と制約、未保存と結果不明時の扱いを記載する。タスクは fixture／手順／登録の準備で完了し、固定候補の正式実行と `test-result.md` の証跡は test 工程で主担当が記録する。
