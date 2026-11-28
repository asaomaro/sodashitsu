# 検証記録

## 実装中の基準確認

- 変更前の配布バイナリで `python3 scripts/smoke_git_history.py target/release/soda --git-working-tree` が通過。履歴・コミット差分・作業ツリーの3組を実Gitで確認。生ログ `.git/aidev-notification-fixtures/git-baseline-working-tree.log`。

## T1: Git読取りクライアント

- Terraの対象検証: Web型検査、Git DTOのVitest 3件、実Clientの4 POST・取消AbortSignal・接続世代交代後の応答破棄のVitest 1件、Rust型検査・対象テスト1件・TUIに限定したfmt確認が通過。
- 生ログ: `.git/aidev-notification-fixtures/git-t1-web.log`、`git-t1-web-transport.log`、`git-t1-rust.log`、`git-t1-fmt.log`。
- Rustの実HTTPでの期限・取消・接続更新と、配布画面の結合操作は未検証。T3/T4で実接続と実TTYを確認する。T1の単体検証を画面の受入に代用しない。

## T2: WebのGit閲覧

- 型検査とGit DTO試験3件、隔離Vue fixtureの実Chromium 2件を確認後、独立点検の修正を実施。修正後のChromiumは4件通過し、型検査も通過。正式配布サーバー、実Git、実PTY、狭幅と既存未保存編集・通常画面のフォーカス復帰はT4へ残す。
- 修正後の生ログ `.git/aidev-notification-fixtures/git-t2-r1-browser.log`、`git-t2-r1-typecheck.log`。最初のfixture結果は `git-t2-browser.log`、`git-t2-typecheck.log`、`git-t2-unit.log`。
- 修正箇所だけ戻し、fixtureを再ビルドした負の対照では2件とも失敗。復元後のファイル一致を確認。生ログ `.git/aidev-notification-fixtures/git-t2-r1-negative-final.log` の原文:

```text
Error: expect(locator).toBeDisabled() failed
Expected: disabled
Received: enabled

Error: expect(locator).toContainText(expected) failed
Expected substring: "未追跡ファイルの本文は空です。"
Received string:    "プロジェクトの Git閉じるプロジェクト: /project履歴変更更新一覧に戻る未ステージ: empty未追跡ファイルの本文差分はありません。"
```
