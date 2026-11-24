# 試験結果 · ローカルグラフの分岐注記

- [x] AC1。同じ場所とGit worktreeへの分岐を実PTYで起動し、子のcwdと `--resume <session> --fork-session`、元から子への一件を確認した。Git準備失敗、子の起動中のログアウト、実PTYへの起動入力が届いた後の応答喪失では注記が増えなかった。注記の保存結果が不明でも、既存のトリガが同じ購読に結果を届け、実PTYに本文と送信キーを一度送った。
- [x] AC2。二つの通常管理接続が同じ改訂と注記を取得した。通常再起動と端末削除後も実際に照会し、記録の保持と、端点が消えた注記の除外を確認した。
- [x] AC3。両端の実行交代、保存前失敗と確定応答消失、記録の上限、保留中の通常PTY入力を確認した。失敗した場合も起動を再送しなかった。ドメイン73件、フォーク周辺のサーバー13件が通過した。
- [x] AC4。固定候補 `a8afac81` のリリースビルドと別の作業ツリーで実行した登録スモーク3件が通過した。注記追加前の `5aa4422e` は読み取りでWebSocketを終了した（close 1008）。この機能を持つ修正前の `3bc0d5db` に回帰テストだけを加えると、既存の配送の監視を停止してタイムアウトした。修正後の独立再レビューの残指摘は0件。

固定配布スモーク `/tmp/soda-fork-annotation-exact.lAPnGX/exact-r2.log`、サーバー `/tmp/soda-fork-origin-final-r2-tests.log`、ドメイン `/tmp/soda-fork-annotations-domain-tests.log`、旧版 `/tmp/soda-fork-origin-old-negative.log`、修正前の対照 `/tmp/soda-fork-annotation-exact.lAPnGX/delivery-negative.log`。
