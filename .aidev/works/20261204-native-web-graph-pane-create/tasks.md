# タスク — 連携グラフから新しいペインを追加する

## 実装方針

[設計](design.md) と [調査の実装アンカー](research.md#判明した事実と実装アンカー) に従う。追加から結果確認までを一つの work とし、既存の所有境界に沿って三段階でコミットする。

## 作業順序と依存関係

下の `依存:` に従い、前のタスクの検証・所定の点検・local commit・作業ブランチへの push を終えて次へ進む。TUI の同一ファイルを T1 では型の追従、T2 では画面と操作の実装に使う。

## リスクと点検

- T1 の独立 taskcheck は命名の一意性と lock 順、grant、厳密なワイヤ、二つの結果が確定するまでの操作所有と予約清掃を確認する。
- T2 の独立 taskcheck は未送信の取消、送信結果不明、再接続後の保持、フォーム世代、受領書と試行番号の照合を確認する。
- T3 の fixture・手順は cross で確認する。所有・永続性・権限を変える製品コードが必要なら該当タスクへ戻す。cross は入口と契約のつながり、fresh final は最終差分・全 AC・証拠を扱う。修正後は差分と影響範囲を再検証・再レビューする。

## テスト方針

- 実装中は下記の関連試験を一度ずつ実行する。Rust は既存 release target で `cargo test --release --locked` の対象 crate・試験を指定し、`cargo fmt -- --check` で確認する。既存の無変更領域の全面試験やガードの一律負対照は対象外。
- 正式結合は test 工程でコミット済み別 worktree から一度行う。同じ HEAD の `soda` / `sodactl` 固定ペアと実配信 Vue、私有 HOME/state/PATH・loopback・空きポート・実 UID・実 PTY を使う。UI の合否は配信 DOM・描画・ブラウザのフレームで判断する。 [E2E 条項](../../conventions/e2e-observe-browser.md)
- 固定名で用意した実行ファイルで名前の採用を観測し、既存の欠けた shebang interpreter fixture で保存後の起動失敗・同じ pane の明示続行を確認する。監督保存失敗は既存 server WS 試験と Web クライアント試験を使う。実 TTY の入口と隔離 state の再起動で通常の追加・永続化を確認する。
- root がコマンドと工程記録を担当し、候補 HEAD、固定成果物、コマンド、exit、ログを関連づける。正式確認、fresh final、strict 検査、移行台帳の同期後は履歴を保つ非 fast-forward merge で main へ統合し push する。

## タスク

- [x] T1: 共有の graph pane 契約とサーバーの担当名・操作結果の所有を実装する
      対象: `crates/protocol/src/graph_pane.rs` の `AddRequest`、`Receipt`、`Valid`、`Reason` と型試験。 `crates/server/src/runtime/operator_requests/graph.rs` の `Ledger`、`Broker::graph_add/graph_continue`、`GraphJob`、`crates/server/src/runtime/ws.rs` の graph pane method dispatch、`crates/server/src/runtime/ws/graph.rs` の `start/deliver` と `ws/graph/tests.rs`、メソッド別Reply上限へ機械的に追従する `ws/graph/runs.rs`（D6）。 `crates/server/src/runtime/agents/names.rs` の `Names::reserve_start/bind_start` と `StartReservation`、`crates/server/src/runtime/panes/operator_jobs.rs` の `graph_execute_owned/graph_execute/reserve_operator_pane/graph_resume_reservation/install_operator_pane`、`panes/owner/observation.rs` の採用、`panes/agent_names.rs` の `named_observe`、`panes/agent_start.rs` と `ws/agent_keys.rs` の現行 CLI 予約利用、`panes/tests/agent_start_ws.rs`。 `crates/tui/src/view/tab/graph/forms.rs` と `crates/tui/src/connection/tab/graph.rs` の struct literal・厳密な理由対応の追従に限る。根拠は research「候補、作成、起動、監督」「担当名の予約と観測」。
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7

  - 必須 nullable の `agent_name/name_result`、`NameConflict`、構造と要求の `kind` を照合する受領書、phase と名前の完了条件、8 KiB 境界を実装する。通常ログイン owner・candidate stamp・boot/operation/attempt と対象の照合を保つ。
  - 既存 `Names` の下で明示名・連番を確保し、確認済み install の run で初回観測を進める。既知の結果を ledger に記録してから予約を解放し、期限と Drop に同じ境界を適用する。CLI の shell 内起動と付随する grant の挙動を保つ。
  - 既存の protocol/ledger/WS と名前付き CLI 起動試験を更新する。明示/自動/競合、結果の構造上あり得ない組、接続断・試行違い・別 owner、確定失敗の続行、名前 pending 別の完了、期限と Drop の後始末を限定試験で扱う。root が実行し、T1 taskcheck を受ける。

- [x] T2: Web の追加・結果画面を結線し、TUI の名前入力と結果操作を揃える
      対象: `web/src/client.ts` の `graphRequest/control/request` と既存status再照合の `refreshPane/reconcile`（D10） と graph pane メソッド、graph pane の厳密な型・相関を置く `web/src/graph-pane.ts` と一件の操作状態を保持する `web/src/graph-pane-operation.ts`、`web/src/components/WorkspaceSession.vue` の `graphScope/graphLinkConnection/closeGraph/selectGraphPane` と継続する操作記録、`web/src/components/LocalGraph.vue` と `web/src/components/GraphPaneDialog.vue`、`web/tests/client.test.ts` の graph 枠・送信状態と `web/tests/graph-pane.test.ts` / `web/tests/graph-pane-operation.test.ts` の型・状態試験。 `crates/tui/src/view/tab/graph/forms.rs` の `options_command`、`PaneConfirm`、`Receipt`、`crates/tui/src/connection/tab/graph.rs` の `receipt_matches/receipt_advances/graph_progress` と関連試験。根拠は research「Web/TUI の通信、フォーム、再照会」「既存 UI の相互作用」。
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5

  - 追加先の最新候補、種類、表示名・担当名・監督先の確認、明示送信、段階別結果と既存の端末選択を結線する。LocalGraph を閉じても通常ログインの操作記録を維持し、接続更新後に現在の receipt を照会する。結果不明の mutation と期限を自動再送せず、続行は確定済み失敗のみ行う。
  - 開閉・キーボード・IME・focus・入力を既存 modal とグラフの境界に結線する。TUI の現行入口に表示名と担当名の別欄、確定名・未確定・失敗表示、二つの状態を考慮した続行と再照会を反映する。
  - Web client の候補と世代、要求上限、送信前取消、送信例外、切断/遅延 reply、最新 attempt、監督だけの続行と、TUI の入力・凍結 payload・受領書の相関を対象に既存試験を更新する。root が Web 型・対象試験と関連する TUI 試験を実行し、T2 taskcheck を受ける。

- [x] T3: 配信ブラウザと実 TTY の正式確認を準備し、利用手順を更新する
      対象: `web/tests/graph-pane-create.spec.ts` と `web/playwright.config.ts`、`web/tests/harness.ts` の `frames`・配信 asset 照合と `agent-names-ui.spec.ts` の固定種類 fixture を再利用。 `scripts/smoke_terminal_agent_graph_state.py` の `engine_failure_and_continue` と fixture、`scripts/interactive_providers_formal.py` の `graph_case` および `scripts/smoke_terminal_agent_graph.py` の shell 追加シナリオで操作順の変更を受ける箇所、`scripts/smoke` の固定候補起動確認入口。 `docs/web.md` と `docs/tui.md` の連携グラフ利用手順。根拠は research「影響範囲と検証資産」。
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5

  - 既存の Playwright と PTY fixture で対象操作だけのケースを用意する。PTY の既存ケースから狭い入口を切り出して実 UID を使う場合は UID を実値で判定し、固定 root UID 前提や無関係の既存ケースへ影響させない。Web では DOM で利用手順を進め、実際の受領書・端末への移動・起動出力とブラウザ送信を観測する。監督失敗などを限定試験が担う箇所は正式 smoke の確認項目に重ねない。
  - 固定候補ペアでブラウザと変更範囲の TTY を実行できる既存 smoke の入口と設定を用意する。テスト専用の公開 API や共通ハーネスを新設せず、既存形式で記録できるようにする。利用手順には表示名と初期名、監督先、確認・続行・再照会、同じログインでの結果保持とペイン保存の範囲を記す。
  - このタスクは正式確認を実行できる状態へ準備する。root がコミット済み別 worktree で行う正式実行と AC の判定は test 工程で記録する。
