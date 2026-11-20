# 調査 — 接続先Bの固定プロジェクトの未コミット差分

## 調査の問い

- 通常のGitの比較入力と結果を固定PJの経路に再利用できるか。
- 未追跡ファイルを読むときに同じ物理ルートを維持できるか。
- ステージ・未ステージの出力、パスと応答の上限はどこで確定するか。

## 判明した事実

- 通常の `GitWorktreeDiffRequest` はモードと任意のファイルパスに加え、通常HTTP用のworkspaceを持つ。モードは `staged` と `unstaged` に閉じる。入力文書最大16 KiB、パス最大4096バイト。JSONに引用符を含むパスはエスケープで大きくなる。 [通常の要求型](../../../crates/workspace-files/src/requests.rs) [ファイル予算](../../../crates/workspace-files/src/limits.rs)
- 通常の未コミット差分は `worktree::diff` を使う。Gitの実行には固定引数とリテラルなパスを渡し、単独ファイルのrawレコードでディレクトリ展開を検出する。未追跡の本文は同じリポジトリでステータスを検証した後、プロジェクトルートから有界に読む。 [未コミット差分](../../../crates/server/src/runtime/git_history/worktree.rs) [通常のGit対応範囲](../../../docs/workspace-git.md)
- 通常のGitのパッチ生成は改行とタブ以外の制御文字を置換し、UTF-8で解釈できないバイトを置換文字にする。生成元のバイト上限は1 MiBだが、置換後の文字列のバイト数は増え得る。返信の上限は3 MiB。 [パッチ](../../../crates/protocol/src/git_diff.rs) [返信上限](../../../crates/protocol/src/git_history.rs)
- Git状態用の `ProjectStatus` は、保持したプロジェクトを `with_scoped_project` の同一FDで探索し、物理回収まで枠を保持する。最終確認は同じ期限内で、Gitメタデータ、固定PJの論理名と安定ハンドル、現在の認可をこの順に検証する。 [処理枠](../../../crates/server/src/runtime/git_history/broker.rs) [物理探索](../../../crates/server/src/runtime/git_history/repository.rs) [公開の処理](../../../crates/server/src/runtime/tasks/operator.rs)
- `read_inner` は既に検証済みのルートFDを引数に受け取れる。通常の未追跡本文の内部処理は、Gitの作業ルートを検証するが、本文の読取りでプロジェクト名を開き直す。固定経路では同じFDを複製して本文を読むようにする。 [固定読取り](../../../crates/workspace-files/src/fs.rs) [未追跡差分の入口](../../../crates/server/src/runtime/git_history/worktree.rs)

## 実装アンカー

- 差分の通常結果と専用結果の閉じた型は `worktree::WorktreeDiff` と `git_diff::Patch` を起点にする。
- 固定Git枠を既存の読み取りと共有し、保持FDから結果とGitメタデータの照合値を取得する。
- scoped未追跡本文は保持FDを渡せる本体処理に結線し、既存のファイル・容量・UTF-8と変動検査を共通にする。
- 専用ブリッジと実OpenSSHには状態取得の試験構成を共用できる。 [専用入口](../../../crates/server/src/runtime/bridge/dispatch/operator.rs) [既存の実プロセス環境](../../../scripts/smoke_machine_operator_project_git_status.py)
