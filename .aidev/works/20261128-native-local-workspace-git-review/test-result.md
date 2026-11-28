# 検証記録

## 実装中の基準確認

- 変更前の配布バイナリで `python3 scripts/smoke_git_history.py target/release/soda --git-working-tree` が通過。履歴・コミット差分・作業ツリーの3組を実Gitで確認。生ログ `.git/aidev-notification-fixtures/git-baseline-working-tree.log`。

## T1: Git読取りクライアント

- Terraの対象検証: Web型検査、Git DTOのVitest 3件、実Clientの4 POST・取消AbortSignal・接続世代交代後の応答破棄のVitest 1件、Rust型検査・対象テスト1件・TUIに限定したfmt確認が通過。
- 生ログ: `.git/aidev-notification-fixtures/git-t1-web.log`、`git-t1-web-transport.log`、`git-t1-rust.log`、`git-t1-fmt.log`。
- Rustの実HTTPでの期限・取消・接続更新と、配布画面の結合操作は未検証。T3/T4で実接続と実TTYを確認する。T1の単体検証を画面の受入に代用しない。
