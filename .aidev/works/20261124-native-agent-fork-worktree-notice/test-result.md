# 試験結果 · worktree分岐先への最初の知らせ

- [x] AC1。元のリポジトリ内のサブディレクトリから分岐し、実Gitで作成した場所と元ルートからの文面を記録した。パスの形式と長さの境界、未選択、子のrunを変更した照会の拒否も確認した。
- [x] AC2。許可確認と端末の表示上部に残る認証の間は受理バイト0。解除後に初回のClaudeへ届いた。物理接続の切断や初回の識別前の手動入力では届かず、別の有効な接続からは終端を読めた。観測の短い失敗でも同じ物理IDを維持した。
- [x] AC3。本文をブラケット付き貼り付けで一度送信し、入力可能な同じ端末だけでEnterを受理した。手動入力、子の終了、開始接続の終了を本文とEnterの間に起こした場合は部分受理。書込み結果を失った場合は結果不明。一部を書いた後で期限を過ぎ、確定応答が遅れて届いたときも部分受理を返した。通知の後には通常入力が届き、子の終了後は既に確定した通知結果を照会できた。
- [x] AC4。固定候補 `5f8a37bf` の実Git・実PTY・通常管理WebSocketの登録スモーク3本が別worktreeで通った。固定旧版 `098a9313` では選択した要求を拒否し、通常のworktree分岐の後は手動入力しか到達しなかった。 `/tmp/soda-fork-annotation-exact.lAPnGX/notice-final.log`、`/tmp/soda-worktree-first-notice-legacy.log`

## Rustの対象検証と修正前の再現

- `first_notice` の11件と `fork` の20件を固定候補で実行した。ログは `/tmp/soda-worktree-first-notice-full-screen-focused.log` と `/tmp/soda-worktree-first-notice-full-screen-adjacent.log`。
- 初期のRust候補では初回確認前の手動入力があった後に別のClaudeへ本文とEnterが届いた。現行の試験ではその操作の通知が `agent_changed` となり、子の通常操作が続いた。 `/tmp/soda-worktree-first-notice-replacement-prior-bytes.log`
- 表示の末尾24行で判定する `c46bad66` では、40行の端末上部の認証表示が残ると `skipped/not_written` になった。初回の書込みガードから空欄条件だけを外した対照では、入力欄が使用済みでも24バイトが届いた。 `/tmp/soda-worktree-first-notice-upper-banner-before-fix.log`、`/tmp/soda-worktree-first-notice-filled-before-fix.log`
