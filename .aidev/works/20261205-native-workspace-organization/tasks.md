# タスク — ワークスペースの名前・順・手動グループ

## 実装方針

保存・認証の共通処理、通常 Web/CLI/TUI の操作、利用経路の正式検証を一つの work に置く。三つの入口は同じ保存値と確定結果を扱い、相互の更新を確認して完了する。[要件](requirements.md) [設計](design.md) [調査](research.md)

## 作業順序と依存関係

下の `依存:` に従う。T2 は共有応答と拒否条件が固まってからつなぐ。編集先が互いに独立している場合、Rust の CLI/TUI と Vue を別担当へ割り当てられる。入口がそろった時点で主担当が T2 として点検し、一つのタスクとして記録・コミットする。候補の製品ソースを T2 後に固定したら、配布ビルドと T3 の fixture/利用手順の準備を並行できる。

主担当が一次照合、テストと製品の実行、aidev の記録・チェック欄、Git を担当する。実装担当は受け持ったソースと検証コードを準備して報告する。主担当が必要な検証・点検を完了した段階ごとにコミットして作業ブランチへ push する。正式確認後に固定重みの既存基準へ照らして、受入範囲・子と親の台帳を同期し、条件を満たした候補を履歴を保って main へ統合する。[PJ 規約](../../../AGENTS.md)

## リスクと点検

- owner は確定に関係する現在値だけを照合し、`Change.added/removed` を空のまま扱う。通常専用ルートの受付・owner における認証と、遠隔許可済み汎用 Edit のデコード境界を確認する。旧 CLI/TUI の名前変更、通常保存 schema、既存の Git/worktree・グラフの対象 UUID は維持する。
- 受付後の保存は owner が完了まで所有する。クライアントは不明な結果を状態取得で観測し、新しい画面に旧応答を採用しない。PTY への入力復帰の照合は保存の確定と独立に扱う。
- T1 は状態・保存・認証を、T2 は確定送信・入力隔離・復帰を独立 taskcheck する。T3 の fixture・手順は cross で入口と対象の対応を確認する。最後は fresh context で全差分と受け入れ証拠をレビューし、修正が必要なら修正差分と影響範囲を再レビューする。

## テスト方針

- 主担当は既存 release target を使い、変更範囲の Rust 試験を `cargo test --release --locked`、書式を `cargo fmt -- --check` で確認する。各段階の関連単体・契約試験は一度を基本とし、未変更のサーバー/TUI や他 OS まで広げるのは共有経路の変更、競合解消、実際の退行がある場合に限る。新機能は対象取り違え・認証・取消・結果不明の試験を持つ。不具合修正で回帰テストを加える場合だけ、対象の修正前にそのテストが失敗することを確認して生出力を記録する。[回帰の負対照規約](../../conventions/regression-negative-control.md)
- T2 の製品ソース固定後に Web unit と `pnpm --dir web build`（型検査込み）を実行する。生成済み `web/dist` は `crates/server/src/runtime/assets.rs:32` から配布に組み込まれる。続けて `cargo build --release --locked -p sodashitsu-server --bin soda -p sodactl --bin sodactl` で両バイナリーを新しく揃え、固定候補を採る。ビルド中は T3 の fixture/文書のみ編集できる。成果物を変える修正が入った場合は影響範囲を確認して固定候補を更新する。
- 正式結合は T3 の fixture を含むコミット済み別 worktree の専用 `./scripts/aidev smoke` 入口に集約する。固定 `soda` と固定 `sodactl` を起動し、シナリオを事前の個別結合で重複実行しない。実 UID の私有 HOME/tmp/XDG と隔離 state/port・試験セッションを使う。Web は実 DOM・browser の受送信で判定し、TUI は完成した外側 TTY と実 PTY の入出力で判定する。再起動後の配置・名前の保持と、再起動前に同じ PID/run で入力が続くことをそれぞれ観測する。[利用者の観測規約](../../conventions/e2e-observe-browser.md)
- 記録は候補 HEAD、作業ツリーの変更有無、固定候補と fixture の識別情報、実行コマンド、終了コード、ログ参照を残す。SHA は候補ごとに一度記録して参照する。最終候補の合格件数は重複しないケース数で記録し、再実行回数は合算しない。修正で既存の結果を再利用するときは適用できる範囲を示す。

## タスク

- [x] T1: 通常 Linux の共有整理処理と保存・認証の契約をつなぐ。
      対象: `crates/domain/src/model.rs:14,23,164` と `crates/domain/src/operations.rs::SessionDocument::plan`、`crates/domain/tests/operations.rs:464`、`crates/protocol/src/workspace_organization.rs`（新規）と `crates/protocol/src/lib.rs`、`crates/server/src/runtime/http.rs::{router,local_terminal_router,receive_body}`、`crates/server/src/runtime/http/workspace_organization.rs`（新規）、`crates/server/src/runtime/panes/{mod.rs,hub.rs,topology.rs}` の `Hub::call`、`authenticated_job`、`State::{plan_edit,publish}`、認証と保存の既存 fixture `crates/server/src/runtime/bridge/local_tui/tests/workspace_management.rs` と `crates/server/src/runtime/storage.rs::pause_next_domain_save`。遠隔境界は `crates/server/src/runtime/bridge/dispatch.rs::path_allowed`。根拠は調査「保存・更新」「通常 HTTP と状態取得」。
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC-I1, AC-I2
      実装: 状態の確認値・隣接順・削除後の未所属末尾を共有 edit に実装し、既存の workspace 改名と current 形式を使う。厳密な request/reply、成功時の op と対象 UUID、状態配信、通常専用 GET/POST と owner の認証・保存結果をつなぐ。
      検証: 関連 domain・protocol（JSON feature）・server の Rust 試験で、順序・所属・UUID・focus/構成の保持、stale 対象と端の結果、変更なしの無保存、既存 current の保存と読取りを確認する。削除の最大 8192 ID/専用本文 512 KiB の境界、厳密な JSON、通常アクセスの正例、認証前・期限切れ・bridge・汎用 Edit から新操作が通らないことを確認する。
      検証: 既存保存ゲートで受付後に受信側を切断しても owner が保存することを確認する。既知の保存失敗と不明の分類を対象試験で分ける。メタデータ更新の後に存続する実行の同一 PID/run と通常入出力を確認する結合観測は T3 に置く。
      点検: 独立 taskcheck。既存 schema、確定の比較値、認証と遠隔経路、無操作の判定、保存後の公開と応答結果を精査する。

- [x] T2: 通常 Web/CLI/TUI の操作、確定、現況照会、入力復帰をつなぐ。
      対象: `web/src/components/WorkspaceSession.vue:233,1425,2046,2114,2136`、`web/src/client.ts::{localManagementConnection,refreshState}`、整理 dialog と wire/UI の小さな検証モジュール（新規）、`crates/sodactl/src/workspace.rs::{state,mutation}` と `crates/sodactl/src/main.rs:56`、`crates/tui/src/{input.rs,interactive.rs,connection.rs,navigation.rs,view/tab.rs}`、`crates/tui/src/connection/tab.rs::read_selection_state`、`crates/tui/src/view/tab/workspace_management.rs::{manage_displayed_workspace,recover_workspace_management}` と既存 Draft/overlay。根拠は調査「利用入口と適用結果」「既存 UI パターンとの比較」。
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      実装: Vue は通常 sidebar のグループ表示と整理 dialog を追加し、汎用の pane 解決・選択と独立に折り畳みを表示する。IME、別の確定、focus 所有、背景入力遮断、保留中応答・現在状態の読取りをつなぐ。CLI は既存 normal session HTTP と `workspace organize` をつなぎ、削除のプレビューと確認の照合、対象付き JSON を返す。TUI は通常 `Ctrl+B U` の全件管理、入力隔離、確認・取消、同じ実行の描画を確かめる既存復帰をつなぐ。
      検証: 関連 CLI/TUI の release Rust 試験と Web unit で、正規 UUID・op 応答照合、戻る/取消・送信一回・不明の扱い、現在行を残す折り畳み、既存キーの競合と対象外、入力隔離・現行の復帰条件を確認する。Web の型検査は上記配布前ビルドで確認し、実ブラウザの複数入力・フォーカスと実 TTY の一巡は T3 に置く。
      点検: 独立 taskcheck。状態更新で現在選択を変えないこと、厳密な結果分類、入力遮断、送信後の画面所有と既存導線の差分を精査する。

      実績: Web 側は `20261205-native-web-design-parity` で採用 Vue（`Sidebar.vue`・`GroupPickerDialog.vue`・`native-management.ts`）へ統合済みのため、旧再構成 UI 向け WIP 2 件を整理し、`web/tests/workspace-organization.test.ts`・`web/candidate/{native-management,organization-position}.test.ts`（3 files / 16 件）PASS を確認。CLI（`sodactl workspace organize`）と TUI（`Ctrl+B U`）は T2 独立点検 R1 指摘 4 件＋R2 `Limits` 補完を修正し、`sodactl workspace::` 16 件・`sodashitsu-tui --lib workspace_organization` 4 件が全 PASS。

- [x] T3: 固定した配布候補で三つの通常入口を正式確認する fixture と手順を揃える。
      対象: 専用の Python smoke（新規、`scripts/smoke_terminal_workspace_management.py` と `scripts/smoke_terminal_tab_management.py` の TTY/HTTP fixture を参照）、`web/tests/workspace-organization.spec.ts`（新規、`web/tests/harness.ts` と `browser.spec.ts:162,197,208,222` を参照）、`web/playwright.config.ts`、`scripts/smoke` の固定候補分岐、`.aidev/config.yml` の専用 smoke コマンド、`docs/{web,tui,sodactl}.md`。根拠は調査「検証を拡張する起点」。
      依存: T2
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      準備: CLI と外側 TTY が同じ fixture state を使う一巡と、実ブラウザの整理・入力試験を用意する。専用 smoke は固定バイナリーの絶対パスだけで実行し、既存の fixture、通常ログイン、Playwright の設定を再利用する。利用手順にキー、完全 UUID、削除確認・不明照会、範囲を記録する。準備の差分をコミットして別 worktree で正式確認に使う。
      正式検証: CLI と TUI で名前と所属・順を交互に変更し、端・折り畳み・取消・削除後のメンバーの残存を確認する。同じ実行の PID/run と通常入力を追い、通常再起動後に UUID・名前・所属・順・折り畳みが残ることを確認する。旧改名・クイック選択と、関係する既存管理・Git/グラフの表示を変更の波及範囲で確認する。
      正式検証: Web 側で UTF-8、キーボードと IME、確認/取消、背景 PTY へのキー・貼り付け・wheel・pointer の漏れ、他クライアント更新後の表示を観測する。遅延/喪失応答の代表シナリオで、閉じ直し後も更新が二重送信されず、readback が冒頭の操作結果を断定せず、元の選択や focus を奪わないことを確認する。各入口は一連の通常利用で観測し、共通の DTO/異常系は T1/T2 の試験を参照する。
      点検: cross は fixture・配布の接続・手順の不整合を確認する。正式 smoke の結果と T1/T2 の証拠をそろえ、独立最終レビューと修正差分の再レビューへ渡す。

      実績: `scripts/smoke_workspace_organization.py`・`docs/{sodactl,tui,web}.md`・`.aidev/config.yml` を整備し、`cross` 独立点検 R1（5件）修正→R2 `CHECK: ok` / `FINDINGS: 0`。正式 smoke 実行は test 工程でコミット済み別 worktree にて実施。
