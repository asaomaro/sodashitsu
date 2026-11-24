# 試験結果 · CLIからworktree分岐先への最初の知らせを選ぶ

- [x] AC1。選択時だけ `first_notice: true`、未選択時は従来の開始とJSONを確認した。無効な引数と固定旧CLIではWebSocketへの要求を送らず終了コード2だった。
- [x] AC2。起動に使った同じWebSocketから操作と子の完全なUUIDで準備と通知を照会した。準備完了の後に通知の返信を保留するとCLIが待ち続け、到達した本文とEnterを見て返信を解放した。実WebSocketで一時混雑と容量による見送り、部分受理、結果不明を区別し、決着後に再照会しないことを確認した。
- [x] AC3。準備後の状態照会を物理切断または期限まで保留すると、確定パスと子を保ち、標準出力では `first_notice.status=unavailable` で終了コード0だった。準備中に切断すると標準エラーに作成先・操作UUID・子が出て終了コード1だった。実行ファイルだけを見つけられない場合も実応答と同じ操作UUIDと確定パスが出た。開始要求はいずれも1件。
- [x] AC4。固定候補 `efb6f82b` の実Git・実PTY・通常管理接続で、許可待ちと未選択では通知の受理がゼロ、解除後の明示選択では確定パスと元のルートを含む本文とEnterが一度届いた。人向け出力とJSONの両方を試験した。

## 実行記録

- 配布CLIの登録スモークは `a18169bc` の3本と、試験の同期を修正した `efb6f82b` の2本が通過した。両方で `049544ce` から固定した配布CLIを使用した。 `/tmp/soda-fork-annotation-exact.lAPnGX/cli-notice-exact.log`、`/tmp/soda-fork-annotation-exact.lAPnGX/cli-notice-exact-r2.log`
- RustのCLI79件、共有管理クライアント14件とTUIの分岐関連4件が通過した。 `/tmp/soda-cli-first-notice-unit-r2.log`、`/tmp/soda-cli-first-notice-wire.log`、`/tmp/soda-cli-first-notice-tui-unit.log`
- 診断修正前の固定CLIでは、実Gitでworktree作成後に起動用Claude Codeが見つからない場合に操作UUIDの検証が失敗した。 `AssertionError: {'message': 'Claude Code could not be opened for the child terminal [created worktree "/tmp/soda-agent-fork-ly0iowxx/state/worktrees/notice repository/cli-executable-missing"]', 'name': 'ForkUnavailable'}`。 `/tmp/soda-cli-first-notice-diagnostic-before-fix.log`
