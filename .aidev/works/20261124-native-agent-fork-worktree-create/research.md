# 調査 · Claude Codeの新しいGit worktreeへの分岐

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/agent/AgentForkRunner.ts` の `forkLocked` は、開始直前に元会話とGitを再確認し、既存ブランチを拒み、worktreeと専用workspaceを順番に開いてから既存のシェル準備と分岐操作へ進む。worktree作成後にworkspaceを開けなかった場合やシェルの準備期限では、作成済みのものと次の操作に必要な情報を返す。
- 同じ固定版の `packages/server/src/git/WorktreeService.ts` の `create` は新規ブランチを `git worktree add -b BRANCH PATH HEAD` で作り、作成後に実際のGitのパスを得る。確認したコミットから始めるため、Rustは同じ文法に固定済みのコミットIDを渡す。作成先は読み取り専用の [事前確認](../20261124-native-agent-fork-worktree-preview/design.md) の場所を使う。
- ホストのGit 2.43.0で隔離した試験の `worktree add -b worktree/probe -- PATH COMMIT` が空の既存ディレクトリに成功した。Trace2に新規ブランチの `git branch`、 `git symbolic-ref`、空の対象への `git reset --hard --no-recurse-submodules` が出た。参照とGitから読んだ実パスは指定した物理パスと一致した。生のフィクスチャは `/tmp/soda-fork-checkout-probe.Qpw1Z1/trace`。
- Rustの `runtime/git_history` には実行ファイルを固定したGit読取り、親ディレクトリのFD、子の出力・期限・プロセスグループを管理する共通処理がある。既存の作業ツリー読取りはLandlockで読取り対象を制限し、作業ツリー用のseccompで子生成とネットワークを止める。worktree作成は同じGitの子プロセスを必要とするため、既存の読取り用の権限をそのまま変更せず、対象のGitメタデータと新しいcheckoutに限る作成用の境界を設ける。
- Rustの `ws/agent_fork.rs` と `panes/fork_child.rs` は通常資格、元のプロセスと会話の証拠、子シェルの準備、書込み確認、結果が不明な起動と準備照会をすでに扱う。worktreeと専用workspaceの差分をこれらの経路に結び、通常の同じ場所への分岐も実配布版で検証する。
