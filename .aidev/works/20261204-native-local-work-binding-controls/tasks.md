# 通常CLI・TUIの会話作業先とメモのタスク

## 実装方針

通常認証で現在の会話に明示したローカルPJを固定し、メモの保存と再開までを一つのworkで扱う。共通の通常HTTP契約、CLI、TUI、配布経路の結合検証を、個別に検証可能な4タスクに分ける。公開契約と保存・復帰を共に検証するため、子workへの分割は行わない。[要件](requirements.md) [設計](design.md) [構造](architecture.md)

## 作業順序と依存関係

下の `依存:` に従い、番号順に直列で進める。Terra mediumの実装担当は担当範囲の読取りと編集、試験の準備までを行う。主担当（root）が一次資料・依存の照合、実行、配布pairと負対照の固定・実施・復元、aidevの記録・承認・チェック更新、台帳・Gitを所有する。必要な点検を終えた各タスクをコミットし、作業ブランチへpushする。[PJ規約](../../../AGENTS.md)

## リスクと点検

- 確認から受付までの交代、受付から実renameまでの失効、返信から画面採用までの交代を別々に扱う。サーバー側の公開guardはSourceを一回取得し、Clients/Auth、run、報告gateの順で実renameまで保持する。重いFS検査、確認表ロック、await、Source・認証の再取得はその内側に置かない。[P23–P24](primary-notes.md#L48)
- 結果不明の再照会は現在値を観測する。送出分の因果を判定したり、旧下書き・権限を復活させたりしない。通常CLIの別プロセスは同一認証セッション、通常TUIは実管理接続と現画面を使う。担当ペイン用MCPと通常PJ/Gitの境界を各変更で点検する。[D3–D4](decisions.md)
- T1〜T3はそれぞれ `taskcheck` を行う。T4のfixture・手順・ヘルプ・起動入口は全体の `cross` とfreshな独立最終レビューで点検する。結合検証で製品修正が必要なら該当タスクへ戻し、修正差分を再点検してから共通の配布pairを固定し直す。

## テスト方針

- 主担当は既存のrelease targetで `cargo test --release --locked`、`cargo fmt -- --check` と対象の配布ビルドを実行する。 `cargo fmt --all` は使わない。隔離したHOME/state/port/namespaceと試験資格を使い、関連範囲のテストと固定pairの起動確認を使い分ける。同じ差分への全体テストの重複を避ける。[PJ規約](../../../AGENTS.md)
- 負対照を作る前に実配布 `soda`・`sodactl` と必要な正例のテストバイナリーを保存し、入力ソース、絶対パス、SHA、実行modeを記録する。負対照では対象の修正だけを外してビルドし、対象のRust試験が意図したassertで失敗した終了101と生出力を記録する。配布経路の負対照も、変異した実バイナリーの狙った観測の失敗を確認する。変更ファイルを元のbytesとmodeへ正確に復元して照合し、保存済みの同じ正例バイナリーで同じケースを再実行する。[負対照の規約](../../conventions/regression-negative-control.md)
- 負対照の対応は次の3ケースを最低限とする。N1/T1の通常HTTP試験はprepare後に同runの会話をA→B→Aと交代し、確認IDの捕捉済みproofをジョブへ渡す結線を受付時の現在proofの再捕捉へ戻すと、旧確認IDの拒否と未変更assertが落ちる。N2/T1の保存試験はearly authorization後・actual rename前にreport/接続を失効し、publication guardだけを外すとメモ実バイト未変更assertが落ちる。N3/T3の採用試験は保存応答を遅延して画面/編集所有を交代し、採用フェンスだけを外すと新下書きのdirty・本文保持assertが落ちる。rootは実装された試験名と変異箇所を実行記録へ結び、回帰を捕まえない負対照を合格にしない。
- コミット済み別worktreeの専用入口で正式 `./scripts/aidev smoke` を通し、固定pairの証拠、cross、freshな独立最終、修正時の再点検、strict検査を主担当が記録する。受入証拠に基づいて固定進捗JSONと生成Markdown・親台帳を同期し、`python3 scripts/migration-progress.py --check` と前回JSON比較を残す。重みや既存の基準を変更せず、範囲外の経路を加算しない。[PJ規約](../../../AGENTS.md) [親台帳](../20261115-native-sodashitsu/tasks.md) [進捗JSON](../../../docs/migration/progress.json)

## タスク

- [ ] T1: 共有の通常HTTP契約とサーバーの確認・確定処理を完成させる
      対象: `crates/protocol/src/work_binding.rs::{Scope,Action,Request::parse,Status::encode}`、`work_memory.rs::{Action,Request,Reply::parse_fields,Name,ContentVersion,Text}`、`crates/server/src/runtime/http/work.rs::{routes,binding,binding_error,error_parts}`、`http/work/memory.rs::{execute,limit}`、`runtime/work_binding/mod.rs::Broker::{submit,admit}` と `run`、`transaction.rs::{Project,Job::live,Job::plan,Job::perform}`、`storage.rs::write`、`memory.rs::Access::write`、`panes/work_binding.rs::BindingScope`、`caller.rs::CallerGrant`、`lifecycle.rs::ConnectionGrant::owner_current`。再利用 `Source::with_workspace_epochs` と `crates/persist/src/atomic.rs::PreparedWrite::commit_with_publication`。回帰入口 `http/work/{binding_tests,memory_tests}.rs`、`runtime/work_binding/{tests,memory/tests}.rs`、`runtime/panes/tests/work_binding_scope.rs`、`runtime/bridge/service_tests.rs`、`scripts/smoke_pane_invocation.py` の `--work-binding` / `--work-memory` のHTTPヘルパー。根拠は research A1–A5・A8–A9、primary P1–P10・P15・P20・P23–P25
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5
  - 通常用の厳密な要求/応答型、認証とエラー変換、照会・準備・確定・メモを結線する。旧形の無確認public mutationを拒否し、担当ペイン用の型とブリッジ拒否を維持する。prepareは応答容量を先に検査し、確認IDの5分・全128件・セッション16件、非更新の `owner_current` による整理、一回限りの設定/解除と再利用可能なメモ確認範囲を実装する。
  - 元の報告と対象PJを捕捉し、既存の枠・writer・StateFiles・公開処理につなぐ。固定版、実run・報告、対象PJの世代と実体、実接続を受付と公開で照合し、設定/メモの対象を取り直して置き換えない。古い固定の解除は元の現在性と照会した版で保護する。通常再起動・drain、確認IDの並行消費、会話/PJのABA、実rename直前の交代、メモの版・実体・権限を限定試験で押さえ、既存HTTP fixtureは現行要求へ更新する。

- [ ] T2: 通常CLIで固定・メモ保存・再照会を一巡させる
      対象: `crates/sodactl/src/workspace.rs` の通常コマンド分岐・`Error`、`crates/sodactl/src/main.rs::main`、`machines.rs::Server::{connect,request}`、参照 `project_read.rs::{Query::parse,observe_memory}` と `work_mcp.rs`、T1の共有通常HTTP型。根拠は research A1・A6、primary P11・P20・P25
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5
  - `workspace binding` と `workspace memory` を通常認証へ結線する。完全ID、期待版、確認ID、TLS/CAとbounded UTF-8 stdinを扱う。 `connection_id:null` と同じ通常セッションを使う別プロセスの準備・確認・変更を、管理WSを残さず行えるようにする。操作の結果は共有デコーダーで相関を検査し、出力先・終了コード・既知の対象・版を設計どおり区別する。
  - 欠落/重複入力、Cookieなし・別認証、相関しない応答、送出前拒否、送出後401や応答喪失、既知の元・固定版とメモ名からの観測を限定試験で確かめる。担当ペイン用入口への代行と変更の自動再送を行わない。

- [ ] T3: 通常TUIで会話の固定・メモ編集・結果確認から同じ端末へ戻す
      対象: `crates/tui/src/view/tab.rs::{Signals,Viewer,pause_for_overlay,paused_overlay_event,finish_switch}`、`view/tab/local_workspace.rs` と `local_workspace/{ui,editor,render}.rs` の編集・復帰の部品、`view/tab/schedule.rs` の確認、`connection/local_workspace.rs` のHTTP、`connection/tab.rs::Endpoint::{read_selection_state,workspace_choices,read_tab_state}`、`input.rs::{Action,Overlay,route_key,Paste}`、`input/extended.rs::ExtendedKey::{allows_workspace_open,allows_local_workspace}`、`interactive.rs::Interactive::{begin_overlay,suspend_input,quarantine_batch_tail}`、`view.rs::Controls`。通常起動の参照は `crates/server/src/bin/soda/launch.rs::run_workspace_tab`。根拠は research A7・A9、primary P12–P14・P19・P22
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  - 通常の両起動に `Ctrl+B b`、実管理接続付きHTTP、固定・候補・版、設定/解除の単独 `y`、メモの一覧/編集/一回の `Ctrl+S`、記録の再照会と明示採用を結線する。既存Editor・描画を使い、ファイル512 KiBとメモ256 KiBを分ける。プレーンとCSI-uのキー、改行・TAB・貼付、非通常表示のconsumerを揃える。
  - `Signals` の送出ジョブ1件、本文なしの結果記録4件、下書き1文書と現在の観測本文1件を所有し、画面読取りの取消と分ける。元・接続・画面・編集版・確認IDの相関と `check` を用い、データ交代時の旧下書き退役、応答喪失後の観測、狭幅・同read末尾・分割貼付・マウス隔離、描画ACK後の同run入力を限定試験で確かめる。

- [ ] T4: 実配布pairの利用経路と正式スモーク・利用手順を揃える
      対象: 通常経路のfixture `scripts/smoke_terminal_local_work_binding.py`（追加）、`scripts/smoke` の専用入口、`.aidev/config.yml::smokeCommands` の登録、`docs/{sodactl,tui,work-binding,work-memory}.md`、`crates/sodactl/src/main.rs::USAGE`、主担当の `test-result.md`。再利用 `scripts/smoke_terminal_local_workspace.py`、`scripts/smoke_terminal_workspace_management.py::{setup,launch,one_outer_read,frame,normal,fence}`、`scripts/smoke_pane_invocation.py`。根拠は research A8、primary P15–P16・P21・P25、design「受け入れ基準との対応」
      依存: T2, T3
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC-I1, AC-I2, AC-I3, AC-I4, AC-I5
  - 固定配布pairで、実CLI・通常両TUI入口・内外TTY/PTY・実report-hookから、別PJへの固定とメモ作成/更新、解除および再起動・再報告後の再読取りを試験する。前後に実ファイルのbytes、CLIの各stream/exit、外側の描画と同runへの実入力を観測する。確認後の会話/PJのABA、実体・認証/接続交代、応答喪失と観測、操作者を断定しない表示、古い応答・貼付・同read末尾が別対象や背後PTYへ漏れないことを試験する。
  - 実TTYのwindow sizeを狭幅へ変更して戻し、長い名前・日本語本文をスクロールし、対象と有効な操作の表示・保存の実バイトを観測する。元runのstop/startと実管理接続の切断も与え、旧入力の内PTY未受信、元対象付き案内、明示再選択後の新run描画ACKを外側で確認し、その後の新入力だけが選択した実runへ届くことを確かめる。
  - 既存の担当ペイン用MCP、通常PJ/ファイル/Git・入力を回帰確認する。受入に使う固定pair、実負対照と復元、別worktreeの正式スモークを記録する。手順とヘルプには通常認証での入口、明示した対象と版、結果不明時の再照会を載せる。製品挙動の修正は該当するT1〜T3に戻す。
