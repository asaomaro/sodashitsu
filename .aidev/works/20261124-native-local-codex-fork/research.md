# 調査 · LinuxでCodexの会話を同じ場所へ分岐する

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/agent/agentFork.ts` にある `checkForkable` は、検出種類と報告済み種類を照合し、UUIDを要求する。同じファイルの `forkArgs` はCodexに `fork`、会話UUID、作業場所の `--cd` を渡す。 `AgentForkRunner.ts` の起動段で固定表の実行ファイルを選び、既存のシェル引用で入力する。Muse・Copilotは別の方式を持つ。
- 手元の `codex-cli 0.166.0` の `codex fork --help` で同じ `SESSION_ID` と `--cd DIR` を確認した。既存ユーザーの実セッションを操作する必要はない。
- Rustの `crates/server/src/runtime/ws/agent_fork.rs` は報告確認、現在プロセスの作業場所、確認版と資格、空の子の作成、PID・実行と通常書込みを既に結線している。前面と報告、コマンド、監視の種類の決め方だけがClaude Code固定。 `crates/tasks/src/file.rs` の `InitialLaunch::interactive` はCodexの実行ファイルを既に安全に解決する。 `crates/server/src/runtime/panes/tests/agent_reports.rs` の複数試験はCodexの現在の報告を実際に使う。
- 共有管理クライアントとVueは同じ場所の事前確認を厳密に検査する。エンジンを表す公開の値を加える場合は、同じ変更内で共有管理クライアント・VueとTUIを揃える。TUIは同じ場所を確認する表示とworktree選択のキーがClaude Codeの文言になっている。
- 同じ場所の事前確認は現状 `BindingScope.report_revision` だけを返す。これは元のフック報告の更新を検知する。作業ディレクトリの変更も確認を取り直す条件にするには、同じ場所の確認IDに物理パスとデバイス・inodeを反映し、worktreeの既存 `checkout_revision` はそのまま使う。 `ProcessDirectory` は物理パス、同一性検査と作業場所を保護する既存のspawn guardを持つ。
- `fork_child.rs` は通常の `Pty` の分割しない入力を使う。開いたローカルのLinux実PTYを正規入力にして、実際に5000バイトとEnterのうち4095バイトと行末だけが届くことを確認した。PTYキューの一回の上限は `crates/pty/src/model.rs` の既定8192バイト。空白と単一引用符を含めた実際のコマンド長を子の作成前に検査する。
