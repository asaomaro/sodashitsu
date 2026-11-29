# タスク · 通常 TUI のワークスペース管理

## 実装方針と作業順

作成・改名・確認付き終了・元の実行への復帰を同じ利用経路として受け入れる。確認 digest の生成、TUI での確定と入力復帰、通常入口での観測は一緒に検証して完結するため、一つの work の三タスクに置く。依存の正典は各タスクの `依存:` 行とする。[要件](requirements.md) [設計](design.md) [構造設計](architecture.md)

主担当が一次ソースとの照合、実装、Cargo・製品・fixture の実行、Git 操作とチェック欄の更新を担う。Terra は実装の準備と点検を担当する。確認済みの参照とハッシュは調査記録から辿る。[調査](research.md) [ソース証跡](evidence/research-sources.json)

## 検証と点検

- 主担当は既存 release target で `cargo test --release --locked` と関連ビルドを行い、書式は `cargo fmt -- --check` で確認する。正例の製品・テストバイナリを fixture 実行前に保存し、候補ソース・バイナリのハッシュ、実行コマンド、終了コードを固定して記録する。
- 完成した外側 TTY の VT 画面で利用者が見た結果を、ACK と実 PTY の入出力・PID で実行を観測する。管理 WS は fixture の前提作成と保存構成・run の裏付けに使う。実サービス・実 state・実資格情報を使わず、隔離 state・専用 port で行う。[利用者側の観測規約](../../conventions/e2e-observe-browser.md)
- 背景 run、focus、適用後の分類、復帰と入力遮断などから新しい不変条件を選び、該当箇所だけを変更した候補を再ビルドする。対象 assertion の失敗を生出力・終了コードとともに記録し、対象ソースを `cmp`・SHA・モードで復元確認して保存済みの同じ正例を再実行する。同じケースの再実行は検証件数に加算せず、無関係な負対照は流さない。[回帰の負対照規約](../../conventions/regression-negative-control.md)
- 各タスクの検証と指定の点検後、主担当がローカルコミットして作業ブランチへ push する。T3 の固定バイナリ分岐を含む全三タスクのコミット後に、そのコミットの別 worktree から固定バイナリで `aidev smoke` を実行する。追加ビルドは行わず、結合検証、cross、独立最終レビューと修正差分の再レビュー、strict 検査を揃える。main の取込みで差分に影響した場合は関連検証と点検をやり直す。[リポジトリ規約](../../../AGENTS.md)

## タスク

- [x] T1: actor がワークスペース全体の確認情報を生成し、照合済みの操作を適用する。
      対象: `crates/domain/src/operations.rs::{Edit,Change,SessionDocument::plan}` と `crates/domain/tests/operations.rs`、`crates/protocol/src/local_tui.rs`、`crates/server/src/runtime/http.rs::local_terminal_router` と `http/tab_management.rs` の共通の失敗応答、`crates/server/src/runtime/{http,panes}/workspace_management.rs`（新規）、`crates/server/src/runtime/panes/{mod.rs,hub.rs,tab_management.rs,topology.rs}` と `crates/server/src/runtime/bridge/local_tui/tests.rs`。根拠は調査 F4〜F10。
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC-I1, AC-I2
      実装: domain の三編集と topology への接続、共有 protocol 型、private HTTP と actor の read/commit 境界を実装する。SHA-256 digest の材料を一箇所で捕捉し、表示証明とエラー境界だけを既存タブ管理と最小限共通化する。
      検証: domain の UUID・名前・全 removed・focus と、JSON feature 有効の protocol の厳密な型を確認する。protocol テストは UUID v4 feature を足さず固定 UUID を使用する。
      検証: 実 private WS/HTTP で grant・表示 proof と停止時の空 run、inspect 無副作用、必須 nullable・status・本文上限、背景 run 交代、同数の配下差替え、global focus の None からの変更、app 所有、既存 wire を確認する。
      検証: T1 が既存 `StateFiles::pause_next_domain_save` の entered を観測してから実 HTTP の受け手を切断し、保存ゲートを解放して、受付後も保存と処理が完了することを確認する（既存参考 `runtime/mod.rs::disconnected_workspace_create_and_shutdown_settle_child_domain_save_and_lease`）。適用前の grant 拒否、適用後の grant・停止後エラーの結果不明、rollback 済みの起動拒否を確認する。
      点検: 独立 taskcheck。証明・actor 所有・純粋計画・停止/保存後の結果境界を点検する。

- [x] T2: 通常 TUI に確認画面、結果表示、同一 run への入力復帰をつなぐ。
      対象: `crates/tui/src/{input.rs,interactive.rs,connection.rs,connection/tab.rs,view/tab.rs}`、`crates/tui/src/view/tab/tab_management.rs` の draft・描画・入力所有、`crates/tui/src/connection/tab.rs::{verify_management_focus,verify_managed_child}`、`crates/tui/src/{connection,view/tab}/workspace_management.rs`（新規）と同範囲の試験。根拠は調査 F1〜F3、F9〜F11。
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      実装: N/W/D 操作、inspect と一回送信、接続世代と submitted、共通の入力所有手順、管理 WS の label 通知をつなぐ。復帰情報は子 workspace が所有し、同 workspace 内のタブ移動で保持し、別 workspace・機器・固定対象への明示移動で破棄する。
      検証: UTF-8 draft と制御文字、同一 read の開始・確定・取消境界、既存キー、固定・遠隔の案内と同じ read の通常入力、無効な確認キー、遅延応答、先着する state_changed を確認する。
      検証: 表示元の proof、最新 snapshot と表示接続の focus/run/layout、label のみの再描画、描画と ACK 前の入力遮断、停止画面への復帰、証明不能と残存ゼロの安全終了を確認する。
      点検: 独立 taskcheck。入力所有、復帰情報の寿命、結果分類と再取得、既存タブ管理への影響を点検する。

- [ ] T3: 通常起動の実 PTY fixture と利用手順を整える。
      対象: `scripts/smoke_terminal_workspace_management.py`（新規）、`scripts/smoke` の固定バイナリ分岐、`.aidev/config.yml` の smoke 設定、`docs/tui.md`。参照は `scripts/smoke_terminal_tab_management.py`、workspace-navigation fixture、`web/scripts/observe-tui.mjs`。根拠は調査 F12。
      依存: T1, T2
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      検証: 引数なしと絶対 state dir の外側 TTY から、作成・改名・通常入力・確認付き終了を完成 VT で追う。子に複数タブ・複数ペインを用意し、子内でタブを移動してから終了する。背景タブも含む全子 PID の回収を観測し、元の同一 run に fresh 入力を送り、対象外の実行も残ることを確認する。
      検証: T3 は既存 LocalTap の hold_http_response（参考 `smoke_terminal_tab_management.py::lost_add_reply_case`）で実 upstream HTTP 200 を捕捉してから応答を遮断し、適用済み応答喪失を一回更新・保存・実プロセスで確認する。受付後かつ保存前の切断継続は T1 の entered ゲートの実測結果と突き合わせる。別シナリオで通常再起動の UUID・名前と、最後の workspace の終了で構成・実行が再生成されないことを観測する。固定と実 SSH で案内・管理要求ゼロ・通常応答を確認し、既存の workspace/タブ移動・タブ管理・分割 fixture を候補で確認する。
      検証: AC-I4/I5 の全イベント組合せは T2 の同 read/ACK 前の決定論的試験を使う。T3 は完成確認画面の後に確定/取消と番兵を同 write で送り、元と子の実 PTY 受信記録に番兵がないこと、別途送った fresh 入力だけが届くことを確認する。LocalTap の hold_confirmation で pane_confirm を上流へ送る前に止め、子の pane_ack がまだないことを観測する。その間に送った入力が両 PTY に届かず、解放後に実 pane_ack と描画を通過して fresh 入力が届くことを確認する。pane_confirm の保留を pane_ack 自体の保留と呼ばない。
      点検: cross と独立最終レビュー。候補の固定と起動の同一性、完成画面と実 PTY の観測、隔離と片付けを確認する。

## 進捗の記録

正式受入後に、主担当が既存の workspace-management `1/36` だけを accepted にし、親の T9.02 と `docs/migration/{progress.json,progress.md}` を同期する。固定重みと定義を保ち、`python3 scripts/migration-progress.py --check` と `--json --previous` で受入前の JSON と比較する。
