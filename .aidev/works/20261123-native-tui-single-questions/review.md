# レビュー · Linux端末版で単純な質問に答える

## タスク点検ログ

- T3。拡張形式の無修飾Enterを受け付け、同じ形式の修飾付きEnterで確定しないことを追加した。
- T4で、描画後に最初の入力を受けた直後の実CLIが `no_screen` を返す競合を再現した。質問画面を最初のペイン購読より前に登録し、同じ実CLIと外側TTYで回答を確認した。独立差分点検の指摘0件。負対照 `/tmp/soda-native-tui-single-questions-pty-r2.log`、修正後 `/tmp/soda-native-tui-single-questions-pty-r7.log`。
