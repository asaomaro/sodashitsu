# 調査 · Vueの会話分岐

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef`。 `packages/web/src/components/ContextMenu.vue` の `会話を fork…`、 `actions/ActionDispatcher.ts` の `openAgentFork` 周辺、 `components/AgentForkDialog.vue` の `loadPreview`、 `canConfirm`、 `confirm` を確認。先に読み取り専用で理由と作成先を見せ、明示確定で開始し、閉じても進む。 `components/agentFork.ts` の進捗・失敗表示と `store/agentFork.ts` の終端状態・通知を照合した。
- Rust版 `web/src/components/WorkspaceSession.vue` は `currentSummary`、 `closeSummary` で、元のworkspace・pane・run、物理接続、開いた操作のフォーカスを固定する。既存の端末を開く処理とローカル管理ダイアログを共用できる。
- `web/src/client.ts` の `control` は80ms間隔・最大32件の通常管理送信キュー、物理接続の世代と結果IDを管理する。`agent_summary` などは非同期応答を待つ間もキューを開放する。 `agent_fork_start` は子のシェル準備で通常の5秒を超えることがあるため、分岐もこの入口で応答枠と専用の時間を使う。
- Rust版 `agent_fork_preview` の入力は現在のworkspace・pane・run。短い会話ID以外の会話情報や実行命令をブラウザに渡さない。 `agent_fork_start` から確定した子と操作IDを受けた後は、 `agent_fork_status` を同じ組で照会できる。
- 配布版の子には `scripts/smoke_agent_fork.py` で使われる固定の確認プロンプトと待機表示を流せる。`web/tests` および既存の配布スモークのブラウザのDOM・フレームから、利用者に見える状態と実際の開始回数を観測する。
