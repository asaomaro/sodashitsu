# 試験結果 · 通常CLIの会話分岐

固定 `46b9e147` を隔離worktreeで組み立てた。配布版の通常管理CLIと実PTYで、対象の一意接頭辞、確認プロンプト、通常入力、子と操作のUUID、既定の準備完了、`--no-wait`、開始確認後の`--timeout 0`、失効したログインの終了コード3および子の増加なしを検証した。既定で待つ間も子を別の通常端末接続から操作でき、各開始につき子が1個だけ増えた。RustはCLI77件と管理クライアント10件が通過した。生ログと配布物のSHA256は `/tmp/soda-cli-fork-acceptance.efvF17/exact-r2.log`。

初回の試験では失効時の終了コードを独自の1と見込んでいた。既存の通常認証契約である `AuthenticationError` と終了コード3を実際に照合するように試験を訂正した。生ログは `/tmp/soda-cli-fork-acceptance.efvF17/exact.log`。

通常の分岐を加える前の固定CLIを同じサーバーに接続する対照では、フックと通常管理WebSocketでの起動は通過し、CLIの分岐は子を作る前に`InputError`で終わった。生ログは `/tmp/soda-cli-fork-negative.log`。

Claudeの識別・出力には固定の起動フィクスチャを使った。実Claudeのアカウント・会話では検証していない。
