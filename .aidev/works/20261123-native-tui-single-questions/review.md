# レビュー · Linux端末版で単純な質問に答える

## タスク点検ログ

- T3。拡張形式の無修飾Enterを受け付け、同じ形式の修飾付きEnterで確定しないことを追加した。
- T4で、描画後に最初の入力を受けた直後の実CLIが `no_screen` を返す競合を再現した。質問画面を最初のペイン購読より前に登録し、同じ実CLIと外側TTYで回答を確認した。独立差分点検の指摘0件。負対照 `/tmp/soda-native-tui-single-questions-pty-r2.log`、修正後 `/tmp/soda-native-tui-single-questions-pty-r7.log`。

## 最終レビュー 第1回

- [should] 質問中にサーバーへの描画確認を止めると、背後のペインの一度の更新で約3秒後に同じ管理WSが閉じる。購読を一時解除して、確認されていない描画をACKせず、閉じた後は同じrunの新しい投影で入力を戻す。 [conv:-]

ペイン購読を同じWSで一括解除し、古い投影はACKせず、回答後は元のrunで最新の投影を描き直した。再レビューの残指摘は0件。背後の実ペインから更新を出して3秒を超えてもフォームに回答でき、元のrunの最新の文面へ戻ることを確認した。負対照 `/tmp/soda-native-tui-modal-output-negative.log`、修正後 `/tmp/soda-native-tui-modal-output-fixed.log`。
