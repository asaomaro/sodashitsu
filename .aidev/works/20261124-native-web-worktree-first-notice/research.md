# 調査 · Vueからworktree分岐先への最初の知らせを選ぶ

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/web/src/components/AgentForkDialog.vue` は新しいworktreeだけにチェックを表示する。`components/agentFork.ts::noteStatusText` が未送信・完了・見送り・期限切れを表示し、`store/agentFork.ts` はダイアログを閉じた後に始めた処理の終了通知を出す。11分の上限を持つ。
- Rustの確定仕様は [サーバー設計](../20261124-native-agent-fork-worktree-notice/design.md)。明示選択、作成結果と独立した状態、操作と子のUUIDの照合、開始時の接続の維持、30秒と最大600秒の待機を使う。実サーバーだけが確定したパスから送信可否を判断し、見送りには列挙型の理由を返す。
- 現行Vueの `WorkspaceSession.vue` は同じ場所とworktreeの共通ダイアログ、確認済みのプレビュー、開始時の接続、起動後の準備照会、離れた後の画面通知と端末を開く処理を持つ。`Client.forkControl` は通常の管理接続と送信・応答時の有効性を照合する。`Client.control` の順に送る経路は、分岐系で送信後に解放できる。`agent-fork.ts` はワイヤ形式のUUIDと列挙型を厳密に確認する。
- `web/tests/agent-fork.spec.ts` が通常画面の分岐開始・Git結果・WebSocketの順序を観測し、サーバーの `scripts/smoke_agent_fork.py --worktree-notice` が実Gitと疑似Claudeを実PTYで起動し、受信したバイトを確認する。実ブラウザと同じサーバーの組み合わせで観測できる。
