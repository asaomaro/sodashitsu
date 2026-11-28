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
- この時点では部分PJや遅延・交代などの結合検証が残っていた。後続の実測と限界は以下に記す。
- 追加実測: 狭幅80×24のTTYは修正した観測条件で通過（`git-t4-narrow-tty-r1.log`。初回 `git-t4-narrow-tty.log` は横スクロール後の全親IDが同時に見えるとのテスト仮定が失敗）。部分PJ、全体差分、保存後のGit、実HTTP遅延中のPJ付替と切断はChromiumで通過（`git-t4-partial-whole.log`、`git-t4-save-disconnect.log`、`git-t4-project-change.log`）。
- **当時の発見（後続で修正）**: 別画面で同じpaneのrunを停止・再起動した後、保持していた実HTTP差分が旧対象のGit画面に採用された（`git-t4-new-run-r1.log`）。この時点ではGit画面側のrun失効と交代後の入力は未受入だった。TCP経由 `--url` のTUIはlocal入口の対象外であり、管理proxyを用いた遅延検証の試行は成立しなかった（`git-t4-pending-tty*.log`）。後続で通常local TTYの実HTTP期限・取消を検証した。
- 上記run交代不具合は、開封時のrunと状態の照合に加え、採用前と閉鎖後のフォーカス復帰前に認証済みpane statusを再確認する修正で対応。旧releaseは実Chromium回帰で旧差分を採用して失敗した負の対照（`git-t4-new-run-r1.log`）。通常Web build後に埋め込んだreleaseでChromium 11件が通過（`git-t4-webfix-browser-final.log`）。新runはrunning・非null・旧runと異なることを照合し、明示再接続後に現行runへの実入力を確認。停止中のpaneでのGit閲覧、遅延する閉鎖時確認の間に別の操作へフォーカスを移した場合も確認した。途中の `git-t4-webfix-browser.log` は再接続前に旧画面で入力しようとして1件失敗した証跡として保持。
- Web修正後の通常Vitest 50 files / 688 testsも通過（`git-t4-webfix-unit.log`）。通常Web buildとrelease buildの生ログは `git-t4-webfix-final-build.log`、`git-t4-webfix-final-release.log`。

- 全体の `cargo fmt -- --check` は既存通知exportの改行差分を修正後に通過（`.git/aidev-notification-fixtures/git-t4-fmt-check.log`）。`--all` は使っていない。

### T4: TUIのrun照合と入力の直接観測

- 最新Rust修正後のTUI全体は127件通過。生ログ `.git/aidev-notification-fixtures/git-t4-tui-edge-all.log`。
- 修正releaseの4実TTY試験はすべて通過。生ログ `.git/aidev-notification-fixtures/git-t4-tui-edge-stale_run-fixed.log`、`git-t4-tui-edge-input_probe-fixed.log`、`git-t4-tui-edge-run_change-fixed.log`、`git-t4-tui-edge-pending-fixed.log`。
- Git設定FIFOとfixture viewerだけの停止・再開により、旧成功HTTPが生成された後に同paneを新runへ交代させた。修正前binaryで同じ回帰試験は旧差分の描画により失敗（`git-t4-tui-edge-stale-negative.log`）、修正後は失効表示となり旧差分を描画しない。原文:

```text
AssertionError: outer PTY rendered b'+RUN_COMMIT' before restoration
```

- repo外のprivate receivedファイルへ実PTY受信を記録。Git閲覧中のキー・貼り付け・ホイールを送っても0バイト、閉鎖後は指定markerだけが受信された。
- 実Git待機の取消と期限切れで、子processの終了も確認。期限応答直後には再収容が完了していないことがあり、終了を条件付きで最大5秒待つ。即時消滅を仮定したfixtureの失敗は `git-t4-tui-edge-pending-r3.log` に保持し、修正後 `git-t4-tui-edge-pending-r4.log` が通過。
- run交代後の入力は、別タブから元タブを明示再選択し、対象paneとcursor描画後にbackoffしてから現在runの実PTY出力を必須判定した。描画直後の投入が失敗した初回も `git-t4-tui-edge-run-r1.log` に保持する。
- 限界: 停止paneを使うTUIの実TTY検証は未実施（状態の200停止・404区別、Noneから新run、認証・通信失敗はunitで確認）。TUIは各成功読取りの採用前にrunを照合するが、読取りのない間に既表示本文をrun交代直後に消去するためのpollingは追加していない。閉鎖時は現在のrunを再接続で確認し、異なる場合に自動入力へ戻さない。

### 受け入れ条件と証拠の対応

実画面の結果、既存producer試験、DTO・表示分岐の検査を区別する。`git-t4-final-smoke-partial-keyboard.log` は通常buildした配布Vueを埋め込むreleaseと隔離実Git、通常TTY 6シナリオ、Chromium 12シナリオの入口の結果である。Web関連の既存操作は `git-t4-final-browser-existing.log`（2件）と `git-t4-final-files-existing.log`（2件）でも確認した。以下の生ログは `.git/aidev-notification-fixtures/` にある。

| 条件 | 証拠と範囲 |
| --- | --- |
| AC1 履歴 | 実Chromiumと実TTYでマージの二親・参照・第一親差分・一覧への復帰を確認。空履歴、150件上限、ルート・空コミットは既存実Git producer smoke `git-baseline-working-tree.log` と `scripts/smoke_git_history.py`、両クライアントのDTO・表示分岐で照合した。空・上限を両画面の実Gitで反復したわけではない。 |
| AC2 変更 | 実ChromiumでMMの両モード、同名D/??、全体と単一、部分PJを確認。実TTYで同名D/??を別選択。空の未追跡とディレクトリ不可はWeb実Chromium fixture `git-t2-r1-browser.log` とTUI表示テスト、producer契約と照合。 |
| AC3 失効・異常 | 実ChromiumでPJ未設定・非repo、再選択、PJ付替、切断、run交代の旧応答を確認。実TTYで実HTTP取消・期限・PJ付替、旧runの遅延成功応答の不採用を確認。非対応・上限等のproducer契約は既存実Git smokeと型・表示分岐で照合し、両画面で全エラーを反復していない。 |
| AC4 配布物 | 狭幅Chromium、80×24 TTY、実Gitの比較を確認。TTY fixtureはindex・refs・全作業ファイル、Web fixtureはindex・refs・対象ファイルを前後比較。Web未保存編集の続行・破棄・保存後にGitを開いた。部分PJは実Chromiumと通常TTYで相対パス、差分と範囲外の除外を確認。TTYはリポジトリ全体のindex・refs・作業ファイルも前後比較した（`git-t4-tty-partial-r1.log`）。 |
| AC-I1 開閉 | 実Chromiumと実TTYの通常入口から一覧・差分・戻る・閉鎖・端末復帰を観測。 |
| AC-I2 選択・取消 | 実画面で行とモードを選択し、遅延HTTP中の戻る・対象変更を確認。閉鎖・切断後の不採用は実ChromiumとTUI実HTTP fixture、世代の詳細は対象unitで確認。 |
| AC-I3 キーボード | 実TTYでprefix・選択・水平移動・決定・Esc・復帰を確認。実Chromiumでは端末からCtrl+Shift+MとShift+TabでGit入口へ移り、行・差分スクロール・戻る・モード・閉鎖・端末入力までキーのみで確認（`git-t4-browser-keyboard-r2.log`）。長いパスを実画面で横スクロールする専用実測はない。 |
| AC-I4 フォーカス | Chromiumで見出し・通常runへの復帰、遅延確認中の別フォーカス維持、run交代後の再接続と現行run入力を確認。TTYはrun交代後に別タブから再選択して現在の描画と実入力を確認。 |
| AC-I5 通常入力 | 実TTYの独立したraw PTY受信記録で閲覧中のキー・貼付・ホイールは0バイト、閉鎖後のmarkerだけを受信。Webは実ブラウザの送信フレームと復帰後の画面出力を確認。 |

停止paneのTUI実TTY、両画面での全異常・上限の繰り返し、長いパス専用の実画面スクロールは未実測。TUIで読取りがない間の既表示本文はrun交代の即時通知では消去されないという製品上の限界は上記のとおり。

- 部分PJとWebキー操作の追加検証: `git-t4-tty-partial-r1.log`、`git-t4-browser-keyboard-r2.log`。初回はfixture作成時のインデント誤り、Webは端末内でTabを押したため入口へ移らず失敗した（`git-t4-tty-partial.log`、`git-t4-browser-keyboard.log`、`git-t4-browser-keyboard-r1.log`）。通常の端末操作からUIへ出るキーを使って再試行し通過した。

## 最終test判定

- 必須9条件は上の対応表の実測・既存producer・型と表示分岐の証拠でpass。停止paneのTUI実TTYなどの未実測と製品の制約は残し、全移行の完了を意味しない。
- 集計はWeb単体688、TUI単体127、配布Chromium12、関連既存Chromium4、Git画面fixture4、通常/部分PJとedgeの実TTY6を各一度数えて841 passed / 0 failed。修正前の失敗と再実行を合算しない。

## 起動確認（固定候補、作業フォルダ外）

- product固定候補: `ccab30ad`、detached worktree `/workspaces/sodashiitsu-rust-git-review-smoke-ccab30ad`。候補と同一のproduct sourceからビルドされたsodaのSHA-256は `08378ad08c543a68f718ac7ee596f7eacd438ec19c387a0598730338f13cbb86`。作業フォルダのproduct差分が空であることも確認した。
- fixtureと配布Browserは固定worktreeのコードから実行し、Browser harnessで配信assetと同候補のweb/distのbyte一致を検査した。既存の全単体テストは再実行していない。
- この固定起動確認の間だけaidev configを対象8コマンドへ切り替え、`scripts/aidev smoke`で実行した。終了後に元config bytesへ復元しdiffが空であることを確認。生ログ `.git/aidev-notification-fixtures/git-fixed-ccab30ad-smoke.log`。

```text
smoke: 20261128-native-local-workspace-git-review
$ cd /workspaces/sodashiitsu-rust-git-review-smoke-ccab30ad && PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_git.py /workspaces/sodashiitsu-rust/target/release/soda
PASS merge/parents, history selection, worktree diff, paste isolation, same pane restored
$ cd /workspaces/sodashiitsu-rust-git-review-smoke-ccab30ad && PYTHONDONTWRITEBYTECODE=1 SODA_GIT_PROJECT_SUBDIR=1 python3 scripts/smoke_terminal_git.py /workspaces/sodashiitsu-rust/target/release/soda
PASS merge/parents, history selection, worktree diff, paste isolation, same pane restored; partial project excluded outside files
$ cd /workspaces/sodashiitsu-rust-git-review-smoke-ccab30ad && PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_git_pending.py /workspaces/sodashiitsu-rust/target/release/soda
PASS pending actual Git HTTP cancelled by back; later current diff succeeds
deadline display: b'\x1b[?25l\x1b[0m\x1b[2J\x1b[1;1HGit\x1b[2;1Hh history  c changes  \xe2\x86\x91\xe2\x86\x93 select/scroll  \xe2\x86\x90\xe2\x86\x92 pan\x1b[3;1HEnter diff  a all  s unstaged  r refresh  Esc back/close\x1b[4;1HLoading\xe2\x80\xa6\x1b[?25l\x1b[0m\x1b[2J\x1b[1;1HGit\x1b[2;1Hh history  c changes  \xe2\x86\x91\xe2\x86\x93 select/scroll  \xe2\x86\x90\xe2\x86\x92 pan\x1b[3;1HEnter diff  a all  s unstaged  r refresh  Esc back/close\x1b[4;1HGit request: Rejected("file_timeout")'
PASS actual Git HTTP deadline returned to TUI
PASS management WS project change while HTTP pending; old diff absent and new project reopens
$ cd /workspaces/sodashiitsu-rust-git-review-smoke-ccab30ad && PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_git_run_change.py /workspaces/sodashiitsu-rust/target/release/soda
PASS run changed; reselected existing tab; current drawing and input restored; paste isolated
$ cd /workspaces/sodashiitsu-rust-git-review-smoke-ccab30ad && PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_git_stale_run.py /workspaces/sodashiitsu-rust/target/release/soda
PASS old successful response rejected after run changed
$ cd /workspaces/sodashiitsu-rust-git-review-smoke-ccab30ad && PYTHONDONTWRITEBYTECODE=1 python3 scripts/smoke_terminal_git_input_probe.py /workspaces/sodashiitsu-rust/target/release/soda
PASS raw PTY received zero Git keys/paste/wheel; after close received exact marker
$ cd /workspaces/sodashiitsu-rust-git-review-smoke-ccab30ad && PYTHONDONTWRITEBYTECODE=1 pnpm --dir web exec playwright test --config playwright.config.ts git-integration.spec.ts
✓ Lockfile passes supply-chain policies (verified 11d ago)
Lockfile is up to date, resolution step is skipped
Already up to date
Error:   × installing dependencies
  ╰─▶ Failed to create directory at "/workspaces/sodashiitsu-rust-git-review-
      smoke-ccab30ad/web/node_modules": workspace hoist directory is not a
      real directory

[WARN] The install that runs before scripts failed, so your node_modules may be out of sync with your lockfile. Set "verifyDepsBeforeRun: false" to skip this install.

Running 12 tests using 1 worker

(node:744534) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/12] tests/git-integration.spec.ts:20:1 › release Git view reads real merge and status without changing Git or leaking input
[2/12] tests/git-integration.spec.ts:28:1 › unsaved editor requires a decision before opening Git
[3/12] tests/git-integration.spec.ts:31:1 › delayed actual diff is discarded after reselection and close
[4/12] tests/git-integration.spec.ts:38:1 › unset project and non-repository remain distinct
[5/12] tests/git-integration.spec.ts:43:1 › project change invalidates an actual delayed HTTP response
[6/12] tests/git-integration.spec.ts:48:1 › saved editor can close and open Git
[7/12] tests/git-integration.spec.ts:51:1 › disconnect invalidates an actual delayed HTTP response
[8/12] tests/git-integration.spec.ts:56:1 › partial project uses relative paths and filters real Git changes
[9/12] tests/git-integration.spec.ts:60:1 › new run invalidates delayed Git and retains current terminal input
[10/12] tests/git-integration.spec.ts:64:1 › stopped pane can inspect Git without a running process
[11/12] tests/git-integration.spec.ts:67:1 › delayed focus verification cannot steal a later focus
[12/12] tests/git-integration.spec.ts:71:1 › keyboard alone opens Git, selects, scrolls, changes mode and returns to terminal
  12 passed (38.3s)
$ cd /workspaces/sodashiitsu-rust-git-review-smoke-ccab30ad && PYTHONDONTWRITEBYTECODE=1 pnpm --dir web exec playwright test --config git-playwright.config.ts
✓ Lockfile passes supply-chain policies (verified 11d ago)
Lockfile is up to date, resolution step is skipped
Already up to date
Error:   × installing dependencies
  ╰─▶ Failed to create directory at "/workspaces/sodashiitsu-rust-git-review-
      smoke-ccab30ad/web/node_modules": workspace hoist directory is not a
      real directory

[WARN] The install that runs before scripts failed, so your node_modules may be out of sync with your lockfile. Set "verifyDepsBeforeRun: false" to skip this install.

Running 4 tests using 1 worker

(node:746375) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/4] tests/git-ui.spec.ts:7:1 › history selection survives back, changes distinguish same path and directory
[2/4] tests/git-ui.spec.ts:8:1 › late response after target change is discarded and cannot steal focus
[3/4] tests/git-ui.spec.ts:10:1 › same path rows are selectable only in their status column
[4/4] tests/git-ui.spec.ts:11:1 › empty untracked text is distinct from an empty patch
  4 passed (2.4s)
smoke: pass (exit 0, 8 本)

```
