# 調査 · 端末版からworktree分岐先への最初の知らせを選ぶ

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/tui/src/modes/AgentForkDialog.ts` は新しいworktreeのブランチと作業場所を知らせるチェックを別項目にする。キー操作ではブランチ以外のフィールドにフォーカスを移してSpaceで選ぶ。Rustの確認画面はブランチ単一入力のため、ブランチへ流れない専用のキーを使う。
- 現行Rustは `crates/tui/src/view/tab/agent_fork/worktree.rs` で確認したブランチと作成予定パスを描画し、確認が済んだ子の端末へ切り替える。`input.rs::branch_key` で入力と頁送りを扱う。`Details.new` は画面の行数で安全に確認できるようにする。`ForkWatch` は開始時の通常管理接続を保持し、通常入力とは別に現在の子の準備を読む。
- [サーバー側](../20261124-native-agent-fork-worktree-notice/design.md) は開始接続と子の状態に基づく一度だけの通知を扱う。[共有Rustクライアント](../20261124-native-cli-worktree-first-notice/design.md) の `StartOptions` と `agent_fork::notice_status` で選択、操作と子の相関、状態の厳密な確認を共有できる。Rustの現行CLIとVueは明示選択を採用した。
- `crates/tui/src/view/tab.rs` の `reconnect` と `display_tab` は既存の監視を終了する。`drive` と `finish_view` が外側の端末へ確定した分岐結果を残す。`scripts/smoke_terminal_agent_fork.py` は配布版で実Git、外側の端末、子、通常管理ソケット、狭い端末と結果を観測する。
