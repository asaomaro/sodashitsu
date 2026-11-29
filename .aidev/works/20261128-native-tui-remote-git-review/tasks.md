# タスク · 選択したSSH先のGitを通常TUIで点検する

## 実装方針

通常TUIで登録SSH先のGitを読み、閉じて同じ現在runへ戻る操作を一つのworkで扱う。接続、閲覧と復帰、実操作の検証と文書の三タスクに分ける。単独で製品受入できる単位がないためsubtaskは作らない。 [要件](requirements.md) [仕様](design.md)

## 作業順序と依存関係

- 本体とfixtureの準備前に、次のTUI crate内契約を固定する。実装ファイルの担当は各タスクの「対象」に記載する。修正で共有契約の調整が必要になった場合は主担当が両側を照合する。 [選択先とHTTP](design.md#選択先とhttp) [表示の所有](design.md#表示の所有)

  | 共有契約 | T1の提供とT2の利用 |
  |---|---|
  | `RemoteCapabilities.git_read: bool` と `pub(crate) fn Endpoint::git_supported(&self) -> bool` | T1が広告を解析し、ローカルは `true`、遠隔は選択bindingの値を返す。T1のGit HTTPも入口で確認する。T2は起動時の `Signals.git_supported` を `true` とし、`attach_viewer` では選択・復元したEndpointの値を設定する。能力なしの `GitKey::Open` は入力停止の前で終了する。 |
  | `pub(crate) enum GitError` の `TargetInvalidated(String)` | 既存 `Rejected(String)` 等を保ち、遠隔で確定したscope・認証・BのPJ失効だけをこの枝に載せる。値は検証済みの既存エラーcode。T2の `fetch` は型で分岐する。中継の `machine_unavailable` は汎用の取得不能で、これ単体で対象失効へ分類しない。 |
  | `Endpoint::{git_project,verify_git_run}` | 既存シグネチャと結果型を維持する。`git_project` は選択Endpointの管理WSで `Option<String>` を返す。`verify_git_run` は元の `Option<Target>` と現在を照合し、`Result<bool, connection::Error>` を返す。HTTP 404は確認不能、正常な非稼働は元が `None` の場合に限って一致。T2は成功POST後のPJ・run照合の不一致や失敗を、遠隔画面の対象失効として扱う。 |

- `依存:` はソース準備を始めるためのタスク間条件。共有契約が文書で確定しており、各ソースとfixtureの準備に他タスクのコンパイル・検証・コミット完了は不要。製品結合と着地には、三タスク共通の検証条件を適用する。外部文書と実装・依存の一次照合は主担当が行う。 [実装アンカー](research.md#実装アンカー)

## リスク / 留意点

- Git専用のHTTPで固定scopeと物理接続を使う。汎用 `Endpoint::send` の遠隔拒否を保つ。通常の失敗と対象失効、statusの404と実在する非稼働、クライアント取消とBの子回収を別々に確認する。 [通信・エラーの仕様](design.md#エラー処理--異常系)
- 投影休止中のrunは成功したPOSTの後と閉鎖時に照合する。管理WSの観測と要求世代を合わせ、観測済みの失効では保留・表示済みの旧内容と旧選択を無効にする。取得の失敗だけでrun交代を検出した扱いにせず、ローカルの取得時点の記録を保つ。 [表示・復帰の仕様](design.md#振る舞いの詳細)
- 同一絶対パスのOS単体確認と製品結合の実証を区別する。私設PIDの身元と名前空間を照合し、入力ログをPJ外に置く。表示済みの旧Git内容の有無は完了VTフレームで判定し、入力の境界は実接続の事象で同期する。 [OS試験](evidence/private-mount-probe.json) [結合の素材](research.md#f7-試験fixtureの再利用範囲q4)

## テスト方針

- 全製品・テスト・fixtureソースがそろった時点で主担当が凍結し、現行の入口、固定TS、依存、隔離状態、キャッシュ済み資産と観測器を直接照合してから実行する。主担当だけが既存release targetで `cargo fmt -- --check`、`cargo test --release --locked -p sodashitsu-tui`、`cargo build --release --locked -p sodashitsu-server --bin soda` と関連検証を実行する。影響範囲にWebがなければ既存 `web/dist` とlockのハッシュを照合して使う。既存のVT観測器、Node、`@xterm/headless` は試験専用。Webの全量buildとテストは不要。server・依存・試験ソースの同一性を確認できる既存中継単体の証跡は再利用できる。新候補の実SSH・実Git・実TTY結合は必ず行う。 [リポジトリ規約](../../../AGENTS.md) [既存VT観測器の記録](evidence/existing-vt-observer.json)
- 固定候補の製品・関係するテストバイナリ、ソース・fixture・配布資産と観測器のハッシュを保存する。同じ候補で変更TUIの単体、既存ローカルGitの通常操作・保留・run交代・旧run・入力を直接確認する。既存 `--git-ui` のWeb buildは使わず、該当する既存Pythonドライバを固定 `soda` で実行する。単体・結合・外部smoke・負対照を区分し、同じテストを再実行した件数は新規合格に加えない。結果にはargv・終了コード・生ログ・観測範囲と未実証項目を残す。 [既存のGit試験入口](../../../scripts/smoke#L356)
- 観測に効く負対照を一条件ずつ作る。正例と同じfixtureを使い、変異だけ入れたソースをreleaseで再ビルドする。期待した誤表示の現在フレームと生出力、実行コマンド、終了コードを保存する。起動失敗・fixtureタイムアウト・別の原因の表示では不成立。各変異ごとに元ファイルを `cmp` とハッシュで照合し、共有targetの実行物を固定正例へ戻して、保存した同じ正例で対応シナリオを再確認する。途中で不具合を直して回帰試験を加えた場合も、修正箇所だけを外した候補の失敗・生出力、復元照合、同じ正例での再確認を行う。 [負対照の規約](../../conventions/regression-negative-control.md)

  1. **N1 宛先固定**。四POSTの遠隔経路だけをAのUnix入口の生パスへ向け、Bに束縛したPJ管理WS・status GETは維持する。同じworkspaceとPJパスを持つAの実Git結果が読み取られ、A固有の番兵がBの現行Gitフレームに誤表示されることで失敗する。
  2. **N2 表示済み結果の失効**。旧Git結果を表示し、保留・未送信要求がない状態でBのPJを変更する。観測したPJ交代時の表示済み内容の消去だけを外す。失効案内と同じ完了フレームに旧番兵が残ることで失敗する。

- 共通の凍結候補が該当検証・N1/N2・各復元後の同正例を満たし、T1/T2の独立taskcheckを確認してから、各タスクのファイルだけを個別にローカルコミットする。taskcheckは各タスク上限2ラウンド。T3の独立点検はcrossにまとめる。crossと新しいコンテキストの最終独立レビューを記録し、コミット済みの作業フォルダ外worktreeで対象 `aidev smoke` を通してstrict検査とdeliverへ進む。修正差分は再点検し、影響する候補・試験・正負対照だけを再確認する。このworkでのpush・PRは行わない。 [リポジトリ規約](../../../AGENTS.md)

## タスク

- [x] T1: 選択済み接続に束縛したGitの四つの読取りとPJ・run確認を実装する。
      対象: `crates/tui/src/connection/machine.rs::{RemoteCapabilities,parse_scope}`、`crates/tui/src/connection/git.rs::{GitError,Endpoint::git_supported,git_read,current_git_run,verify_git_run}`、`crates/tui/src/connection/tab.rs::git_project`。接続・応答・取消の単体試験は同ファイルの既存テストに置く。`crates/tui/src/connection.rs::{send,current_run,open_socket}`、Aの `crates/server/src/runtime/http/machines/relay.rs`、Bの `crates/server/src/runtime/http/files/git.rs` と `git_history/broker.rs` は参照。根拠は調査A1/A2/A4と設計の選択先・HTTP、エラー処理。
      依存: なし
      AC: AC1, AC2, AC3, AC4
      検証: 私設Unix listenerで能力なしの接続開始0、四POSTとpane statusのscope/pin・固定パス、本文相関・上限、A/Bの定形エラー、404と正常非稼働、応答途中での取消と切断を照合する。成功POST後だけ選択PJとrunを照合し、既存の期限内で終える。一般HTTPの遠隔拒否とローカルGitの関連試験、固定候補の新結合、N1/N2と同正例の共通条件を確認する。
      点検: taskcheck。能力、対象・認証、サイズとエラー型、接続と取消の所有境界を検査する。

- [ ] T2: 遠隔Gitを既存の閲覧画面と同じ現在runへの復帰に結線する。
      対象: `crates/tui/src/view/tab.rs::{Signals,handle_action,paused_overlay_event,display_tab}`、`crates/tui/src/view/tab/git.rs::{Requests,RequestTask,fetch,show_git}`、`crates/tui/src/view/tab/machine.rs::attach_viewer` と同ファイルの `RemoteCapabilities` テスト初期化、`crates/tui/src/view/tab/machine/ownership_tests.rs::signals` の `Signals` 初期化。共有キーと入力の起点は `crates/tui/src/view.rs::{keyboard,expiry}`、`crates/tui/src/input.rs::GitKey` と `crates/tui/src/interactive.rs::{suspend_input,ready}` を参照する。根拠は調査A1/A3、F5/F6と設計の表示・復帰。
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      検証: 能力なしの `Open` で入力を継続し、対応ありでは `Open`・閲覧キー・Escを通す。機器ラベルと取得中の表示、既存キー、正常な空と失敗の区別を確認する。PJ世代、選択・要求世代、確定した遠隔失効で既表示・遅延結果を無効にし、通常Git失敗とローカルの表示契約を保つ。同じscopeとrunの復帰、対象交代後の再選択、投影描画・ACK前の入力隔離を照合する。固定候補の新結合、N1/N2と同正例の共通条件を確認する。
      点検: taskcheck。画面と要求の所有、観測後の旧内容、入場・閉鎖の入力、復帰先を検査する。

- [ ] T3: 私設の実SSH・実Git・実TTY結合、通常smokeと利用手順を整える。
      対象: 新規 `scripts/smoke_terminal_remote_git.py`（ドライバとVTフレーム区切り）、新規 `scripts/terminal_remote_git_namespace.py`（私設NSでのサーバー起動・識別・回収）、新規 `scripts/terminal_remote_git_pty.py`（固有出力・PTY受領ログ）、新規 `scripts/terminal_git_readiness.py`（既存LocalTapによるローカル回帰の初回ACK・実PTY fence同期）、`scripts/smoke_terminal_git.py` / `smoke_terminal_git_pending.py` / `smoke_terminal_git_run_change.py` / `smoke_terminal_git_stale_run.py` / `smoke_terminal_git_input_probe.py`（初回起動の同期と、raw受領の前提baselineだけ。既存Gitの期待は維持）、`scripts/smoke_machine_ssh.py::Peer.serve`（B bridge起動方法の私設fixture用差し替え。既定経路を保つ）、`scripts/smoke`（`--tui-remote-git` と使用法）、`.aidev/config.yml::smokeCommands`、`docs/tui.md`、`docs/workspace-git.md`。`scripts/machine_web_fixture.py::{prepare_git,git_snapshot}`、`scripts/smoke_terminal_default_launch.py::outer`、`scripts/smoke_terminal_viewer.py::screen`、`web/scripts/observe-tui.mjs` は再利用先。根拠は調査A4/A5、F7/F8と設計の結合手順。
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
      検証: 絶対パス指定の `SODA_TEST_FIXED_BIN_DIR` では保存済み `soda` を使い、CargoとWeb buildを起動しない。別repoだけをA/Bの同一可視絶対パスへbindし、同workspace/pane IDと実runの違い、B bridgeのB mount NS、Bの実サーバーPIDとwrapper PIDの違いを確認する。私設Gitの履歴・merge、部分PJ、staged/unstaged/untracked/commit差分と異常表示を実TTYで操作し、作業ツリー・index・refs・objectsの前後を比較する。ログとプログラムはPJ外に置く。実バイトを `CSI 2J` から次のclearまで確定して既存の `screen` に実寸法と渡し、現在フレームで取得中・Bの結果・失効を確認する。PJ変更とSSH上の遅延応答、FIFOで停止したGit子の取消・期限・回収、Bのrun交代と物理接続失効は区別して観測する。認証失効と能力なしの観測は使用した私設fixtureの範囲を記録する。閲覧中のキー・貼付け・PageDown/SGRホイールと、新しい復帰WS `welcome` を保持した間の別のキー・貼付け・スクロールはA/Bの実PTYで各0、解放後に現在の表示と投影ACKを確認して一度だけ送ったキーは同じB runで1と照合する。凍結した正例とN1/N2、各復元後の同正例、関連回帰、別worktreeの通常起動を記録する。
      フレームの終端: N2を含め、観測するGitフレームの次のclearが未着なら、実行ファイル・起動識別子・私設TTYを照合したTUIの実PIDに `SIGWINCH` を一度送り、`paused_overlay_event` による再描画の次の `CSI 2J` を待つ。同じ寸法でも信号で再描画できる。観測した列・行数とバイト境界を記録し、次の `CSI 2J` の直前までを完了フレームとする。所定時間内に境界を取得できなければfixture失敗。EOF・無音・タイムアウトは完了フレームや負対照成立の証拠に使わない。 [実装の再描画入口](../../../crates/tui/src/view/tab.rs#L2336)
      点検: crossと最終独立レビュー。実画面・実PTY・子回収を直接観測する手順、負対照の失敗要因、固定配布物・利用手順を確認する。
