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

## T3: Linux端末版のGit閲覧

- 実装中のTUI全122件が通過後、独立点検の修正を実施。最終のGit画面対象試験7件は通過（`.git/aidev-notification-fixtures/git-t3-r2-targeted.log`）。全体122件は修正前の候補の結果であり、最終版全体の代用にはしない。
- debug配布コマンドと実Git・実TTYで、マージの親・参照と第一親差分 `+side`、一覧への選択復帰、同名削除 `-base` と未追跡 `UNTRACKED_MARK`、貼り付け隔離と元paneへの通常入力を確認（`git-t3-r1-build.log`、`git-t3-r1-tty.log`）。R2本文消去の変更後のrelease結合はT4へ残す。
- 初回実TTYの失敗を調べ、同じreadの後続キー破棄と閉鎖後のGit入力モード残留を修正。連続キーの負の対照 `git-t3-negative.log` と、旧debug buildを使った `git-t3-tty-r5.log` / `git-t3-tty-r5-failure.bin`、復元後の `git-t3-tty-r6.log` を保存。実TTYスクリプトは `.git/aidev-notification-fixtures/git-t3-tty.py`。旧buildの失敗原文:

```text
AssertionError: outer PTY did not display b'T3_OK_RETURNED'
```

- 独立点検の要求失効の負対照は2件とも失敗、復元一致を確認（`git-t3-r1-negative-both.log`）。原文:

```text
thread 'view::tab::git::tests::changing_mode_or_back_invalidates_all_older_reads' (633927) panicked at crates/tui/src/view/tab/git.rs:639:9:
assertion failed: requests.generation > previous
thread 'view::tab::git::tests::enter_then_escape_in_one_batch_clears_unsent_read' (633930) panicked at crates/tui/src/view/tab/git.rs:657:9:
assertion failed: requests.generation > previous
test result: FAILED. 3 passed; 2 failed; 0 ignored; 0 measured; 119 filtered out; finished in 0.00s
```

- R2本文消去の負対照も失敗、復元一致を確認（`git-t3-r2-negative-restored.log`）。原文:

```text
thread 'view::tab::git::tests::switching_diff_never_displays_previous_patch_while_loading' (641937) panicked at crates/tui/src/view/tab/git.rs:693:9:
assertion failed: view.text.is_empty()
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 125 filtered out; finished in 0.00s
```

- release候補での結合、遅延HTTP実接続の取消・期限、PJ変更・切断・run交代、狭いTTY、大容量と異常系をT4へ引き継ぐ。

## T4: 配布物の結合検証（実施分）

- 通常 `pnpm --dir web build` で生成した `web/dist/assets/app.js`・`app.css` を埋め込んだ release `soda` を使用。最新候補の Web Vitest は 50 files / 688 tests、TUI unit は 126 tests が通過。unit は実画面の受入と区別する。
- 隔離した実Gitと実TTYで、マージの親と第一親差分、同名のステージ削除と未追跡、貼付の入力隔離、cursor復帰後の同じpaneへの実入力を確認。index・refs・作業ファイルの前後一致も検査。生ログ `git-t4-tty.log`。
- 同じreleaseから配信されたVueの実Chromiumで、狭幅のマージと親、同名の削除と未追跡、MMの両モード、4種類のブラウザ発POST、端末の入力復帰、未保存編集の続行と破棄を確認。実HTTP応答を遅らせて再選択した場合の旧差分の不採用、PJ未設定と非リポジトリの区別も確認。生ログ `git-t4-browser-final.log`、`git-t4-unset.log`。既存の `git-t4-browser.log` も保持。
- `--git-ui` をスモーク入口として登録。全unitの重複実行はせず、Web build・release build・実TTY・実Chromiumを実行する。
- この記録の実測だけでは、部分PJ、空履歴・上限、未追跡空ファイル、ディレクトリ不可、長いパスのスクロール、全体差分、狭幅TTY、編集の保存、PJ付替・切断・run交代後の応答および現行runの入力、Rust実HTTPの期限・取消・接続更新を網羅していない。既存producer smokeやT2/T3 unitの結果と区別し、未検証として残す。
- 追加実測: 狭幅80×24のTTYは修正した観測条件で通過（`git-t4-narrow-tty-r1.log`。初回 `git-t4-narrow-tty.log` は横スクロール後の全親IDが同時に見えるとのテスト仮定が失敗）。部分PJ、全体差分、保存後のGit、実HTTP遅延中のPJ付替と切断はChromiumで通過（`git-t4-partial-whole.log`、`git-t4-save-disconnect.log`、`git-t4-project-change.log`）。
- **未解決**: 別画面で同じpaneのrunを停止・再起動した後、保持していた実HTTP差分が旧対象のGit画面に採用された（`git-t4-new-run-r1.log`）。Git画面側のrun失効と、交代後の入力を受入済みとしない。TCP経由 `--url` のTUIはlocal入口の対象外であり、管理proxyを用いた遅延検証の試行は成立しなかった（`git-t4-pending-tty*.log`）。通常local TTYでの実HTTP期限・取消は未検証。
- 上記run交代不具合は、開封時のrunと状態の照合に加え、採用前と閉鎖後のフォーカス復帰前に認証済みpane statusを再確認する修正で対応。旧releaseは実Chromium回帰で旧差分を採用して失敗した負の対照（`git-t4-new-run-r1.log`）。通常Web build後に埋め込んだreleaseでChromium 11件が通過（`git-t4-webfix-browser-final.log`）。新runはrunning・非null・旧runと異なることを照合し、明示再接続後に現行runへの実入力を確認。停止中のpaneでのGit閲覧、遅延する閉鎖時確認の間に別の操作へフォーカスを移した場合も確認した。途中の `git-t4-webfix-browser.log` は再接続前に旧画面で入力しようとして1件失敗した証跡として保持。
- Web修正後の通常Vitest 50 files / 688 testsも通過（`git-t4-webfix-unit.log`）。通常Web buildとrelease buildの生ログは `git-t4-webfix-final-build.log`、`git-t4-webfix-final-release.log`。

- 全体の `cargo fmt -- --check` は既存通知exportの改行差分を修正後に通過（`.git/aidev-notification-fixtures/git-t4-fmt-check.log`）。`--all` は使っていない。
