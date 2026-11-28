# 検証 · 受け取った通知の作業要約を見て、同じ担当に返信する

## T1 設定保存と共有

- オフラインのreleaseをビルドし、隔離したループバックで `scripts/smoke_agent_conversation.py target/release/soda target/release/sodactl --summary-vue` を実行した。実Chromiumの管理WSとDOMで保存・再表示、別接続の確定イベント、編集中の本文の保持、保存の無効化、再読込を確認した。従来のローカルと実OpenSSH接続先の要約、差分・再生成、コピー、中断と接続切替の検証も通過した。生出力 `.git/aidev-notification-fixtures/summary-browser.log`。
- 二つの物理WSと別々のログインで、初期値、確定イベント、古い改訂と不正effortの拒否、同じ設定の再保存での改訂維持を確認した。保存した側が応答を読まずに切断した後の再接続とプロセス再起動後も、同じ確定値と改訂を読み戻した。未認証の接続は401で拒否された。未知schemaでは起動時に `InvalidState` が返り、文書は書き換わらなかった。生出力 `.git/aidev-notification-fixtures/summary-settings-two-ws.log`。
- Webのビルドと型検査、対象の `web/tests/client.test.ts` 154件、GTKの通知受信テスト11件、独立点検の修正確認が通過した。GTK上で共有設定から通知要約を使う操作は後続タスクで検証する。
- Rustの対象3テストで、閉じた設定要求と明示改訂、生成設定の正規化、保存値の正規形と検証を確認した。生出力 `.git/aidev-notification-fixtures/summary-settings-unit.log`。
