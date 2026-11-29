# テスト結果 · 通常TUIの選択SSH先Git閲覧

## 実装候補の単体確認

全製品・試験・fixtureを凍結し、主担当が実物を照合してから既存release targetで実行した。Web source・lock・配布資産と既存VT観測器は受入済み候補の最終fixture版と同一で、新たなWeb buildや全Webテストは行っていない。

候補v1のfmtはexit0。TUIは218件中217成功・1失敗・ignored0。失敗は新規testが通常の `#[test]` でTokioのsignal登録を含むfixtureを作ったためで、製品assertに到達する前の試験側の問題だった。raw `.git/aidev-notification-fixtures/tui-remote-git-verification/candidate-v1/tui.log`、exit101、保存test binary SHA256 `0d7149d4ded0220b102310c73f9e3a708b35875c831561550f8495abcecce7f4`。

```text
---- view::tab::machine::ownership_tests::remote_git_capability_gates_open_before_input_is_suspended stdout ----

thread 'view::tab::machine::ownership_tests::remote_git_capability_gates_open_before_input_is_suspended' (228371) panicked at crates/tui/src/view.rs:127:24:
there is no reactor running, must be called from the context of a Tokio 1.x runtime
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

test result: FAILED. 217 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.44s
```

修正は該当testの属性とasync指定のみ。主担当がこの差分だけであることを旧hashへ逆変換して確認し、製品・共有helper・他test・fixture・資産・依存の同一性を確認した。候補v2ではfmt exit0と修正した1件だけを実行し、exit0。先の217件を再利用し、TUIは重複除外218件成功。v1の失敗を隠さず、全218件をv2で再実行したとは扱わない。

```text
running 1 test
test view::tab::machine::ownership_tests::remote_git_capability_gates_open_before_input_is_suspended ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 217 filtered out; finished in 0.00s
```

## 単体確認終了時点の記録（後続で解消）

配布候補、実SSH・Git・TTY・PTY、4組の負対照と復元後の同正例、関連ローカル回帰、T1/T2独立点検は完了。cross・最終独立レビューとコミット済み別worktreeの起動確認は未完了。以下の途中経過は実行順の記録として残す。単体の成功をwork全体の受入とはしない。

## 実SSH初回の未成立とOS対照

候補v2のproduct buildはexit0、固定soda SHA256 `5060f677344595188110bb8bab929c04a0996a4edf570f6998e8e2d7d1c19fc6`。最初のallケースはexit1。A/Bの同一可視パス・異なる実repo、実namespace/server/bridge、機器選択とBの端末表示まで成立したが、Git履歴は `Git request: Rejected("git_unsupported")` を表示した。期待するBの履歴は得られず、完了フレームの判定で失敗した。負対照ではなく未成立の試験として残す。raw `tui-remote-git-verification/ssh-all-v2-r1/execute.log` と同ディレクトリの `terminal.tty` / `observations.json`。

```text
AssertionError: history-owner: no completed frame before deadline
```

主担当が私設namespaceの所有UIDと既存のloader選択条件を直接照合。OS単独対照ではmap-current-userのloader UID65534、ABI3。map-root-userとSHA同一の私設loaderコピーのbindでは内部UID0/mode755、loader --list /usr/bin/gitがexit0、ホストloaderのstat/hash不変を確認した。raw `.git/aidev-notification-fixtures/tui-remote-git-primary/loader-os-probe-r1.log`、exit0。この対照は製品・Gitリポジトリを起動せず、製品の結合成功へ加算しない。試験fixture側だけを調整し、同じ固定配布物で結合をやり直す。

## 同じ配布物での実SSH・実Git・実TTY

namespace側だけの修正後、同じ候補v2でall-r2はGitの実履歴・二親・参照と差分を表示した。PageDown後の試験が、画面にない040番台の行を期待して失敗した。主担当が保存TTYを既存VT観測器で読み、実際は003〜038番の行に移動していることを確認した。003の表示とスクロール前B_STAGEDの不在を判定する1式だけを直した。各fixture版の差分・hash・固定実行物の同一性を記録し、RustやWebを再ビルドしていない。

all-r3はexit0（61.95秒）。同一可視絶対PJパス・同workspace/pane UUID・A/B別実repoを実SSH経由で操作し、60の完了VTフレームを保存した。フレーム数をテスト件数には数えない。履歴・merge二親/参照、部分PJ外の除外、四POST、stage/unstage・単一/全体・未追跡、空/非repo/未設定/上限/取得中/期限、一覧と差分の往復を確認した。Gitのworktree・index・refs・objectsの前後比較も成功。

閲覧中と閉鎖後の新しいWS welcome保持中に投入したキー・貼付け・スクロールはPTYへ届かず、解放後の現在frameとpane/run一致ACK要求sequence2の観測後、一度送った `RETURN_FRESH` だけがBへ1回届いた。A差分は空。実Bの開始済みGit子のPID/starttimeを追い、取消後回収と後続要求を確認した。期限は8.169秒で取得不能表示 `Unavailable`、子回収も確認した。中継期限が先に働いた表示をB由来file_timeoutとは主張しない。遅延応答後のPJ失効、表示済み結果のPJ失効、物理接続交代・新接続、run交代後の旧内容消去と旧入力0を確認した。

capability-r1もexit0（17.68秒）。私設SSHのHelloからGit能力だけを除き、通常TUIの利用不可表示と入力継続を確認した。観測したB向けGit POST・Git status GETは増分0。AのGit照会開始0は私設Unix listener単体との分担であり、このケースでAの全HTTPを別代理観測したとは扱わない。

raw: `.git/aidev-notification-fixtures/tui-remote-git-verification/ssh-all-v2-r3/` と `ssh-capability-v2-r1/`。各argv/log/exit/receiptと全tool結果、現在frameのANSI/JSON/境界、実run/PID/ACK/PTY観測を保存した。個別の認証lease失効は既存scope/lease試験と今回の401分類・Viewer失効単体に分担し、新しいallケースで独立した認証失効を実演したとは主張しない。

## ローカル回帰の初回同期と結果

旧normal driverは今回候補だけでなく前の受入済みscrollback-v5配布物でもGit表示前に同じtimeoutとなった。最初の集約runnerは終了143で子のwait結果が残らず、送信元は未特定。生ログとtool終了は保存し、成功に読み替えない。前候補の別session診断では子exit1、Git未表示の同じ失敗を保存した。

5つの既存driverの初回同期だけを、既存LocalTapの投影ACK要求と、1回の固有printfの実出力/新promptまたはraw fenceの実受領に変更した。raw fenceはbaselineに残し、受領ログを消していない。各driverを独立sessionで実行しPID/PGID/SIDを記録した。今回候補のnormal・partial・pending・run-change・stale-run・inputの6シナリオ全てexit0。既存のPJ失効の文言・Esc二段操作も維持して通過した。raw `local-v2-r2/`。新しく成功と数えるのは6シナリオであり、失敗した旧fixtureや同じ再実行を合計しない。

ローカル回帰終了時点の重複除外はTUI218件・新実SSH2シナリオ・ローカル6シナリオの計226。負対照・復元、独立点検と最終レビュー、外部worktree起動確認が残っており、まだwork全体の完了ではない。

## 負対照と復元後の同正例

4変異を一つずつreleaseで作り、意図した失敗を確認した。各変異後は実 `cmp --silent` exit0、全ソース/mode/資産hash一致とtargetの固定soda復元を確認し、保存した同一正例で同じケースまたはexact単体を再実行してexit0。次の変異はこの確認後に開始した。4対は追加の正例件数へ水増ししない。

### N1 宛先固定

四POSTだけをAの生パスへ向け、BのPJ管理WSとstatus GETを維持。B選択の完了Gitフレームに実AのROOT_Aが現れ、対象取り違えのassertで失敗した。

実行argv・環境・終了・全生ログは `.git/aidev-notification-fixtures/tui-remote-git-verification/negative-owner-v2-r1`。負側の生出力:

```text
$ ./scripts/smoke --tui-remote-git
remote Git evidence: /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-remote-git-verification/negative-owner-v2-r1/negative-evidence/remote-git-f49a6258c4abe75f45337059
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_remote_git.py", line 804, in <module>
    main(Path(sys.argv[1]).resolve(strict=True), sys.argv[2])
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_remote_git.py", line 526, in main
    assert 'ROOT_A' not in result, 'owner mismatch: local A Git appeared in B frame'
           ^^^^^^^^^^^^^^^^^^^^^^
AssertionError: owner mismatch: local A Git appeared in B frame
```

復元cmp0、同じ保存正例exit0、pair_passed=true。変異実行物SHA256 `bd1a9e22f85638b52a8157c2c37928c877b6510374c23a77937843499b314d0f`。

### N2 表示済み結果の消去

失効flag・noticeとrequest取消を保ち、表示済み内容の消去だけを除去。完了フレームのbyte境界25887〜26556、132列40行で、失効案内とSIDE_B/ROOT_B/MAIN_B/MERGE_B/B_MERGE_REFが併存した。別の起動失敗やtimeoutではない。

実行argv・環境・終了・全生ログは `.git/aidev-notification-fixtures/tui-remote-git-verification/negative-invalid-v2-r1`。負側の生出力:

```text
$ ./scripts/smoke --tui-remote-git
remote Git evidence: /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-remote-git-verification/negative-invalid-v2-r1/negative-evidence/remote-git-d746c84546f4abcc798267e9
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_remote_git.py", line 804, in <module>
    main(Path(sys.argv[1]).resolve(strict=True), sys.argv[2])
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_remote_git.py", line 666, in main
    frames.complete('project-invalidated', lambda s: 'Project or connection changed' in s,
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_remote_git.py", line 281, in complete
    assert bad not in text, f'{label}: forbidden marker {bad} in current frame'
           ^^^^^^^^^^^^^^^
AssertionError: project-invalidated: forbidden marker SIDE_B in current frame
```

復元cmp0、同じ保存正例exit0、pair_passed=true。変異実行物SHA256 `daef2d43e3791b14cd1b1ce13c30be25ef4b957a8a85c3e52f91ac2add4444c6`。

### N3 未対応Openと同read通常入力

未対応Openを同readの境界にしない条件だけを除去し、実Viewer/TTYの試験で通常のabが失われるassert失敗を確認した。

実行argv・環境・終了・全生ログは `.git/aidev-notification-fixtures/tui-remote-git-verification/negative-cap-boundary-v2-r1`。負側の生出力:

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-tui --message-format=json view::tab::machine::ownership_tests::remote_unsupported_git_keeps_same_read_keys_for_the_current_pane -- --exact --nocapture
running 1 test

thread 'view::tab::machine::ownership_tests::remote_unsupported_git_keeps_same_read_keys_for_the_current_pane' (318593) panicked at crates/tui/src/view/tab/machine/ownership_tests.rs:1097:5:
assertion failed: matches!(viewer.signals.input.as_mut().unwrap().take(), Some(Job::Keys(bytes))
    if bytes == b"ab")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test view::tab::machine::ownership_tests::remote_unsupported_git_keeps_same_read_keys_for_the_current_pane ... FAILED

failures:

failures:
    view::tab::machine::ownership_tests::remote_unsupported_git_keeps_same_read_keys_for_the_current_pane

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 217 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

復元cmp0、同じ保存正例exit0、pair_passed=true。変異実行物SHA256 `621050e3b5f226f3ee8cab683bebce27c6c0f2bb8af9ca3623635ff3b277fbcd`。

### N4 ローカルのEsc二段操作

ローカル無効化で元のdiff/fromページを保つ2行だけを除去し、HistoryとDiffのassert失敗を確認した。この単体はhelperのページ契約の検証であり、呼出し側の案内文字列を単独で検出する試験とは主張しない。案内と実際のPJ交代からEsc二段操作の結線は、別のlocal pendingシナリオの成功で確認した。

実行argv・環境・終了・全生ログは `.git/aidev-notification-fixtures/tui-remote-git-verification/negative-local-escape-v2-r1`。負側の生出力:

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-tui --message-format=json view::tab::git::tests::local_project_invalidation_keeps_diff_back_then_close_and_notice -- --exact --nocapture
running 1 test

thread 'view::tab::git::tests::local_project_invalidation_keeps_diff_back_then_close_and_notice' (320929) panicked at crates/tui/src/view/tab/git.rs:788:9:
assertion `left == right` failed
  left: History
 right: Diff
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test view::tab::git::tests::local_project_invalidation_keeps_diff_back_then_close_and_notice ... FAILED

failures:

failures:
    view::tab::git::tests::local_project_invalidation_keeps_diff_back_then_close_and_notice

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 217 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

復元cmp0、同じ保存正例exit0、pair_passed=true。変異実行物SHA256 `04bb4482b9515ab74bf77acd0dd38f381ac71aa799423c32e23f36eadb426eaf`。

## 受け入れ基準の対応

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。実SSH all-r3のB所有フレーム・同可視パス別repo・部分PJ、N1でA誤表示を検出。 |
| AC2 | pass。実履歴・merge二親/参照、stage/unstage/untracked、全体/単一差分、一覧往復。 |
| AC3 | pass。実取消/子回収、PJ失効・物理接続交代・run交代、N2の表示済み旧結果検出。認証は既存scope/leaseと今回の401分類/Viewer単体の組合せ。 |
| AC4 | pass。取得中・能力なし・未設定/非repo/空/上限/期限、A照会0単体とB照会0実SSH、実Git前後不変。 |
| AC5 | 実SSH/TTY/PTYの同run復帰、4負対照・復元正例と6ローカル回帰、独立taskcheck/cross、利用手順は完了。外部worktree起動とfresh final指摘0を確認し、最終pass。 |
| AC-I1 | pass。実キーで開く・一覧/差分/閉じる・保留取消。 |
| AC-I2 | pass。実一覧/差分の選択と取消、空と失敗の区別。 |
| AC-I3 | pass。実TTYキー操作で履歴・変更・差分・スクロール・更新・復帰。 |
| AC-I4 | pass。同じB pane/runの現在表示とACK後だけ復帰。run交代時の旧入力0。 |
| AC-I5 | pass。閲覧中/復帰welcome保持中のキー・paste・scroll0、現在ACK後のfresh1、A不変。 |

## 未検証の穴・対象範囲

選択範囲のignored/skippedは0。Linuxの私設SSH/TTYが対象で、他OSの新規検証は行っていない。投影休止中の観測されないrun/PJのABAや連続inode同一性は保証しない。個別認証lease失効を新しい実SSHシナリオで独立実演したとは主張しない。Web全量・無関係server全量はソース/資産同一性に基づき再実行していない。人間のPRレビューは未実施。

## 起動確認（smoke）

コミット70cf3790の別worktree `/workspaces/sodashiitsu-rust-tui-remote-git-smoke-70cf3790` で凍結1663ソースと配布資産を照合し、同じ固定候補v2を通常起動した。実SSH/実Git/実TTY/PTYで閲覧・失効・取消・同run入力復帰まで成功。Cargo/Web buildの再実行なし。親のsmoke設定は実cmp0・元SHA完全一致で復元した。 [記録](evidence/formal-smoke.json)

```text
smoke: 20261128-native-tui-remote-git-review
$ cd /workspaces/sodashiitsu-rust-tui-remote-git-smoke-70cf3790 && ./scripts/smoke --tui-remote-git
remote Git evidence: /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-remote-git-verification/formal-outside-r1/ssh/remote-git-bfcc69cab21e8f474ea181d2
PASS real TUI, SSH, same-path Git and private PTYs
smoke: pass (exit 0)
```

機能試験226 uniqueに、コミット済み外部起動1件を別枠で加え、最終集計227 passed / 0 failed / 0 skipped。負対照4組とその正例再実行は加算しない。fresh final R1も指摘0で通過した。

## 最終判定

10基準すべてpass。227 unique passed / 0 failed / 0 skipped、4負対照と復元正例は別計数。T1/T2 taskcheck・cross・fresh final R1はいずれも指摘0。途中失敗は上記の履歴と集約証跡に保持し、最終候補の未解決失敗は0。
