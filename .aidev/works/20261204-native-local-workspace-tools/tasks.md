# タスク — 通常TUIとCLIのローカルPJ作業

## 実装方針

通常認証でworkspaceを選び、PJの設定、ファイルの探索・編集・保存結果の確認、Gitの読取りまで進められるようにする。共通の型と通常CLIのworkspace/PJ操作、CLIのファイル/Git、通常TUIの一連の操作、実経路と利用手順の4タスクを一つのworkで扱う。既存の通常APIと有界な型を使い、利用経路の結合検証までまとめて行う。 [要件](requirements.md) [仕様](design.md) [構造設計](architecture.md)

## 作業順序と依存関係

下の `依存:` に従う。CLIのファイル/Git担当はCLIの既存依存を使い、TUI担当が `crates/tui/Cargo.toml` と `Cargo.lock` を所有する。並行着手は実変更ファイルの分離を確認できる場合に限る。主担当が一次資料と依存の照合、検証の実行、aidevの記録とチェック更新、台帳・Gitを担当する。実装の委譲先は担当差分と試験の準備までを行い、実行は主担当へ渡す。必要な独立点検を経たタスクは作業ブランチへコミット・pushする。 [PJの進め方](../../../AGENTS.md)

## リスクと留意点

- PJ操作は実welcome IDの管理WSと通常sessionを使う。書込みの応答欠落では、既知のoperation IDや文書IDの照会、またはworkspace状態の観測へ進む。送出前の拒否、受理中、部分効果、結果不明の区分と、HTTPで変更を自動再送しないことを点検する。 [D3・D5・D7](decisions.md)
- TUIの読取取消、同じTUI実行中の記録、現画面への結果採用は寿命が異なる。 `Ctrl+R` の読取取消、`Signals` を経るdraft/記録の引継ぎ、遅いPJ結果への採用フェンスをT3の独立点検と実経路で確認する。 [D6・D8・D9](decisions.md)
- T1〜T3は型・所有・状態・入力の差分を各 `taskcheck` に掛ける。T4の手順、fixture、正式入口は `cross` と独立最終レビューで確認する。結合検証で製品修正が必要なら該当タスクへ戻し、修正差分を再点検してから配布pairを固定し直す。

## テスト方針

- 主担当が対象範囲の `cargo fmt -- --check`、`cargo test --release --locked`、配布用ビルドを既存release targetで実行する。private HOME/state/port/namespaceと隔離資格を用い、同じ差分への全体試験を重複させない。操作の成否は外側TTYの描画、実PTYに渡った入力とrun/PID、CLIのexitと各stream、実ファイルのbytes、ブラウザーのDOM・フレーム・要求で確認する。 [観測の規約](../../conventions/e2e-observe-browser.md)
- 正例の実配布 `soda`/`sodactl` と必要な試験binaryを負対照より先に保存し、ソース入力、絶対パス、SHA、実行modeを記録する。変更前の利用導線の比較には前workの固定v9 pairを使える。意味のある回帰の負対照では、同じ試験条件で対象の修正だけを外してrelease成果物を作り、狙ったassertが落ちた生出力を残す。変更したファイルを元のbytesとmodeに復元して照合した後、保存済みの同じ正例binaryで同じ試験を再実行する。 [負対照の規約](../../conventions/regression-negative-control.md) [参照pairの調査](research.md)
- コミット済みの別worktreeで同じ配布pairを使い、専用入口から正式 `./scripts/aidev smoke` を通す。結合検証とfreshな独立最終レビュー、指摘差分の再点検、strict検査を主担当が実施する。固定台帳には今回の証拠で受け入れた経路を反映し、T9.04.workspaceに残る独立経路や未検証対象を含めず、台帳checkと前回JSON比較を記録する。 [親台帳](../20261115-native-sodashitsu/tasks.md) [固定台帳](../../../docs/migration/progress.json)

## タスク

- [x] T1: 共通の型と実管理接続IDを使う通常CLIのworkspace/PJ操作を完成させる
      対象: `crates/apps/src/lib.rs`、`crates/apps/src/project_reply.rs`（新規）、`crates/apps/src/api.rs::{ConfigRequest,SourceRevision}`、`crates/management-client/src/lib.rs::Socket::{from_websocket,wait_closed_observe}`、`crates/sodactl/src/main.rs::main`、`crates/sodactl/src/workspace.rs`（新規）、`crates/sodactl/src/workspace/project.rs`（新規）。再利用 `crates/sodactl/src/client.rs::{server,http,json_response,response_bytes}`、`machines.rs::Server::{connect,request}`、`ws_client.rs::Socket`。参照 `crates/server/src/runtime/http.rs::{state,create_workspace,workspace_operation}`、`http/apps.rs::{catalog,change,operation}`、`apps/catalog.rs::Broker::catalog`、`apps/journal.rs::Record::value` / 根拠: research A1・A2、primary P8–P9・P13・P16–P18・P21–P22・P25
      依存: なし
      AC: AC1, AC6
  - 作成・改名・確認付き終了・一覧とPJ get/set/clear/operationを、厳格な完全ID・引数と通常TLS/Host/Origin/認証に結線する。既存 `Failure` を包むworkspace専用の結果出力で、stdout成功JSONとstderr失敗JSON、終了コード、phaseと既知IDを区別する。closeのBusyは状態を観測できる部分効果として扱う。
  - catalogの対象workspace・epoch・revisionとconfig journalのID/domain・状態・内側JSONを別々の予算で検証する。実welcome IDと同sessionのWSをHTTP操作期限まで管理し、Ping/状態/切断を処理しながらchangeを一回だけ送る。no-op、競合、切断の送出前後、期限内の同ID照会、成功journalと最新stateの組を限定試験で押さえる。D9でTUIが比較するrevisionを型から取得できることも点検する。

- [x] T2: 通常CLIのファイル6操作とGit四読取りを完成させる
      対象: `crates/sodactl/src/workspace.rs` のdispatch、`crates/sodactl/src/workspace/files.rs` と `crates/sodactl/src/workspace/git.rs`（追加）。再利用 `crates/workspace-files/src/{requests,replies,status,limits}.rs`、`crates/workspace-files/src/git_worktree.rs::WorktreeDiff::valid_for`、`crates/protocol/src/{git_history,git_diff}.rs`。参照 `crates/server/src/runtime/http/files.rs::routes`、`http/files/git.rs::{history,changes,commit_diff,worktree_diff}`、`files/write.rs::save_before` / 根拠: research A1・A2、primary P5–P7・P10・P15・P24
      依存: T1
      AC: AC2, AC3, AC4, AC6
  - 照合したworkspace→scopeを一覧・検索・読込に使い、path・本文版・省略情報を検証して読込由来の文書IDを返す。保存はその文書IDと最大512KiB+1まで検査するUTF-8 stdinから一回送出し、応答喪失後は同IDのstatusだけを照会できる。保存先を上書きするworkspace/path指定は入力検証で落とす。
  - `save` のsaved/acceptedと、rejected/partial/unknownの失敗、`status` のobservedを分ける。検証済みreceiptが得られた失敗は完全なreceiptを付け、応答喪失でreceiptがない結果不明でも既知の文書IDを出し、最後に検証したreceiptの有無を区別して同IDでstatus照会する。stdin上限、異なるID/path・不正応答、committedからの終端、部分効果と結果不明を限定試験で点検する。Gitはversion/workspace/commit/modeと型による整合を検証し、指定pathを型付き要求へ束縛する。担当用 `work file/git` の既存入口と通常認証が混ざらないことも確認する。

- [x] T3: 通常TUIでPJ設定・ファイル編集・結果確認から端末へ復帰する
      対象: `crates/tui/Cargo.toml`、`Cargo.lock`、`crates/tui/src/connection.rs::Endpoint::{request,connect_http}`、`connection/local_workspace.rs`（追加）、`view/tab/local_workspace.rs` と `view/tab/local_workspace/{editor,render}.rs`（追加）、`view/tab.rs::{Signals,Viewer,pause_for_overlay,paused_overlay_event,reconnect,display_tab,finish_switch,is_boundary}`、`input.rs::{Action,Overlay,route_key,Paste}`、`input/extended.rs::ExtendedKey`、`interactive.rs::Interactive::{begin_overlay,suspend_input,quarantine_batch_tail}`、`view.rs::run_target`、`crates/server/src/bin/soda.rs::report_terminal_exit`。再利用 `connection/tab.rs::TabConnection::{management_connection_id,project_generation}`、`connection/git.rs::Endpoint::verify_git_run`、通常入口 `crates/server/src/bin/soda/launch.rs` の `run_workspace_tab` / 根拠: research A3–A5、primary P3–P5・P10–P12・P16・P19–P20・P23–P24、decisions D6・D8・D9
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  - `Ctrl+B` → `w` からPJ・一覧・相対パス・検索・閲覧・編集・記録を結線する。原文と表示を分け、混在CRLF/LF、TAB、全角、cursor、分割貼付、狭幅を扱う。確定/取消の同read末尾、分割prefixとTab、古いmouse/wheel、modalだけのpaste上限、dirty時のquit確認とSignalの出口を限定試験で押さえる。
  - controllerの読取を `Ctrl+R` で取消し、要求世代を退役してloadingを解除し、Escで最後の安定画面へ戻る。送出済み結果とdraftは `Signals` の有界な `WorkspacePersistent` に置き、Viewer/Controls更新、同tab再接続、期限とowner失効をまたぐ寿命を点検する。保存は一文書一回。遅いsavedは元記録を更新し、現owner・文書/lease・編集revision・全文hashのすべてが一致する時だけdirtyを解除する。
  - PJ設定の最初の希望値generationを固定し、後続PJ遷移/owner失効で自動採用を退役させる。最新state確認後の同epoch・同workspace catalog revisionが成功journal内revisionと一致し、候補generationが現値の場合だけ採用する。自己変更と後続ABA、別publication/不明応答、旧file権限の失効を限定試験で区別する。切断ではmodalを退役して同認証・同tabに有界復帰し、描画ACK後にのみ通常入力を許可する。失敗やSignalでは元の終了理由と既知IDを報告する。

- [ ] T4: 実配布pairの利用経路・負対照・正式スモークと利用手順を揃える
      対象: `scripts/smoke_terminal_local_workspace.py`（追加候補）、`scripts/smoke` の専用入口、`.aidev/config.yml::smokeCommands`、`docs/{sodactl,tui,workspace-files}.md`、`crates/sodactl/src/main.rs::USAGE`（workspace全コマンドの利用案内）、`test-result.md`（実行記録）。再利用 `scripts/smoke_terminal_workspace_management.py::run_case`、`scripts/smoke_terminal_agent_fork.py::LocalTap`、`scripts/smoke_terminal_file_transfer.py::main`、`scripts/smoke_terminal_{git,git_pending,git_run_change,questions}.py`、`scripts/smoke_files.py`、`web/tests/{files-ui,files-integration,files-family}.spec.ts` / 根拠: research A5・A6、primary P3–P4・P10–P11・P20・P24、design「受け入れ基準との対応」
      依存: T2, T3
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  - 引数なしと `soda --state-dir ABS` の通常両入口、同じ通常サーバーへの認証済み `sodactl workspace`、実PTYとGitを使う。確認付き操作からPJ再起動保持、一覧/検索・編集/保存・status、通常のGit四読取りまで追う。保存応答喪失、画面の取消、旧対象の退役、PJの後続ABA、元runの入力境界と描画ACKを実経路または隔離された遅延fixtureで確認する。
  - 既存Vue、通常TUIのGit・送信・質問、担当用CLIを回帰確認し、正例・実負対照・同正例再通過と別worktreeの正式スモークを記録する。利用手順に入口、対象、確認、既知IDでの照会を残す。T1〜T3の実装完了後、T4はtest工程で消化してよい。その場合はcoding承認時に未チェックで残し、主担当が消化工程を決定記録へ記す。T4の手順・fixture・証拠はcrossに渡す。
