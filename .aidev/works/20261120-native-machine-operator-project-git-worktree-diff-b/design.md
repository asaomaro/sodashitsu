# 設計案 — 接続先Bの固定プロジェクトの未コミット差分

- 端末Actorの専用POSTを `/api/v1/internal/work/operator-project-git-worktree-diff` に追加する。照会には元のworkspace、依頼、run、引受、照会ID、`mode` と `path` が入る。比較の値は `staged` と `unstaged`。パスはファイル名一件、または固定PJ全体を表す `null`。通常Gitと同じファイル名の規則と16 KiB本文上限を使う。
- 既存のリポジトリ探索、Git隔離と状態の処理枠を共有する。通常の未コミット差分が使う固定引数、相対パス、未追跡の有界テキスト取得を再利用する。未追跡の本文は、Gitが調べた元PJの保持FDを使って読む。
- 応答は元のworkspace・依頼・runと照会ID、比較の種類・パスと状態を照合できる。パッチは改行・タブを保持した現行の正規化済み文字列。状態は `diff`、`not_repository`、指定ファイルの未ステージだけの `untracked`。通常のGit stdout 1 MiBと3 MiBの返信上限を維持し、返信側では正規化でUTF-8のバイト数が増えることを考慮する。
- Bの固定PJとGit枠、2秒のB I/O、公開用の予約を状態処理と共有する。処理中に差し替えを観測した場合は元依頼の失効を反映する。公開ではGitメタデータ、固定PJの論理名と安定ハンドル、現在の認可を順に確認する。子の回収異常は既存の異常通知へ渡す。

## 受け入れ

- AC1 両方の比較、空、テキスト未追跡、リポジトリなし、相対ファイルと固定PJ全体を検証する。
- AC2 元の引受、現行run、端末Actorだけを使い、余分な引数、越境パス、ディレクトリに展開された指定、公開と汎用の経路を拒否する。
- AC3 同じGit子と既存枠、期限、物理ルート、メタデータ、公開前に失効した場合と相関を検証する。
- AC4 実OpenSSHでRustとNode.jsの依頼から取得し、通常Gitの差分と同じ範囲を返す。index・HEAD・作業ツリーが維持される。

## 依拠する既存の事実

- 既存の差分型、相対パスとモード、正規化されたパッチ。 [差分値](../../../crates/workspace-files/src/git_worktree.rs) [通常の要求型](../../../crates/workspace-files/src/requests.rs) [Gitパッチ](../../../crates/protocol/src/git_diff.rs)
- 子の隔離・枠・固定プロジェクトの最終検証。 [状態取得の設計](../20261119-native-machine-operator-project-git-status-b/design.md) [Gitブローカー](../../../crates/server/src/runtime/git_history/broker.rs) [未コミット差分](../../../crates/server/src/runtime/git_history/worktree.rs)
- 既存の専用経路とOpenSSHの検証。 [専用経路](../../../crates/server/src/runtime/bridge/dispatch/operator.rs) [実プロセス試験](../../../scripts/smoke_machine_operator_project_git_status.py)
