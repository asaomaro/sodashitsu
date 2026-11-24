# 試験結果 · 通常CLIのworktree分岐

- [x] AC1。現行の元ペインを一意なUUID接頭辞で選び、通常の管理接続で指定ブランチに新しいworktreeを作成した。重複ブランチと事前に失効した資格では別workspaceもcheckoutも作らなかった。
- [x] AC2。実Gitで作成パスとコミットを確認し、実PTYの準備入力、`--no-wait`、`--timeout 0` を確認した。CLIが返したworkspace・pane・runは観測した子と一致した。
- [x] AC3。管理接続を中継し、事前確認の応答を落とすと開始送信0件、開始の応答を落とすと1件であることを確認した。Gitで成立したcheckoutは残る。子シェル失敗の診断は確定パスを返し、必須フィルターによるGit失敗は予定パスを返した。
- [x] AC4。隔離した固定 `54f2eaa7` の配布CLIで `--cli-worktree` と `--cli-fork` が通過した。固定旧CLI `0323c596` は同じ引数を `InputError` として拒否した。

固定配布 `/tmp/soda-cli-worktree-final.j059dx/exact.log`、Rustの対象89件 `/tmp/soda-cli-worktree-final-rework-tests.log`、旧CLI `/tmp/soda-cli-worktree-old-control.log`。Claude Codeの実アカウントに接続せず、hookと入出力を実行する隔離PTY fixtureを使用した。
