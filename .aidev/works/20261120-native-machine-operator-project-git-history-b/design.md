# 設計案 — 接続先Bの固定プロジェクトのGit履歴

- 端末Actorの専用POST `/api/v1/internal/work/operator-project-git-history` を使う。要求はBの元のworkspace、依頼、run、引受、照会IDの5欄のみ。本文の上限は4 KiB。履歴の範囲を変える引数は受け付けない。
- 通常Gitと同じ物理Repoから、固定PJの相対位置を指定して既存の履歴処理を実行する。起点は通常Gitと同じくHEADを含む参照全体で固定する。Gitの枠と固定PJの枠、2秒のBの期限、Git出力1 MiBと応答3 MiB、公開確認用の予約を利用する。枠は子プロセスの物理回収まで保持する。
- 応答は元の4識別子と履歴。最大150件を返し、151件目の該当コミットがある場合は打ち切りを示す。空とGitリポジトリなしを区別する。コミットと親のハッシュ幅、重複と正規化済み文字列、応答のサイズと照会の一致を検証する。正規化に伴うバイト数の増加を、Bの応答の予算内で許容する。
- 公開前に、履歴取得時に保持したGitメタデータに続いて、固定プロジェクトの論理名と安定ハンドル、現行の資格を確認する。リポジトリがなかった場合も同じ固定ルートから親を再探索し、引き続き存在しないことを確認する。Gitメタデータだけが変われば409を返し、元の状態に戻った後は再照会できる。物理プロジェクトの差し替えを観測した場合は409を返して元依頼を失効させ、元に戻しても同じ照会資格は404になる。通常の公開経路と汎用のブリッジ経路に権限を広げない。

## 受け入れ

- AC1 空、Gitリポジトリなし、150件と打ち切り、完全なハッシュと相対範囲を検証する。
- AC2 現行の端末Actorだけが使え、別資格、別run、固定PJの交換で失効した元のActorとrunからの再照会、追加欄・リビジョン・パス、汎用・公開の経路を拒否する。
- AC3 履歴の専用経路で共有枠、期限と物理回収、GitメタデータとPJの交換・復元を確認する。
- AC4 RustとNode.jsによる実依頼で実OpenSSHを通し、通常履歴との一致と固定PJ外の除外、交換後の拒否、リポジトリの非変更を確認する。

## 依拠する既存の事実

- 通常の履歴は固定のGitコマンドと正規化した結果を使う。 [履歴処理](../../../crates/server/src/runtime/git_history/mod.rs) [Gitプロセス](../../../crates/server/src/runtime/git_history/process.rs) [履歴値](../../../crates/protocol/src/git_history.rs)
- 固定PJの物理Repo、枠、差し替え検証は受け入れ済みである。 [固定PJの差分設計](../20261120-native-machine-operator-project-git-worktree-diff-b/design.md) [Git枠](../../../crates/server/src/runtime/git_history/broker.rs) [公開時の資格](../../../crates/server/src/runtime/tasks/operator.rs)
- 既存の実OpenSSHの試験はRustとNode.js双方の現行依頼を作り、専用経路と通常Gitを照合する。 [実OpenSSHの試験](../../../scripts/smoke_machine_operator_project_git_status.py)
