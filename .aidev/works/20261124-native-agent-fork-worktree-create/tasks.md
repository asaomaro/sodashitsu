# タスク · Claude Codeの新しいGit worktreeへの分岐

- [x] T1。確認・開始の対象をGitの物理位置と実際のコミットに固定する。元の実作業ディレクトリ、共通メタデータ、ブランチと作成先を照合する。独立点検対象。
      AC: AC1, AC2
      対象: crates/server/src/runtime/git_history、ws/agent_fork
- [x] T2。既存の有界Gitワーカー、プライベートな作成先、作成に限った権限と回収を実装する。Gitの確認済み効果と途中の結果を区別する。独立点検対象。
      AC: AC1, AC2, AC3
      依存: T1
      対象: crates/server/src/runtime/git_history、crates/persist
- [x] T3。元会話の確認値とGitの作成を、通常管理WebSocket、専用workspace、既存のシェル準備・コマンド・準備状況に結ぶ。作成済みの場所と操作結果を公開する。独立点検対象。
      AC: AC1, AC2, AC3
      依存: T2
      対象: crates/server/src/runtime/ws、panes
- [ ] T4。配布版で実Git・分岐元と子のPTYを観測し、競合と失効、旧候補の負の対照、利用手順、独立最終レビューを記録する。
      AC: AC1, AC2, AC3, AC4
      依存: T3
      対象: scripts、docs
