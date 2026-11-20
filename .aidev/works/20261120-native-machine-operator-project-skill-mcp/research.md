# 調査 — Bの固定プロジェクトの規約とスキル

## 調査の問い

- 固定範囲で再利用できるスキャナ、版、候補ID、資料の読取りはどこか。
- Bの登録から固定対象と認可を取り出し、Aへ結果を公開する箇所はどこか。
- 有限のカタログを他の依頼や通常ログインから分離するには何が必要か。

## 判明した事実

- 通常ログインのWork Inspectionは明示プロジェクトを起点とし、最寄りのGitまでの規約とスキル、認証時に固定した設定先のユーザー・エンジン・システム候補を探す。通常の探索に `TrustedSources::new(None, …)` を使っても、親の探索が残る。規約の優先とファイル上限は既存のスキャナが決める。 [探索計画](../../../crates/work-inspection/src/sources.rs) [利用手順と上限](../../../docs/work-inspection.md)
- `Catalogue` は候補IDのパス・版・実体の照合情報を保持する。候補本文と資料は `read` が型付き要求とスコープを検査する。資料の本文とファイル版は512 KiBまで、SKILL.mdは128 KiB、論理カタログは128 KiB。通常経路では全体16件・512 KiBを保持上限とする。 [カタログ](../../../crates/work-inspection/src/catalogue.rs) [読取り](../../../crates/work-inspection/src/read.rs) [上限](../../../crates/work-inspection/src/limits.rs)
- Bの `tasks::operator::machine::project_read::project_file_access` は現在の依頼の workspace、run、claim、Bで観測した物理実体を照合する。通常ログインの候補は `runtime::work::Record` がユーザーのVerifierと通常のプロジェクト束縛で持つ。遠隔担当の資格の形はB独自の依頼レコード。 [担当のアクセス](../../../crates/server/src/runtime/tasks/operator/machine/project_read.rs) [拡張の依頼](../../../crates/server/src/runtime/tasks/operator.rs) [通常の保有](../../../crates/server/src/runtime/work/records.rs)
- 操作元Aの `project_read::serve` は成功・B由来の拒否について現在の保持ログイン・物理回線・runに結び付く書き込みを行う。部分応答の後に資格が失効した場合は追記なしで閉じる。MCPは元IDと同じCLIの結果型を使う。 [ローカル公開](../../../crates/server/src/runtime/pane_invocation/project_read.rs) [既存の検証](../20261120-native-machine-operator-project-edit-mcp/test-result.md)

## 影響範囲と実装アンカー

- 固定ルートの探索計画を `sources::discover` が使うプロジェクトの候補計画と共有する。通常ログインの親・設定先の走査は独立に維持する。
- B側は `observe_operator_project` の有限IOと `in_project_file_access` の短い所有者・プロジェクト実体確認に接続できる。全カタログの探索・ファイル検証は短い最終ロックに入れず、固定実体と現行の保有物だけを最後に照合する。
- A側は `runtime::operator_requests::project_read::Access`、既存Unixの `ProjectQuery` と同梱CLI、MCPの操作分岐へ接続する。CLIとMCPは同じソケット、タイムアウト、型、結果を利用できる。

## 設計への申し送り

- 既存のスキャナのデータ型と通常ログイン向けルートは共有してよい。Bの固定範囲と通常ログインの探索の区別は、HTTPの名前やAの引数から選び直さない。
- 候補の保持と差し替えをBで所有し、時間と件数を制限する。資料の相対位置、カタログと候補ID、要求のKindや応答の内容を型で確認する。
- 起動時の規約・メモ取込みと作業メモは、依頼元paneを正しく決定した後に独立作業で扱う。UIの新設は必要ない。
