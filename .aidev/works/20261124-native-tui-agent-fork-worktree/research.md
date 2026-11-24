# 事前調査 · 端末版のworktree分岐

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/tui/src/modes/AgentForkDialog.ts:10` は同じ場所を既定にする。worktreeを選ぶと候補名を入れ、編集・貼付で候補を更新し、作成先や未コミット変更を描画する。開始を一度だけ送り、成功後に子に移る。`note` は別工程で扱う。
- Rust版の `crates/tui/src/view/tab/agent_fork.rs:78` は、別の通常管理接続で元を確認し、外側の端末・描画の停止と復帰を管理する。同ファイルの `wait_fork`、`restore_fork_tab`、`ForkWatch` が現在の接続と元・子のrunを確認する。現在は同じtabに限定される。結果をまだ描けていないときは `finish_view` を通じて外側のTTYが終了しても通知を返す。
- Rust `crates/management-client/src/agent_fork/worktree.rs` はCLIと共用できる厳密な開始と明示ブランチの候補を持つ。省略点検では候補名を返し、ブランチの有無、作成先とGit確認値はnullになる。サーバーの定義は `crates/server/src/runtime/ws/agent_fork.rs` の `WorktreePreviewRequest`、`WorktreeStartRequest`、`WorktreeLaunch`、`worktree_deadline`、`crates/server/src/runtime/git_history/fork_preview.rs` の `Details`。
- `crates/tui/src/connection/tab.rs` の `open_tab` と `tab_for_notice` は現在構成のworkspaceとpaneからtabを選び、稼働runを取得して購読する。`focus_fork_child` は同じworkspaceと購読したrunを照合する。この段階を子専用workspaceの確認にも使う。
- `crates/tui/src/input.rs` の `route_key`、`crates/tui/src/interactive.rs` の `begin_overlay`、`crates/tui/src/view/tab.rs` の `write_overlay` が、差し替え前から待っていた入力を落とし、画面切り替え中の入力を遮断する。任意長の文字列を端末へ直接出力せず、`crates/tui/src/screen.rs:55` の `pane_heading` が使う描画経路を利用する。
- `scripts/smoke_terminal_agent_fork.py` に固定配布の実内外PTY、起動した子の確認入力、切断時に外側TTYが戻る試験がある。CLIのworktree試験は `scripts/smoke_agent_fork.py` の `verify_cli_worktree` にあり、Gitの競合とフィルター失敗を実Gitで作れる。
