# 試験結果 · Vueからworktree分岐先への最初の知らせを選ぶ

- [x] AC1。新しいworktreeでだけチェックを表示し、初期値は未選択とした。同じ場所や未選択のworktreeでは通知の要求も照会も送らず、実端末には手動入力だけが届いた。選んだ場合だけ開始要求に `first_notice: true` を含めた。
- [x] AC2。準備の表示と、操作UUID・子の三つのUUIDで照合した通知結果を別に確認した。準備完了の後に通知確定を届けても採用した。期限の直前に応答を保留し、5秒を待たずに11分で照会を終了した。
- [x] AC3。分岐先の実端末へ移動し、通知後に手動の入力が届いた。ダイアログを閉じた後に結果を一度表示した。接続交代後に旧接続へ遅い返信を渡しても、再送や誤った表示はなかった。PC切替で通知待機中の未確認と、準備より先に決着した通知の見送りを引き継いだ。
- [x] AC4。固定候補 `d55638c7` で配布されたVueをChromiumで使用した。選択されたworktreeでは実Gitが作成した場所と元のルートが本文に入り、許可待ちの受理は0バイト、解除後に本文のブラケット付き貼り付けとEnterを一度受けた。登録スモーク2本でChromiumの7件が通過した。 `/tmp/soda-fork-annotation-exact.lAPnGX/web-notice-exact-r2.log`

## 確認記録

- `vue-tsc`、配布アセット、Rustサーバーの固定配布ビルドと、Vitestの664件が通過した。 `/tmp/soda-web-first-notice-build-r2.log`、`/tmp/soda-web-first-notice-vitest-r2.log`
- 固定旧Vue `72f5e65a` の実ブラウザでは作成候補まで進んだ後にチェック欄がなく、テストが失敗した。同期ウォッチャー修正前のVueは、実OpenSSHで接続先を切り替えた後の確認不能表示が0件だった。 `/tmp/soda-web-first-notice-old-vue.log`、`/tmp/soda-web-first-notice-machine-before-fix-r2.log`
- ビルド済みVueで全体期限だけを延ばした負の対照は、期限直後にも `waiting` のまま500ミリ秒の検証を失敗した。個別5秒の期限は変更していない。 `/tmp/soda-web-first-notice-deadline-negative.log`
- 先行固定候補 `77fbfb9a` の分岐全体25件では、子の選択を取消した直後の既存の入力確認が1回失敗し、24件が通った。同一候補のその試験のみの再実行と固定旧版での2回は通過した。 `/tmp/soda-fork-annotation-exact.lAPnGX/web-notice-exact.log`、`/tmp/soda-web-first-notice-cancel-candidate.log`、`/tmp/soda-web-first-notice-cancel-baseline.log`
