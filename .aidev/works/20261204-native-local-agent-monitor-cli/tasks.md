# タスク · CLIで現在の担当を見つけて確認・待機する

## 実装方針

通常CLIの3入口と境界試験をまとめ、隔離PTYの正式smoke入口と利用手順を次のタスクで揃える。[仕様](design.md) [一次照合](primary-notes.md)

## 作業順序と依存関係

下の `依存:` に従う。Terra mediumが実装と試験準備を担当し、rootが一次照合・実行・工程記録を担当する。各タスクの対象検証と必要な点検を確認してからローカルコミットし、作業ブランチへpushする。T1の独立taskcheckは対象同一性・期限・認証の境界を扱う。T2の実装後にcrossで通常入口・fixture・文書の契約を照合する。

## リスクとテスト方針

- 一覧は報告のない稼働端末も観測候補にし、真の空一覧と観測不能を区別する。readは一致するrunの画面を同じ担当の前後観測で挟み、waitは開始時のrunと最初に観測した担当を保持する。通信途中の対象変更、未知状態、観測失効、観測枠待ちを成功条件から外す。
- T1では既存release targetで `cargo fmt -- --check` と `cargo test --release --locked -p sodactl --bin sodactl agent_monitor::`、既存 `agent_read::` / `graph_reads::` のフィルターと今回の実CLI fixtureだけを一度実行する。追加のfixture試験は3入口と既存セレクターの影響範囲に絞る。T2の準備中は試験入口の構文と文書を点検し、全ケース結合はtest工程の正式smokeで一度実行する。共有経路に変更が出たときだけ対応するcrateの検証を追加する。
- 正式smokeはコミット済みの作業フォルダ外のworktreeで `./scripts/aidev smoke` から今回の入口を選ぶ。通常ビルドの `sodactl` と、変更がない場合は受入済みの `soda` を固定する。私有HOME・tmp・state・loopbackの空きポートに実PTYを起動し、資格情報はfixtureが発行する。所有者検査が意図した実UIDを使うようuser namespaceによるUID変更を避ける。
- 証拠は `test-result.md` に対象HEAD・変更有無・実行コマンド・終了結果・固定配布物とfixtureの識別・ログ参照を記録する。freshな独立最終レビューは最終差分と受入証拠を点検する。修正時は影響範囲を再検証し、独立点検も修正差分に絞る。strict検査と受入台帳の同期後、履歴を保持してmainへ統合してpushする。[PJ規約](../../../../AGENTS.md)

## タスク

- [x] T1: 通常 `agent list/read/wait` とhelpを結線し、CLIの入出力・対象同一性・期限を限定試験で確認する
      対象: `crates/sodactl/src/main.rs::{main,USAGE}`、`crates/sodactl/src/agent_monitor.rs`（追加、限定試験を含む）、`crates/sodactl/src/graph_reads.rs::{current_candidates,projection,current_fork_source,IdSelector}`、同 `graph_reads/wire.rs::{Projection,PaneSelection}`。再利用 `agent_read.rs::observe`、`machines.rs::Server::{connect,request}`、`client.rs::{option_pairs,server,bounded_body}`、`ws_client.rs::Socket`。参照 `crates/server/src/runtime/http.rs::pane_info`、`runtime/panes/snapshot.rs::{PaneInfo,TextSnapshot}`。根拠 P2–P7、仕様「CLIとデータ」「振る舞い」
      依存: なし
      AC: AC1, AC2, AC3, AC4

  - 一覧候補を現在projectionから取り、既存の認証とread-only経路で状態と画面を取得する。構造・上限・同一性を確認してから安全なJSONを1件出力し、入力・認証・観測・期限・対象変更の失敗を既存のstderr契約で返す。
  - 空と観測不能、引数範囲と全paneの接頭辞衝突、別run・別担当、期限切れ応答、現在の末尾行と制御文字、初回一致・unknown・期限、認証拒否を対象の境界試験で押さえる。既存 `agent get/usage/subagents` と共有する範囲は既存のCLI試験で確認する。

- [ ] T2: 既存の隔離PTY fixtureに正式smokeケースを追加し、CLIの利用手順を揃える
      対象: `scripts/smoke_agent_observation_runtime.py` の私有HOME・状態、`native()`、所有PTYのCodex画面・停止起動、`scripts/agent_read_cli_fixture.py::read` の実CLI起動、`scripts/smoke` と `.aidev/config.yml::smokeCommands` の固定配布物向け入口、`docs/agent-observation.md`。根拠 仕様「受け入れ基準との対応」「作業の分け方」
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5

  - 実サーバーの通常認証で一覧→全画面と末尾→同じ担当の状態待機を実行するケースを用意する。既存fixtureの通常shell・停止・再起動・ログアウトを利用し、絞り込みとrun変更による不成功、終了コードとstdout/stderrを観測する。固定配布物を渡す `./scripts/smoke --agent-monitor-cli` から呼べるようにする。
  - 利用手順をhelpと揃え、可視行の範囲、列挙の観測時点、各read/waitの対象固定と観測の限界、`idle` の意味、JSONと終了コードを記す。test工程でrootが正式smokeを実行する。
