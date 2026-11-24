# 試験結果 · Claude Codeの新しいGit worktreeへの分岐

- [x] AC1。古いHEADの確認値、重複ブランチ、別管理接続からの同じ元runへの同時開始、失効を観測。固定以前の登録直前の見落としを修正し、実GitでHEAD、資格、作成先の差し替えを検証した。
- [x] AC2。実Gitのbranchと指定コミットのファイルを確認した。元の未コミットファイルとindexを保持し、必須フィルターは実行されず、失敗時に残った場所を返した。Git未起動の試験は、入れ替えたディレクトリが残り、Gitブランチが作られないことを確認した。名前による削除処理を取り除いたことは差分点検で確認した。
- [x] AC3。専用workspace、元と子の実PTY、子の固定引数・入力待ち・準備・その後の入力を観測。Git登録後の資格失効ではチェックアウトが残り、未使用の端末が回収された。
- [x] AC4。隔離した固定 `9412b360` で `--worktree-start` と `--worktree-preview` が通過した。開始入口を持たない固定旧候補 `13d6fb70` は同じ開始要求の管理接続を終了した（close 1008）。

記録は `/tmp/soda-worktree-create-cli-exact.htAXcq/create.log`、`/tmp/soda-worktree-create-final-r3-units.log`（3件）、`/tmp/soda-fork-worktree-final-rework-tests.log`（11件）、`/tmp/soda-fork-worktree-start-close-control.log`。Claude Codeの代わりに、実PTYでhookと入出力を実行する隔離fixtureを使用した。
