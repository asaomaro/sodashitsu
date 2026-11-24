# 調査 · 分岐先worktreeの事前確認

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/agent/AgentForkRunner.ts` と `packages/server/src/git/WorktreeService.ts` の `inspectForFork` は、元のGit作業ツリー、共通メタデータからのリポジトリ名、ブランチ候補と `refs/heads/` の衝突、作成先、未コミットの件数を確認する。件数だけは2秒の期限で不明を許す。同じ場所の分岐とworktreeの利用可否を分ける。
- 固定TypeScriptの `packages/protocol/src/worktreePath.ts` は元のリポジトリ名と、英数字の小文字・他の文字の連続をハイフンに畳むブランチスラグで作成先を決める。固定実装の既定根は `~/.sodashitsu/worktrees`。Rust側は明示したインスタンスのstate-dirに閉じた根を使うと、並行インスタンスと試験が同じ作成先を共有しない。
- Rust版 `crates/server/src/runtime/ws/agent_fork.rs` に、現行run・会話報告・実プロセス・作業ディレクトリのFDを使う事前確認がある。 `ws/history.rs` の公開段階でも通常の管理資格とrun・報告の現在性を照合する。既存の同じ場所の確認と入口の権限を共有できる。
- Rust版 `runtime/git_history/graph_identity.rs` の `Probe::identify` は通常のGitとlinked worktreeで共通メタデータ・個別メタデータを実Gitから得る。固定実行の環境・バイト上限・期限・pinを共用できる。既存 `runtime/git_history/worktree.rs` の状態読取りはローカル設定に由来する外部プログラムを起動しない。保護された状態読取りを使えない形の場合、未コミット変更は不明にする。
- `git check-ref-format refs/heads/NAME` と `git show-ref --verify --quiet refs/heads/NAME` で、入力をシェルやGitオプションに通さず検証する。取得した名前の衝突と、同じスラグの作成先の衝突は別に扱う。固定実Git・隔離したPTYの現在場所をテストする。
