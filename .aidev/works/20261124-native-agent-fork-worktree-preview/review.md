# 点検 · worktree分岐の事前確認

T1とT2の独立タスク点検は各0件。固定 `03768043` の独立最終点検で、先に実Git・管理WebSocket・実PTYで再現した以下を修正する。

- [must] Gitの枝の完全一致だけを見て、`prefix` と `prefix/new`、`nest/leaf` と `nest` の階層衝突を見逃す。packed refsでもGitの使用可否を反映する。 [conv:-]
- [must] Gitの登録が残っている作成先のディレクトリだけが移動された場合、作成先を空きと返す。Gitの作業ツリー一覧の登録も読む。 [conv:-]
- [should] HEADが消えたオブジェクトを指す場合に、初回コミットなしと同じ理由を返す。参照に実体が存在しない状態と読取りエラーを区別する。 [conv:-]

元候補による独立再現の生ログは `/tmp/soda-fork-independent-review-03768043.log`。
