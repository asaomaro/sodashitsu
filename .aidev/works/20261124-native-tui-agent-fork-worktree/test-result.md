# 試験結果 · 端末版のworktree分岐

- [x] AC1。実外側TTYで48列の案内、UTF-8の編集、複数行貼付の拒否、階層と登録パスの衝突、取消、会話の更新、端末の寸法変更を観測した。3行では確定せず、48列で詳細をページ送りし、拡げてパスと未コミット件数を確認した。操作文字は元端末へ流れなかった。
- [x] AC2。実Gitで更新を一度だけ行い、元の変更を保持した。通常管理WebSocketと実内外PTYで専用workspaceの子runを開き、準備入力と通常入力が子のworktreeに届くことを確認した。
- [x] AC3。子の実行を同じpane IDの別runに入れ替え、古い結果で子を選ばず、元runを開くことを確認した。必須フィルター失敗と両接続の喪失で予定パスが出た。資格失効は同じworktree開始の [サーバー試験](../20261124-native-agent-fork-worktree-create/test-result.md) で確かめた。端末版のローカル資格だけの失効は外側TTYで未検証。
- [x] AC4。隔離した固定 `5aa4422e` の実TTYでworktreeの7場面と同じ場所への5場面が通った。固定旧 `54f2eaa7` は `W worktree` を表示せず、固定 `e5c2d974` は3行へ縮めたときに詳細の表示を求める案内がなかった。

固定 `/tmp/soda-tui-worktree-verified.dAevPE/exact.log`、Rust対象97件 `/tmp/soda-tui-worktree-page-units.log`、旧入口 `/tmp/soda-tui-worktree-old-negative.log`、縮小時の修正前 `/tmp/soda-tui-worktree-exact.I76UeW/negative-narrow.log`。実PTYではClaude Codeの実アカウントを使わず、hookと入出力を実行する隔離fixtureを使用した。
