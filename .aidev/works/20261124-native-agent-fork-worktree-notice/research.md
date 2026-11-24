# 調査の起点 · worktree分岐先への最初の知らせ

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/agent/agentFork.ts` `isSafeNotePath` と `forkNoteText` がパスの文字、長さと文面を定める。`AgentForkRunner.ts` はGitで記録した実際の作成先を使い、worktreeで利用者が無効にしていなければ通知を待つ。作成・起動の結果と通知の状態は別。
- 同じ `AgentForkRunner.ts` の `continueInBackground` は種類と同じインスタンス、確認待ちの解消、落ち着いた観測と `promptReady` の積極的な証拠を要求する。`promptReady` は元と異なるセッション報告または確認文言を含まないClaudeの入力欄を使う。`sendNote` はモードに合わせた本文と遅らせたEnterを使う。
- Rustの `crates/server/src/runtime/ws/agent_fork.rs` `launch_child` は入力の全量受理後に子を `fork_readiness` へ登録する。`readiness.rs` の `monitor` は資格・シャットダウン・子の実行に結び付けて観測し、`readiness/progress.rs` で同じClaudeの複数回のidleと30秒・120秒の期限を扱う。通知の期限と入力欄の証拠は追加で照合する必要がある。
- Rustの通常PTYとグラフ配送がすでに使う世代付き書込みを調べ、書込み中の確認画面・前面交代・部分受理が判別できる入口を使う。利用者の承認を代理入力する機能は通知から呼ばない。
- `git_history/checkout.rs` `create` は、その操作で確認した `details.repo_root` を持ち、成功時にGitが作った `Location` を返す。開始側では成功した `Location.path` が既に分かる。元のルートは、照会を別に増やさずこの確定処理から取り出せる。
- `runtime/lifecycle.rs` の `ConnectionGrant.publish` は同じ実接続と資格の存続を最終副作用へ結び付ける。`BindingRun` は子PTYの寿命を扱う。勧告の許可は `ForkReader` の読み取り権限から流用せず、開始時の通常管理接続に結び付ける。
- `panes/owner.rs` の `PromptInput` と `PromptVerification` は `editable_composer`、現在の前面プロセス、貼り付けモード、書き込みを監視した結果、後続Enter前の画面変化を確認する既存経路。`graph_jobs.rs` `admit_graph_delivery` が使う同じPTY経路を、グラフの配送規則を作らずに使える。サーバーの書き込み上限の内側に、固定文と検証済みのパス二つが収まるようにする。
- 状態取得は現行の `agent_fork_status` と同じ実行情報・認可を使える。現在の管理・CLI・Vueは既存応答を型で検証するため、通知の状態を照会するときだけ追加の形を使う案を優先する。
