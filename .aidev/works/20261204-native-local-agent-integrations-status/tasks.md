# エージェント連携の状態確認

## 方針と作業順序

[設計](design.md)のWS名、入出力、状態語彙、判定表を両タスクの共通契約とする。変更ファイルが重ならないため、製品実装と正式fixture・文書の準備は並行できる。製品実装内でも、公開Rust DTOと管理methodを先に固定し、サーバーとCLIを別のファイル所有で進める。

上流はSol medium、実装・試験準備・独立点検はTerra medium。rootが一次照合、format・検証実行、配布物固定、工程記録とGitを担当する。各タスクは所定の確認後にコミットし、その都度作業ブランチへpushする。

## 検証と点検

- T1は通常WS権限・grant失効・読取境界・秘密の非出力を独立taskcheckする。既存release targetで `cargo fmt -- --check` と、変更したプロトコルの厳密型、管理method、サーバーの状態確認、実CLIの関連試験を限定実行する。T2はスクリプト・登録・文書の契約をcrossで確認する。
- T1検証とコミットを済ませ、両タスクがコミットされた配布候補を固定してから、test工程で別worktreeからの正式smokeを一度実行する。私有HOME・PATH・設定・state・loopback・証明書を使う。証跡はHEAD、配布物とfixtureの識別、コマンド・exit・ログ参照を残す。
- 影響する既存ケースだけを追加で確認する。全server・TUI・他OSの試験や正式smokeは重複させない。新機能は必要な権限・失敗ケースを確認し、全guardの変異試験は加えない。負対照は不具合修正の回帰試験に適用する。既存fixtureとsmoke登録を再利用する。
- crossの後にfreshな独立最終レビューとstrictを通し、必要な修正差分は再点検する。台帳を同期し、履歴保持の `--no-ff` でmainへ統合してpushする。PRは作成しない。

## タスク

- [x] T1: 現行3種の連携状態を有界に読み、通常管理WSとCLIへ結線する
      対象: `crates/protocol/src/{lib,agent_integrations}.rs`（新DTO）、`agent_report.rs::ReportedEngine`・`json::{Limits,parse}`、`crates/management-client/src/lib.rs::Method`、`crates/server/src/runtime/mod.rs::Shared`・`ws.rs` と新規の状態確認・WS処理および限定試験、`crates/sodactl/src/{main,agent_integrations}.rs`（新CLI入口）・既存 `{client,ws_client}.rs`、`crates/sodactl/tests/agent_integrations_cli.rs`（新規、`graph_control_cli.rs` の実CLI接続を参照）。参照 `persist::file::{BoundedFile,ReadPolicy}`、`persist::operation::OperationPool`、`runtime::lifecycle::ConnectionGrant`。根拠 [研究A1〜A3](research.md#実装アンカー)、[一次P3〜P9](primary-notes.md)。
      依存: なし
      AC: AC1, AC2, AC3, AC4

  - 公開DTOとmethodを固定する。サーバーは起動時の `RootSources`、既存workerと読取予算、grantの受付・公開時確認を実装する。CLIは通常接続のURL・CA・セッション指定を使い、表と厳密JSON、異常時の非0を結線する。
  - 限定試験では、設計の状態分布とmatcher、欠落と読取不能、サイズ・JSON予算、特殊ファイルと入場・期限、権限と厳密形状を確認する。私有ダミーのマーカーと秘密値を使い、非実行・非変更・結果とエラーへの非出力も確認する。

- [ ] T2: 正式smokeのfixture・登録と状態確認の利用手順を準備する
      対象: `scripts/smoke_agent_integrations_status.py`（新規）、`docs/agent-reports.md`、`scripts/smoke`、`.aidev/config.yml::smokeCommands`。参照 `scripts/{smoke_server_tls,smoke_app_cli_tls}.py` の実 `soda serve` TLS設定・私有CA・CLI接続。根拠 [研究A4](research.md#実装アンカー)、[設計AC1〜AC4](design.md#受け入れ基準との対応)。
      依存: なし
      AC: AC1, AC2, AC3, AC4

  - 実サーバー・実CLIでの私有fixtureと正式smokeへの入口を用意する。通常ログインで専用CAを指定する実WSSを最低1ケース通せる形とし、表とJSON、検出・登録状態、不明および通常認証の拒否を確認する。マーカーと設定の前後比較、秘密値を含まないことの判定を入れ、正式実行と証跡収集はtest工程へ渡す。
  - 利用手順に状態語彙、サーバーのPATH・所定ユーザー設定の静的確認範囲、現在の手動導入手順への導線を示す。
