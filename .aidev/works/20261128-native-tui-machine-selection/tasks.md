# タスク · 通常 TUI の接続先選択

## 実装方針と作業順

通常 TUI で登録済みの機器を選び、端末を操作して手元に戻る一連の機能を、接続契約・操作と表示・実機相当の結合検証の 3 タスクで受け入れる。利用者の入口で一緒に検証するため、単一 work で扱う。 [要件](requirements.md) [設計](design.md) [構造設計](architecture.md)

- 各タスクの `依存` は準備の開始条件。編集範囲を分け、T2 は一覧と状態遷移、T3 は fixture と手順を準備できる。T1 が構造設計の型・メソッド・エラー分類を共有して署名を固定してから、T2 が呼出しを結線する。チェック済みやコミット済みになるまで待つ必要はない。変更が必要な契約は主担当が両側と確認してそろえる。
- 製品・テスト・fixture の全ソースを凍結し、主担当が現行の経路・固定 TypeScript 版・依存を一次確認する。Cargo は主担当だけが既存の release target に対し `--release --locked` で固定候補のビルド・関連試験を一度ずつ行う。正例 `soda`、`sodactl`、関連テストバイナリを保存し、ソースとバイナリのハッシュ、コマンド、結果を記録する。具体的には root が `cargo test --release --locked -p sodashitsu-management-client loopback`、`cargo test --release --locked -p sodashitsu-tui`、`cargo build --release --locked -p sodashitsu-server --bin soda -p sodactl --bin sodactl` を順に実行する。
- T1・T2 の危険箇所は独立 Terra medium の taskcheck を行う。各タスクの固定正例での検証と T1・T2 の taskcheck が通った変更を、タスク単位にローカルコミットする。T3 の独立点検は全体の cross に含める。コミット済みの別 worktree で固定バイナリを使った対象限定の起動確認を行い、cross と新しいコンテキストの全差分レビューを記録する。修正差分も再検証・再レビューする。 [リポジトリ規約](../../../AGENTS.md)

## 検証方針

- D6 の資格失効は既存の `cargo test --release --locked -p sodashitsu-server --lib private_local_tui_matches_the_actual_root_and_reuses_session_revocation` 一件を追加し、T2の Unauthorized 状態fixtureとGUIのscope失効を組み合わせる。全server試験を重複実行せず、実GUIでprivate lease単独失効まで観測したとは扱わない。

- `cargo fmt -- --check` と management-client の loopback、TUI の接続・入力・投影の関連試験を選ぶ。固定正例で既存の通常起動・タブ選択・画像・復帰と退出の関連検証を行う。隔離サーバー A/B、システムの実 OpenSSH client と既存 Paramiko SSH fixture、実ペイン PTY、外側の通常起動と実 Kitty の観測を結合する。既存の Kitty/Xvfb と X11 の入力・画素補助を再利用する（キー送信は既存の XTest）。実状態と資格情報は隔離 fixture に置き換える。 [利用者が見る場所での観測](../../conventions/e2e-observe-browser.md)
- 負対照は個別の製品条件に絞る。① 一覧開始と同じ read や遷移待ちのキー・貼付けを pane 入力から遮る条件。② B の旧 WS を物理切断し、同じ realm で再接続する前に run だけを交代させたとき、run 照合で入力を止める条件。root が正例を保存した後、各条件だけを一時的に戻したソースを既存 release target で別々に再ビルドする。単体の条件は該当TUIテストバイナリ、実製品を通る条件はsodaの変異バイナリを保存し、その変異バイナリで対応試験が意図した条件で失敗することを確認する。①はT2 fixtureへ単一のread batchとして一覧開始キーと後続UTF-8/貼付けを直接渡す試験を使い、XTestの速度でread境界を保証したとは扱わない。②は隔離A/BのPTY記録で誤った入力先を判定する。生出力・終了コードを保存し、対象ソースを `cmp` で復元確認して保存済み正例で再確認する。関連試験のやり直しに範囲を絞る。 [回帰の負対照規約](../../conventions/regression-negative-control.md)

## タスク

- [x] T1: 通常起動の private Unix 接続から、選択と復帰を証明できる機器中継を組み立てる。
      対象: `crates/management-client/src/loopback.rs::Loopback::{open_via,upgrade}`、`crates/tui/src/connection.rs::Endpoint::{open_socket,connect_http,current_run,send}`、新規 `crates/tui/src/connection/machine.rs`、`crates/tui/src/connection/tab.rs::{TabSelection,Endpoint::read_tab_state,Endpoint::open_tab,TabConnection::verify_reconnected}` と同じ範囲の試験。能力定義の直接参照に必要な場合に `crates/tui/Cargo.toml` と `Cargo.lock` の該当項目。参照は `crates/sodactl/src/machines.rs::Server::{catalog,open_scope}`、`crates/server/src/runtime/http/machines/relay.rs::{admit,admit_websocket}`、`crates/server/src/runtime/bridge/dispatch.rs::path_allowed` / 根拠は調査 F1–F7 と構造設計の共有契約。
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5
      検証: Copy の binding・typed WS route、一覧・open と scoped status に限る owned HTTP、同一物理 ID の path/header、A で完結する資格、遠隔からの private helper 拒否、期限・取消と body 上限を確かめる。構造設計の型と `connect_selected_tab` / `connect_restored_tab` を提供する。候補や接続の不一致、一時的利用不能、遠隔未対応、認証、プロトコル、通信、pane/run、入力結果不明を機械判定できる分類にする。復帰証明では Exact の空タブと新しい run の出現を区別する。接続層の fixture では同一 `Target` に別 realm または失効済み物理 binding を与え、どちらも同じ宛先として採用されないことを確認する。
      点検: taskcheck。scope・物理接続・WS・pane/run の照合順、経路分離、取消の所有、状態とエラー契約を確認する。

- [x] T2: 通常 TUI に一覧と接続先表示を置き、描画・入力の所有を手元と遠隔の間で切り替える。
      対象: `crates/tui/src/view.rs::{run_workspace_tab,run_target}`、`crates/tui/src/view/tab.rs::{Viewer::drive,Viewer::can_reconnect,Viewer::suspend_for_switch,Viewer::display_tab,Viewer::resume_input,Viewer::present,Signals::guard}`、新規 `crates/tui/src/view/tab/machine.rs`、`crates/tui/src/input.rs::{Decoder,route_key}`、`crates/tui/src/interactive.rs::{Interactive::read,Interactive::begin_switch}`、`crates/tui/src/screen.rs` の一覧・見出しと同じ範囲の試験。通常入口の参照は `crates/server/src/bin/soda/launch.rs::open`。退出後にcallerを上書きしない補正は `crates/server/src/bin/soda.rs::report_terminal_exit`（D8、実GUIで発見した追加アンカー） / 根拠は調査 F1、F8–F10 と構造設計「T2 の所有と遷移」。
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      検証: 一つの Terminal で `Ctrl+B m` の一覧・ページ追従・取消・`Ctrl+B q` を、pane 入力不可の待機・切断中にも処理する。候補失敗は候補だけを捨てて Live の元宛先を復帰し、旧投影を解体済みなら新購読・描画・ACK を必須にする。元が Disconnected、または一覧中に元 B の失効・不一致・結果不明を観測した場合はその切断状態へ戻す。稼働中 B の自動復旧の開始・再試行は構造設計の分類と期限を使う。手元の同一 run、空のままの A、新しい run がある A の扱いを確認する。画像・キー・遅延 clipboard・補助状態を切替で解除し、遠隔タブ内 focus は画面内だけに適用する。private 保存・ズーム・分割・履歴・fork・Git・予約・通知・質問・画像貼付けは helper 起動前に利用不可とする。A/B 同一 pane/run UUID を与える Viewer の fixture で、旧 clipboard、入力保留、projection/ACK が接続先の交換を越えないことを確認する。
      点検: taskcheck。単一read batchを直接与えるfixtureでの残りと待機中の入力、取消時の元状態、初回投影/ACK、画像・補助結果の所有、外側 TTY の復元を確認する。

- [x] T3: 通常起動と実 OpenSSH・実 TTY で一連の操作を検証し、smoke と利用手順へつなぐ。
      対象: 新規 `scripts/smoke_terminal_machine_selection.py`、`scripts/smoke` の先頭 case に入る `--tui-machine-selection` と使用法、`.aidev/config.yml::smokeCommands`、`docs/tui.md` とこの work の証跡。参照は `scripts/smoke_machine_ssh.py::{server,catalog,ssh_environment}` の登録・接続設定、`scripts/smoke_terminal_default_launch.py::{outer,enter,leave}` と `scripts/smoke_terminal_local_attach.py::active_without_tcp` の通常 Unix 起動、`scripts/smoke_terminal_inline_images.py::{default_scenario,pixels,press,resize_window}` の実 Kitty と X11 操作、`scripts/smoke_terminal_input.py::{create_pane,restored}` と `scripts/smoke_terminal_tab_reconnect.py::{disconnect,hold_final_output}` / 根拠は調査「影響範囲と実装アンカー」、設計の AC 対応。
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      検証: 固定バイナリの `soda` と `sodactl` のパスを fixture の引数で受ける。smoke の `SODA_TEST_FIXED_BIN_DIR` が指定されれば絶対パス中の実行ファイルを確認し Cargo を呼ばずに渡す。通常の自前ビルド経路は既存の release target を使う。隔離 SSH は一時鍵と host key、システムの実 OpenSSH client から既存の Paramiko SSH fixture を通り、実際のBの soda bridgeへ接続する。SSH fixtureは実行と転送だけを担当し、製品のHello・scope・run・HTTP/WS応答は作らない。対向OpenSSH sshdの導入を前提にせず、その実装との個別の相互運用は今回の検証済み範囲に含めない。引数なしの `soda` と `soda --state-dir ABS` の通常入口を使う。外側 TTY で接続名と nonce、Kitty の実画素、A/B の実 PTY 入力記録を観測する。隔離した A/B の `session.json` を同じ pane UUID の現行形式で用意し、run は実起動時の値を記録する。完全に同じ pane/run の対照は T1/T2 の fixture で確認する。`crates/server/src/runtime/panes/hub.rs::prepare_run` と `crates/domain/src/lib.rs::new_id` が起動時に乱数から run を生成する。利用不可候補と狭い一覧、早い入力・UTF-8・貼付け・取消、一覧中の旧Bの物理切断と同peer/run復旧後の取消復帰、同一 peer の物理再接続・run だけの交代・B の起動主体交代、ローカル復帰・空タブ・新 run の明示選択、資格失効・無効化・世代更新・応答喪失、画像の消去・遅延 clipboard・補助拒否、退出後の TTY 復元と B の稼働を検証する。接続準備、操作、切断時の復帰、未対応操作を利用文書に記す。
      点検: cross と独立最終レビュー。固定候補とソースの対応、実端末の観測、fixture の隔離・後片付け、通常入口とコミット済み別 worktree の smoke を確認する。
