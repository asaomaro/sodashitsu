# 構造設計 — Git の変更状況と未コミット差分

## 入口と所有者

`runtime/http/files/git.rs` が通常Cookieの資格、実験済みのbody上限とJSONを受け付け、`runtime/git_history/broker.rs` の既存のGit専用所有者へ渡す。Brokerは現在のプロジェクトの資格と設定世代、2枠、8秒のContextを持つ。結果が応答の直前まで現在であることを保証する責務は既存のBrokerのままとする。HTTPは有界JSONをno-storeで返し、ブリッジには同じ入口を公開しない。

## 入出力と子の担当

| 部分 | 責務 |
| --- | --- |
| `crates/workspace-files/src/{requests,git_worktree}.rs` | 変更状況と差分モードの型、リテラルのFilePath、porcelainのNUL行・単一rawパスの解析、JSONと件数上限 |
| `runtime/git_history/repository.rs` | 既存の物理PJと最寄りの.gitの確認、子に渡すルート・PJ祖先と実体の再照合 |
| `runtime/git_history/process.rs` と `process/confinement/` | 既存の決められた起動・標準出力制限・実回収、作業ツリーの限定したreadとプロセス・ソケットの制限 |
| `runtime/git_history/worktree.rs` | 固定Git args、Git応答から既存型へ変換、単一未追跡の検証済みファイル読み取り、実体の最終照合 |

`process` は作業ツリー用の固定された実行対象だけに追加権限を設定する。履歴やコミット差分は既存メタデータのみのモードを使う。子はその呼び出しが所有するプロセスグループに置き、完了または取消を観測して回収する。作業ツリーでは子から孫とソケットを起動できない。起動方式が変わってもGitのcwdとアクセスルールに同じ実ディレクトリを使い、確認できない場合は失敗とする。

## 呼び出し境界

HTTP → 共通Broker → 固定したgit worktreeまたは既存metadataモード → 解析とストレージ検証 → 共通Brokerで再認証・設定確認 → HTTP。未追跡の本文は単一パス要求で、同じContext内でGitの出力確認と限定ファイル読み取りの順に行う。保護が成立しないとき、Gitを保護せずに再起動する経路を設けない。プロジェクト取得とワークスペース認証の既存経路は [調査](research.md) に記録した。
