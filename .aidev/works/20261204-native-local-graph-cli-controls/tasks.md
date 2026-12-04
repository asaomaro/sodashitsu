# タスク: 通常CLIでローカルの連携の線を設定する

## 実装方針と作業順序

既存 `graph` の読み取りと管理ソケットを使って変更操作を実装し、限定検証を通してコミットする。利用手順と正式結合の準備もコミットし、正式結合はそのコミットの別worktreeで一回行う。依存関係は各タスクの `依存:` に従う。

## リスクとテスト方針

T1は版と結果の相関、送信後の障害判定と共有クライアントに触れるため独立タスク点検を行う。限定検証はCLIの新7操作と変更した共有メソッドを対象とし、正常応答、runのない端末、アプリpaneとの部分指定の衝突、無効な指定、競合・認証拒否、異なる相関、送信後の失敗、更新要求が一回であることを確認する。T2の文書・スモーク準備は、タスク間の引数・出力・入口の整合だけを一回のcrossで点検する。fresh finalは別contextで最終差分・全AC・正式検証証拠を点検する。正式結合は私有サーバーの実PTYで行い、既存のサーバー・TUI・配送の全体試験は繰り返さない。

## タスク

- [x] T1: `graph` の変更7操作、ヘルプと `Method::GraphLinksUpdate` を実装する。既存の設定解決・ルール検証・認証・輸送を再利用し、結果の相関と有界な一行出力を組み込む。実CLIと模擬管理ソケットおよび共有クライアントの限定検証と独立タスク点検を行い、結果を記録してコミット・pushする。
      対象: `graph_reads.rs` の `settings` / `projection` / `resolve_prefix`、新規 `graph_reads/control.rs` と `main` の分岐、`wire.rs`、`management-client/src/lib.rs` の `Method` / `Socket::call_inner`、`crates/sodactl/tests/graph_control_cli.rs`（新設）、`crates/sodactl/src/graph_reads/control/tests.rs`（必要な場合）、`crates/management-client/src/tests.rs`（`primary-notes.md` P1–P7）
      依存: なし
      AC: AC1, AC2, AC3, AC4
- [x] T2: 現行形式の操作・停止の意味・結果不明時の確認手順をCLI利用文書に追記する。正式スモークで既定値・明示値、変更・停止/再開・削除、`show` / `history`、通常の端末入力を観測できるようにする。前回の `plugin_managed` のUID誤検知と実UIDでの結果を検証記録に残す。準備差分をコミット・pushし、test工程の正式別worktreeで一巡して結果を記録する。独立最終レビューとstrictを経て、履歴を保ってmainに統合・pushする。
      対象: `scripts/smoke_graph_control_cli.py`（新設）、`scripts/smoke` / `.aidev/config.yml::smokeCommands`、既存 `scripts/smoke_agent_graph_links.py` の `setup_screen` と起動・ログイン手順、`docs/sodactl.md` の「ローカルグラフと配送履歴を読む」、作業の検証記録（`primary-notes.md` P8–P9）
      依存: T1
      AC: AC1, AC2, AC4, AC5
