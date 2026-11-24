# 事前調査 · Webのworktree分岐

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/web/src/components/AgentForkDialog.vue:30`、`:43`、`:88`、`:183` を読んだ。同じ場所を既定にし、worktreeを選ぶと候補名を補い、ブランチ変更で再照会し、競合と未コミット変更、作成済みパスを表示する。ブランチ変更のたびに開始を無効にする構造を使う。
- Rustの `crates/server/src/runtime/ws/agent_fork.rs:68` は `branch` を省略した事前確認で候補を返す。明示したブランチの開始には `preview_id` と `checkout_revision` が必要。候補、効果を返す各応答、Git理由と会話理由は同ファイルの `WorktreePreview`、`WorktreeLaunch` と `crates/server/src/runtime/git_history/fork_preview.rs` に定義されている。確認は読み取りで、開始時に会話とGitの実体を再照合する。
- 現行Vueの `web/src/client.ts` の `control` と `forkControl` は接続世代、送信順、期限、結果所有者を照合する。`web/src/agent-fork.ts` は同じ場所の子が同じworkspaceに属することを検証する。新しいworktreeの場合は専用workspaceと全UUIDの非衝突を検証する。
- 実装アンカーは同じ場所への分岐の `WorkspaceSession.vue` の `openFork`、`confirmFork`、`readForkProgress`、`openForkChild`、`AgentForkDialog.vue` のキーボード処理。作成先を含めた結果で既存の子端末確認を再利用する。`web/tests/agent-fork.spec.ts` に実PTYのClaude hook fixture、ブラウザからのフレーム観測、同じ場所の回帰試験がある。
