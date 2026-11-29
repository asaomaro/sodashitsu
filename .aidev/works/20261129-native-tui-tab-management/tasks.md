# タスク · 通常 TUI のタブ管理

## 実装方針と作業順

通常 `soda` でタブを追加し、名前を変え、実 PTY で作業し、確認して閉じ、元の実行へ戻る一連の操作を単一 work で受け入れる。既存の private HTTP、actor、domain、通常保存、TUI 描画・ACK の責務に沿って 3 タスクで進める。architecture 工程は省略し、サブ work は作らない。[要件](requirements.md) [設計](design.md)

`依存` はソース準備の開始条件。T1/T2 は設計で確定した共有型を、T3 は確定したキーと実行条件を使って、所有範囲内のソースを準備できる。結合の前に主担当が契約の整合と既存コード・固定参照の出所を確認する。全ソースを凍結した候補について、主担当が Cargo、製品、テスト、fixture の実行を担当する。

## リスクと点検

- T1 は型付き拒否、適用後の結果不明、close の停止副作用、grant 失効を独立 taskcheck で点検する。design の独立点検 R1/R2 は、最後の限定的な文面修正を主担当が確認して閉じた。分類の実装を T1 と別コンテキストの最終レビューで再点検する。[判断記録 D6/D7](decisions.md)
- T2 は停止タブの navigation、古い実行への入力遮断、遅い応答、同一 read batch の残り、再描画と ACK を独立 taskcheck で確認する。T3 は全体 cross に含める。最終レビューは別コンテキストで全差分を確認し、修正差分も再レビューする。

## テストと着地

- `cargo fmt -- --check`、JSON 有効の protocol `local_tui`、server の private route/actor、TUI の入力と接続・復帰の関連試験を対象にする。主担当が既存 release target に対して `--release --locked` でビルド・試験し、正例の `soda`、必要な `sodactl`、関連テストバイナリを保存する。候補のソースと実行バイナリのハッシュ、コマンド、終了コードを記録する。
- 隔離 state、port、資格情報、実 TTY で試す。画面の合否は外側 TTY の完成フレームで観測し、実 PTY の入力・出力と runner の ACK を合わせて照合する。テスト側の管理 WS は構成と run の証拠および前提作成に使う。再起動での保存と、終了後の同一生存 run 復帰は別に観測する。[利用者が見る場所での観測](../../conventions/e2e-observe-browser.md)
- 負対照は表示 proof の古い対象拒否と、確認・取消と同じ read batch の後続入力を遮断する条件を対象にする。競合で不具合を直した場合は修正ごとに対応する負対照を追加する。正例を保存してから対象の修正箇所だけを戻したソースをビルドし、該当のテストまたは実製品の fixture が対象の挙動で失敗することを確かめる。生出力と終了コードを記録し、対象ソースを `cmp` で復元確認して同じ保存済み正例を再実行する。[回帰の負対照規約](../../conventions/regression-negative-control.md)
- 検証と必要な独立点検を通した差分をタスク単位でローカルコミットし、作業ブランチへ順に push する。結合試験、コミット済みの別 worktree での固定バイナリ smoke、cross、独立最終レビュー、`coverage --strict` と `verify --strict`、進捗検査がそろってから履歴を保って main へマージし push する。main 取込みで影響が生じた場合は関連検証と独立点検を再実施する。[リポジトリ規約](../../../AGENTS.md)

## タスク

- [x] T1: 既存の表示証明と構成編集を使い、ローカル限定のタブ管理要求を処理する。
      対象: `crates/protocol/src/local_tui.rs` の `TabManagement*`、`crates/server/src/runtime/http.rs::{local_terminal_router,receive_body,edit_displayed_terminal_tab}` とエラーの sanitizer、`crates/server/src/runtime/panes/{mod.rs,hub.rs}` の `TerminalTabEdit` と表示 proof、`crates/server/src/runtime/bridge/local_tui/tests.rs`。参照は `crates/server/src/runtime/panes/topology.rs::{State::plan_edit,State::apply_change_report}` と `crates/domain/src/operations.rs::Edit`。根拠は調査 A1、F1–F5 と設計の通信節。
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5, AC6
      検証: private route と 128 KiB 上限、16 KiB UTF-8 名、停止時の空 proof、古い digest・run・全 pane 集合、public/remote の拒否、既存 Zoom/Split を確認する。適用前の型付き 401/409/429 と適用後の 503 結果不明、grant 再検査、Close の停止後失敗、起動拒否の例外を対象にする。publication 不在から副作用なしを推定しない。
      点検: taskcheck。型と status、適用前後の分類、全 pane 集合と可視 run の役割、アプリ所有、既存経路の範囲を確認する。

- [x] T2: 通常 TUI に操作画面と入力復帰を結線する。
      対象: `crates/tui/src/{input.rs,interactive.rs,navigation.rs,connection.rs,connection/tab.rs,view.rs,view/tab.rs,view/tab/}` のキー処理、`TabConnection` metadata、`Viewer::{is_boundary,handle_batch_action,display_tab,finish_switch,resume_input}` と同じ範囲の試験。自然終了の表示が必要な箇所は `crates/server/src/bin/soda.rs::report_terminal_exit`。根拠は調査 A2/A3、F6–F10 と設計の操作・復帰節。
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      検証: `c`、`,`、`&`、UTF-8 draft、名称のみの現在表示、確認の `y`・Enter 非破壊・取消、同一 read batch、停止タブの navigation を確認する。送信を一度に限り、結果不明・遅い応答・他クライアントの選択・元 run の交代で古い選択や保留入力を使わない。子タブから元の同一 run へ戻る経路、最後のタブを閉じたときの正常終了、遠隔と固定タブで送信前の案内を確認する。
      点検: taskcheck。操作と接続 epoch、復帰先の所有、描画と ACK の前後、通常のキーと貼り付け、遠隔と停止・固定タブの回帰を確認する。

- [x] T3: 実 PTY の一連の操作を fixture にし、smoke と利用手順へつなぐ。
      対象: 新規 `scripts/smoke_terminal_tab_management.py`、`scripts/smoke` の `--tui-tab-management`、`.aidev/config.yml::smokeCommands`、`docs/tui.md`。参照は `scripts/smoke_terminal_tab_navigation.py`、`scripts/smoke_terminal_default_launch.py`、`scripts/terminal_git_readiness.py`、`scripts/smoke_terminal_machine_selection.py`、`web/scripts/observe-tui.mjs`。`docs/migration/{progress.json,progress.md}` と親 work `tasks.md` の T9.02 は主担当が同期する。根拠は調査 A4/A5、F11 と設計の作業境界。
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      検証: smoke の固定バイナリ分岐で `SODA_TEST_FIXED_BIN_DIR` の絶対パスと必要な実行ファイルを確認し、Cargo の探索・ビルドと Web build より前に fixture を実行する。通常 `soda` と `soda --state-dir ABS`、子での実入力と元の同一 run、改名と再起動保存、明示確認・取消、最後のタブ、遠隔と固定タブの拒否を観測する。競合や通信断で決定的な注入が必要な箇所は T1/T2 の対応試験の結果と突き合わせる。
      点検: cross と独立最終レビュー。固定候補の同一性、通常入口での画面と実 PTY の観測、fixture の隔離と片付け、別 worktree の smoke を点検する。

## 進捗の記録

T9.02 の残る構造編集 `1/12` を、タブ・ワークスペース・ペインの各 `1/36` へ分ける。主担当が基準を v2 に更新し、移行理由を記録する。重みの合計と既存受入状態を保った基準変更を受入更新と別にコミットし、cross で確かめる。正式な受入後にタブだけを accepted とし、親台帳と生成文書を同期する。`python3 scripts/migration-progress.py --check` と、`--json --previous` で受入前の同一 v2 JSON との比較を通し、基準変更の再算定と受入実績を区別する。
