# 設計 — 接続先Bの固定プロジェクトのコミット差分

- 現行端末Actorの専用POST `/api/v1/internal/work/operator-project-git-commit-diff` を使う。元のworkspace、依頼、run、引受、照会IDに、完全なコミットID（SHA-1またはSHA-256）と相対ファイル名またはnullを加える。本文の上限は既存のGit差分と同じ16 KiB。
- Bが選定した物理リポジトリ・固定プロジェクトの同じFDを使い、まず既存の固定プロジェクト履歴の150件以内に指定IDがあることを照合する。参照はHEADを含むBの現在のローカル参照。通常差分と同じくコミットに記録された第一親と、ルートコミットは空のツリーと比較する。指定ファイルは固定範囲内の相対位置。履歴に載ったIDでも差分が空の場合がある。
- 応答は元の4識別子、コミットIDと相対ファイル名、型付き結果。結果は `diff` とパッチ（空文字を含む）、`commit_not_found`、`not_repository`。パッチと履歴のGit生出力はそれぞれ1 MiB。応答JSONの3 MiB上限と制御文字の扱いは通常の差分と共通。範囲外、未知、一覧の上限後のIDは同じ `commit_not_found` を返す。
- 2秒の既存のB交換期限、Gitと固定PJの共有枠、公開確認用の予約を使う。Gitの枠とファイル処理の枠を子プロセス回収まで保持する。履歴を生成したGitメタデータの同じ安定実体または不存在を再確認した後、固定プロジェクトの論理名と安定FD、現行資格を再確認する。

## 受け入れ

- AC1 完全なコミットID、第一親とルート、ファイル指定の有無、空、リポジトリなしを確認する。同じ範囲で150件目のIDで差分を取得でき、新しい該当コミットを足して151件目になると、現在の履歴で再照合した同じIDが `commit_not_found` になる。
- AC2 現行端末Actorと元run、追加欄・越境・他の経路の拒否を検証する。固定範囲外の既知IDと未知のIDを同じ結果にする。
- AC3 実子を残した期限切れで両枠を保持し、物理回収後に使えることを確認する。Gitメタデータ交換の409と復元後の成功、固定プロジェクト交換の409と復元後の元資格の404を確認する。
- AC4 隔離した実OpenSSH、両SDKと実Gitで、同じ固定範囲とファイル指定に対する通常の結果・パッチとの一致を確認する。範囲外の既知IDと未知IDは同じ `commit_not_found`。選んだ対象内コミットの空差分は `diff` と空文字。作業ファイルとGitのHEAD・indexが変わらないことを確認する。

## 依拠する既存の事実

- 通常のコミット差分はGitオブジェクトのタイプを確認し、記録された第一親またはルートで比較する。 [既存の比較処理](../../../crates/server/src/runtime/git_history/diff.rs)
- 固定プロジェクト履歴の発見とGitの上限は既存の通常履歴を共有する。 [履歴の設計](../20261120-native-machine-operator-project-git-history-b/design.md) [Git枠](../../../crates/server/src/runtime/git_history/broker.rs)
- 既存の端末Actor専用Git経路に、Authと実体検査、共有枠を持つ経路がある。 [端末Actorの経路](../../../crates/server/src/runtime/bridge/dispatch/operator.rs) [実OpenSSHの試験](../../../scripts/smoke_machine_operator_project_git_status.py)
