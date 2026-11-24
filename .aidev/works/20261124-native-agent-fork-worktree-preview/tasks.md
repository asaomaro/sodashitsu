# タスク · 分岐先worktreeの事前確認

- [x] T1。固定のパス計算とブランチ、既存のGit発見を使い、作業ツリー・共通名・HEAD・衝突・上限付きの未コミット件数を得る。独立点検対象。
      AC: AC2, AC3
      対象: crates/server/src/runtime/git_history
- [x] T2。Linuxの現在の会話・作業ディレクトリ、既存の有界読み取りキュー、通常資格と結果公開を結線する。独立点検対象。
      AC: AC1, AC2, AC3
      依存: T1
      対象: crates/server/src/runtime/ws
- [ ] T3。固定配布版・実Git・実PTYの正例、旧版の負の対照、資格失効と通常入力を観測する。利用手順と独立最終レビューを記録する。
      AC: AC1, AC2, AC3, AC4
      依存: T2
      対象: scripts、docs
