# テスト結果: 通常TUIの個別ペイン管理

## 状態

関連187 unique成功（Rust129 + 既存TTY41 + 新規TTY17）、現候補で失敗/ignored0。初回fixture失敗と修正は下の履歴に残す。6つの実負対照で目的のassertion失敗・実cmp/SHA/mode復元・同じ保存正例の再成功を観測した。T1/T2 taskcheckとcrossは指摘0件。正式な外部worktree smoke17caseは成功。停止改名と改名→終了の一続きの操作の補強も、更新コミットの外部worktreeで正式smoke成功。fresh final R1はmust/should/nit各0で、本workの範囲を受け入れた。

## 実行したもの

- `cargo fmt -- --check`: pass。
- Rust129: domain8 + protocol6 + server16 + TUI99。TUIは同一固定正例SHA `a0ff8b0a5a47ae28b92bee4bdfe5cf4a9daa25dee2645f3bb554b7c3a8df7ad3`。
- 実TTY: 新規17と既存41。固定`soda` SHA `90c46492a26ece4a0175861e294e8b0737a4b1baf23d390f0faa3d28cf827a03`、Rust/build1267入力。

## 失敗の証跡

初回失敗・修正・実負対照の生出力を下の実行履歴に保持する。現候補の関連検証に未解決の失敗はない。

## 起動確認（smoke）

コミット43c99b4aの外部worktreeで `aidev smoke` が17case成功、82.59秒。生出力は末尾の正式smoke節、receiptは `evidence/formal-smoke-v2.json`。追加2経路も8c0e0694で正式smoke成功、13.59秒。

## 未検証の穴 / 検証する層

受付後保存を保留してcallerが切断する経路はT1の実private HTTP/actor試験で観測した。実TTYは適用済みlost200・受付前HTTP送信保留・ACK前後と再送ゼロを観測する。単一実TTYで受付後savepauseを行ったとは主張しない（D17）。app/view保護はT1、app-onlyの自然安全終了は実際の宣言済みappとTUIで確認した。追加2経路も正式smoke成功。fresh final R1は指摘0件で、11基準をpassと判定した。

## T1初回の実行

- `cargo test --release --locked -p sodashitsu-domain --test operations`: 8 passed / 0 failed / 0 ignored（domain-positive-v1.log/json）。新private経路やUIの合格を意味しない。

- protocol-build-v1: releaseビルド合格。保存した同じ `positive-t1-v1/protocol-tests local_tui::tests:: --test-threads=1`: 6 passed / 0 failed / 0 ignored（protocol-positive-v1.log/json）。必須nullable・Verifyの余分なfocus・既存ワイヤーを含む。現時点14 unique、サーバー試験はビルド中。

- server-build-v1: releaseビルド合格。保存した同一server-testsで private bridge11、pane proof/保護4、共有の適用後分類1が合格（server-positive-v1-bridge/proof/classification.log/json）。合計は8+6+11+4+1=30 unique。

## T1の実負対照と復元

observed hashから生存slot/run情報だけを除き、同じrelease targetで実際に再ビルドした。元と同じpane UUIDの背景run再起動が検出されず、以下の意図したassertが失敗した。実cmp0・SHA/mode一致で元ソースに復元し、保存済みの同じ正例server-testsで同じ実private経路が再合格した。再実行は件数へ加算しない。

```text
$ <isolated negative server-tests> private_pane_flow_preserves_original_surviving_run --test-threads=1

running 1 test
test runtime::bridge::local_tui::tests::pane_management::private_pane_flow_preserves_original_surviving_run ... FAILED

failures:

---- runtime::bridge::local_tui::tests::pane_management::private_pane_flow_preserves_original_surviving_run stdout ----

thread 'runtime::bridge::local_tui::tests::pane_management::private_pane_flow_preserves_original_surviving_run' (3) panicked at crates/server/src/runtime/bridge/local_tui/tests/pane_management.rs:247:5:
surviving run change invalidates witness
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::bridge::local_tui::tests::pane_management::private_pane_flow_preserves_original_surviving_run

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1459 filtered out; finished in 0.46s

```

[T1証明](evidence/t1-verification.json) / [復元証明](evidence/negative-survivor.json)。負対照はコンパイル成功0・実テスト失敗101であり、コンパイルエラーを合格根拠にしていない。

## F17初回: fixtureの認証値

初回のworkspace実HTTP fixtureがUnauthorizedで失敗した。修正前の実出力を保存し、製品の認証条件とfixture値を照合する。

```text
$ <isolated saved tui-tests> connection::workspace_management::tests:: --test-threads=1

running 3 tests
test connection::workspace_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit ... FAILED
test connection::workspace_management::tests::strict_context_and_result_classification ... ok

failures:

---- connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit stdout ----

thread 'connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit' (4) panicked at crates/tui/src/connection/workspace_management.rs:231:22:
called `Result::unwrap()` on an `Err` value: Unauthorized
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit

test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 235 filtered out; finished in 0.00s

```

## F17修正後と実行順の訂正

fixture認証値の修正後、同じ保存正例v2でtab管理2件・workspace管理3件が合格した。保存のコピー処理が完了する前にworkspace実行を開始したrootの段取りで、一度だけ実行ファイル未生成の127が出た。保存完了を待って別attempt名v2bで再実行し合格。これは製品のテスト失敗/負対照とは数えない。

```text
$ <isolated saved tui-tests v2> connection::workspace_management::tests:: --test-threads=1
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/isolated-test.sh: 4: exec: /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/positive-t2-f17-v2/tui-tests: not found
```

最終F17は5 unique（gateway2＋既存分類2＋実client上限1）、失敗/ignored0。現時点T1の30と合わせ35 unique。T2本体と入力gateはこれからでありT2のcheckboxは未完了。

## F17負対照ドライバーの整形追従

初回ドライバーはrustfmt後のmatch arm形状に置換needleが合わず、変異前のassertで停止した。全1264ファイルのSHAが凍結v2に一致しており、ソース変異・ビルド・実テストは未開始。実際の整形済み構文を読んでドライバーだけ直し、新attempt名で進める。以下は製品の負対照成功に数えない。

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/negative-f17.py", line 9, in <module>
    assert text.count(needle)==1;mutant=text.replace(needle,replacement,1);(d/'mutation.patch').write_text(''.join(difflib.unified_diff(text.splitlines(keepends=True),mutant.splitlines(keepends=True),fromfile=str(p),tofile=str(p))))
           ^^^^^^^^^^^^^^^^^^^^^
AssertionError
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/negative-f17-sequence.py", line 6, in <module>
    subprocess.run([sys.executable,str(p),kind],cwd=r,check=True)
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['/usr/bin/python3', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/negative-f17.py', 'tab-504']' returned non-zero exit status 1.
```

## F17の実負対照3件

両classifierの504を旧受付拒否へ戻す変更をそれぞれ別に、workspace専用の受信上限を旧8KiBへ戻す変更を別に実施した。各回は実releaseビルド0・意図したassert失敗101を確認し、実cmp0・SHA/modeでソースを復元後、保存した同一正例v2で同じ試験が再合格してから次へ進めた。再実行を件数へ加算しない。

```text
$ <isolated mutant tui-tests> tab-504

running 1 test
test connection::tab_management::tests::gateway_timeout_is_unknown_after_possible_admission ... FAILED

failures:

---- connection::tab_management::tests::gateway_timeout_is_unknown_after_possible_admission stdout ----

thread 'connection::tab_management::tests::gateway_timeout_is_unknown_after_possible_admission' (3) panicked at crates/tui/src/connection/tab_management.rs:106:9:
504 can occur after the actor accepted the job
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    connection::tab_management::tests::gateway_timeout_is_unknown_after_possible_admission

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 237 filtered out; finished in 0.00s

```

```text
$ <isolated mutant tui-tests> workspace-504

running 1 test
test connection::workspace_management::tests::gateway_timeout_is_unknown_after_possible_admission ... FAILED

failures:

---- connection::workspace_management::tests::gateway_timeout_is_unknown_after_possible_admission stdout ----

thread 'connection::workspace_management::tests::gateway_timeout_is_unknown_after_possible_admission' (3) panicked at crates/tui/src/connection/workspace_management.rs:145:9:
504 can occur after the actor accepted the job
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    connection::workspace_management::tests::gateway_timeout_is_unknown_after_possible_admission

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 237 filtered out; finished in 0.00s

```

```text
$ <isolated mutant tui-tests> workspace-body

running 1 test
test connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit ... FAILED

failures:

---- connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit stdout ----

thread 'connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit' (3) panicked at crates/tui/src/connection/workspace_management.rs:227:9:
valid workspace context over 8 KiB must be accepted
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 237 filtered out; finished in 0.00s

```

F17の関連5 uniqueは合格。T2のペイン管理本体・入力gateは未完了で、タスクは未チェックのまま継続する。

### T2 全操作実装の初回コンパイル checkpoint

Terra の STOP EDITING 後に root が `cargo fmt` を実行。初回は次の構文エラーで終了1（負対照ではない）。root は `pane_safe_exit` のネストした iterator を明示的な for ループへ置き換え、再整形を通した。

```text
error: mismatched closing delimiter: `}`
   --> crates/tui/src/view/tab/pane_management.rs:323:28
323 |         let ids = state.map(|doc| ...
    |                            ^ unclosed delimiter
Error writing files: failed to resolve mod `pane_management`: cannot parse ...
```

整形後の 1267 入力ファイルを `source-freeze-t2-flow-v1.json` に固定し、`tui-flow-build-v1` として release lib の型・借用・fixture 適合を検証中。T2 完了・受入には計上していない。

release lib build `tui-flow-build-v1`: 成功、46.90秒。固定した同一正例binaryで関連92件を実行し91件成功・1件失敗。入力gateの実Viewer assertionを含むownership15件は成功。正例SHAと各群の実行記録は `evidence/t2-flow-checkpoint-v1.json`。

初回の失敗生出力（fixture期待値の不整合、負対照ではない）:

```text
---- interactive::tests::fixed_pane_chord_notifies_and_preserves_same_read_input stdout ----

thread 'interactive::tests::fixed_pane_chord_notifies_and_preserves_same_read_input' (9) panicked at crates/tui/src/interactive.rs:1209:9:
assertion failed: matches!(input.take(), Some(Job::Keys(bytes)) if bytes == b"a")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

```

root は既存 `Interactive::push` が隣接Keysを結合する実装を確認。a/b別jobの要求を、順序を保った `ab` の受信観測へ直す。同時に、取消後 `display_tab` までinput overlay解除を通らない製品上の欠陥を発見し、T2内で修正中。checkpoint後もタスクは未完了。

### T2 全操作実装 checkpoint v2

release lib build 48.56秒成功。固定正例 `positive-t2-flow-v2/tui-tests`（SHA `a504cea206a28c065e1ec9b74b7b79a315bb4f9e12d137398200c297818ac8e8`）で interactive30、pane接続3、tab接続10、pane確認1が成功。ownershipは14成功・1失敗。追加gate検証が `suspend_for_switch` で既存browse試験の描画witnessを消す前提汚染を修正する。負対照ではない。

```text
---- view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input stdout ----

thread 'view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input' (12) panicked at crates/tui/src/view/tab/machine/ownership_tests.rs:237:5:
assertion failed: viewer.open_browse().unwrap()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

```

終了確認の物理readについて、mouse/reportをdecoderが除くと単独yに見える組合せをrootが一次コードから検知。元readの単独y保証と回帰試験を同T2内で補強中。T2は未完了のまま。

### T2 checkpoint v3–v5

v3のrelease lib build52.26秒成功。修正後のinteractive30、ownership15、pane確認1がすべて成功。正例binaryは `positive-t2-flow-v3/tui-tests`（SHA `9cbcf0cab683c36bb6809049ba1c3811caddf885cbb6b4fd0498580a04ad2449`）。

rootは最終verify成功後の通常経路でもredrawし、閲覧・mouse用描画witnessを発行する補強を追加。編集scriptでtest側の置換needleが一致しないassertionが発生し、製品側だけ変更されたv4を先にビルドした（47.85秒成功、テスト実行/受入には未使用）。製品エラーや負対照成功とはしない。v5で実Viewer testを実際のfinish_pane_management呼出しとwitness確認に直し、1267source固定後再ビルドする。

### T2 最終単体・接続・入力境界検証

v5 release lib build32.08秒成功。同一固定正例binary（SHA `a0ff8b0a5a47ae28b92bee4bdfe5cf4a9daa25dee2645f3bb554b7c3a8df7ad3`）で99件成功・0失敗・0無視。input35 + interactive30 + pane接続3 + tab接続10 + ownership15 + pane確認1 + 既存tab分類2 + workspace分類/本文3。T1の30件との合計129件で、再実行は加算しない。`cargo fmt -- --check` 成功。1267sourceのSHAが正例freezeと一致することを実確認。

実負対照 `negative-pane-gate-v1`: mutant build0、目的のassertionで101、実cmp/SHA/mode復元、同一保存正例0。失敗生出力:

```text

running 1 test
test view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input ... FAILED

failures:

---- view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input stdout ----

thread 'view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input' (3) panicked at crates/tui/src/view/tab/machine/ownership_tests.rs:213:5:
pane management must keep input gated after ACK and before final verify
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 244 filtered out; finished in 0.00s


```

実負対照 `negative-pane-physical-read-v1`: mutant build0、目的のassertionで101、実cmp/SHA/mode復元、同一保存正例0。失敗生出力:

```text

running 1 test
test view::tab::pane_management::tests::close_accepts_only_a_distinct_physical_y_read ... FAILED

failures:

---- view::tab::pane_management::tests::close_accepts_only_a_distinct_physical_y_read stdout ----

thread 'view::tab::pane_management::tests::close_accepts_only_a_distinct_physical_y_read' (3) panicked at crates/tui/src/view/tab/pane_management.rs:763:9:
assertion failed: !close_confirm(&read(&mut input, b"y\x1b[<0;2;3M"))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::pane_management::tests::close_accepts_only_a_distinct_physical_y_read

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 244 filtered out; finished in 0.00s


```

T2独立taskcheck R1は指摘0件。T3の実TTY・外部worktree smoke・cross・fresh finalはこれから実施し、現時点でwork全体は未受入。

### T3 実TTY初回 checkpoint

product release build201.62秒成功。d440b9faのRustソース1267入力を固定した候補 `candidate-v1/soda`（SHA `90c46492a26ece4a0175861e294e8b0737a4b1baf23d390f0faa3d28cf827a03`）を保存。新fixtureのprivateコピーでexplicit happyを実行したが、管理キーを押す前の準備で失敗した。負対照ではない。

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v1/smoke_terminal_pane_management.py", line 462, in <module>
    main(str(binary), log)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v1/smoke_terminal_pane_management.py", line 450, in main
    run(root / name, log / name)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v1/smoke_terminal_pane_management.py", line 432, in <lambda>
    ('explicit', lambda r, l: persistence(soda, r, l, True)),
                              ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v1/smoke_terminal_pane_management.py", line 68, in persistence
    start, second_receipt = launch(tty, second, root, log)
                            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py", line 31, in launch
    fence(tty, receipt, log, 'original-ready')
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 95, in fence
    raise AssertionError(name + ': fresh PTY input was never received')
AssertionError: original-ready: fresh PTY input was never received
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v1/smoke_terminal_pane_management.py", line 464, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--pid', '--fork', '--kill-child', '--mount-proc', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v1/smoke_terminal_pane_management.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/candidate-v1/soda', '--isolated']' returned non-zero exit status 1.

```

rootが保存済み完成VTを開き、上下分割で既存 `receipt_for` が画面全体の最初のCHILD（first）を拾い、active secondのfenceに誤用していることを確認。selected paneの実status PID・runと描画ACKを対応させるfixtureへ修正する。製品失敗としては扱わず、未検証のhappyを成功件数に加算しない。

### T3 private checkpoint v2–v4 / 既存回帰

v2 explicit happy 成功8.58秒。v3ではdefault/explicitが通り、close-and-cancel準備の既存ready helperの全画面erase前提で失敗した。選択pane/runの実ACK・status PIDの完成VT・fresh PTY fenceへ置換したv4では、残り15case中10成功、5失敗（app-only候補取得、競合の誘発時点、zoom完了待ち、受付前遅延の要求数、固定paneの見出し形式）。生出力は次の通り。初期化・期待値の不整合を製品不具合と決めつけず、観測を直して切り分ける。

`tui-pane-all-v3`:

```text
{"completed": ["default"]}
{"completed": ["default", "explicit"]}
READY initial pane_ack request {'pane_id': '2c6cde15-1f70-481f-b5fa-6d29fe7ef561', 'run_id': 'a8e36083-c57e-472f-af06-c15cd12446b8', 'sequence': '1'}
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v3/smoke_terminal_pane_management.py", line 593, in <module>
    main(str(binary), log)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v3/smoke_terminal_pane_management.py", line 581, in main
    run(root / name, log / name)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v3/smoke_terminal_pane_management.py", line 559, in <lambda>
    ('close-and-cancel', lambda r, l: close_and_cancel(soda, r, l)),
                                      ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v3/smoke_terminal_pane_management.py", line 148, in close_and_cancel
    start, second_receipt = launch_split(tty, url, cookie, second, root, log, True)
                            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v3/smoke_terminal_pane_management.py", line 64, in launch_split
    ack_ready(tty, pane, COLUMNS, ROWS, received=receipt)
  File "/workspaces/sodashiitsu-rust/scripts/terminal_git_readiness.py", line 52, in ready
    tty.receive(remaining, b'resize frame')
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'resize frame'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v3/smoke_terminal_pane_management.py", line 595, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--pid', '--fork', '--kill-child', '--mount-proc', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v3/smoke_terminal_pane_management.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/candidate-v1/soda', '--isolated']' returned non-zero exit status 1.

```

`tui-pane-v4-app-only`:

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 663, in <module>
    main(str(binary), log)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 651, in main
    run(root / name, log / name)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 630, in <lambda>
    ('app-only', lambda r, l: app_only(soda, r, l)),
                              ^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 587, in app_only
    candidate = next(c['selection'] for c in catalogue['candidates']
                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
StopIteration
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 665, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--pid', '--fork', '--kill-child', '--mount-proc', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/candidate-v1/soda', '--isolated']' returned non-zero exit status 1.

```

`tui-pane-v4-stale-parent-focus`:

```text
READY initial pane_ack request {'pane_id': '73c6359e-0639-46c1-9c18-e007135fcd70', 'run_id': 'd9fdef46-2a86-420c-8b77-eed07f07a7c8', 'sequence': '1'}
READY raw PTY fence received GIT_READY_1877c6952e44403fb8f77b42d2e71190 baseline bytes 42
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 663, in <module>
    main(str(binary), log)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 651, in main
    run(root / name, log / name)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 634, in <lambda>
    ('stale-parent-focus', lambda r, l: parent_return(soda, r, l, 'workspace', 'focus')),
                                        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 511, in parent_return
    tty.until(b'VIEWER_STATUS_0', offset, timeout=20)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'VIEWER_STATUS_0'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 665, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--pid', '--fork', '--kill-child', '--mount-proc', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/candidate-v1/soda', '--isolated']' returned non-zero exit status 1.

```

`tui-pane-v4-zoom`:

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 663, in <module>
    main(str(binary), log)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 651, in main
    run(root / name, log / name)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 636, in <lambda>
    ('zoom', lambda r, l: stopped_and_zoom(soda, r, l, False)),
                          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 442, in stopped_and_zoom
    screen = dialog(tty, b'x', log, 'close')
             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 42, in dialog
    return frame(tty, title, log, name, after=offset, predicate=complete)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: close: 'Close pane' absent from completed screen: ['Local / Ctrl+B m / input 2f84c137 / Sodashitsu tab c62fc036', '> 2f84c137 active', 'CHILD_11                                                                                                                           │', 'RESPONSE_Fde4a8a727a                                                                                                               █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   │', '                                                                                                                                   │']
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 665, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--pid', '--fork', '--kill-child', '--mount-proc', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/candidate-v1/soda', '--isolated']' returned non-zero exit status 1.

```

`tui-pane-v4-delayed-before-send`:

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 663, in <module>
    main(str(binary), log)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 651, in main
    run(root / name, log / name)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 639, in <lambda>
    ('delayed-before-send', lambda r, l: delayed_before_send(soda, r, l)),
                                         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 551, in delayed_before_send
    assert len([x for x in tap.starts if PATH in x]) == 3
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 665, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--pid', '--fork', '--kill-child', '--mount-proc', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/candidate-v1/soda', '--isolated']' returned non-zero exit status 1.

```

`tui-pane-v4-fixed-pane`:

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 663, in <module>
    main(str(binary), log)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 651, in main
    run(root / name, log / name)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 641, in <lambda>
    ('fixed-pane', lambda r, l: fixed(soda, r, l, 'pane')),
                                ^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 230, in fixed
    start, receipt = launch(tty, pane, root, log)
                     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py", line 26, in launch
    normal(tty, pane, log, 'original')
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py", line 17, in normal
    return frame(tty, 'input ' + pane[:8], log, name, after=after,
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: original: 'input b09a5e7b' absent from completed screen: ['Sodashitsu 127.0.0.1:36587 / b09a5e7b / input', 'CHILD_11                                                                                                                            ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ']
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py", line 665, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--pid', '--fork', '--kill-child', '--mount-proc', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v4/smoke_terminal_pane_management.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/candidate-v1/soda', '--isolated']' returned non-zero exit status 1.

```

同じ固定候補で、コミット済み外部worktreeの既存fixtureからworkspace10+tab9+split5+direction6+zoom5+tab-navigation6の41caseが成功。起動orchestrationはroot cwd、実行したPythonは外部worktreeの固定ソース。実TTY/専用state/network/PID隔離を使い、Web/Cargo再ビルドなし。詳細 `evidence/t3-existing-regressions.json`。新caseと再実行を重複加算しない。

### T3 private残件修正後の実TTY結果

v5でapp-only、stale-parent-focus、zoom、fixed-paneの4case成功。delayed-before-sendは保留解除後に旧上流接続へのsendが失敗し、relay前に終了して完了イベントを観測できず失敗した（製品失敗・負対照ではない）。生出力:

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v5/smoke_terminal_pane_management.py", line 743, in <module>
    main(str(binary), log)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v5/smoke_terminal_pane_management.py", line 731, in main
    run(root / name, log / name)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v5/smoke_terminal_pane_management.py", line 719, in <lambda>
    ('delayed-before-send', lambda r, l: delayed_before_send(soda, r, l)),
                                         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v5/smoke_terminal_pane_management.py", line 613, in delayed_before_send
    assert tap.before_response_done.wait(20), 'delayed upstream response not observed'
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: delayed upstream response not observed
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v5/smoke_terminal_pane_management.py", line 745, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--pid', '--fork', '--kill-child', '--mount-proc', '--net', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/t3-checkpoint-v5/smoke_terminal_pane_management.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/candidate-v1/soda', '--isolated']' returned non-zero exit status 1.

```

v6はHTTP body全体と操作を記録し、上流の実送信エラー/EOFを観測してから状態を比較する。delayed-before-send・lost・gatesの3case成功。privateのunionは17case成功、再実行を重複計上しない。候補と各caseの最終成功runは `evidence/t3-private-verification.json`。旧回帰41とRust129を含む187 unique。正式な外部worktree smokeと全体点検/最終レビューはまだ実施前。

## 正式な外部worktree起動確認 v2

preflight v1は、gitignoreされた依存vendor内部のCargo.lockが外部worktreeに存在しないため、source1267全一致assertで中止した。構成変更もsmoke起動も行う前のharnessエラーであり、製品エラーではない。v2では実workspaceが使うroot Cargo.lockを含む1266コミット済み入力を照合し、非使用のvendor内部lock1件を明示除外した。

```text
AssertionError: source-freeze-t2-flow-v5.json の1267入力と外部worktreeを比較
差分: third_party/alacritty_terminal/Cargo.lock（missing、.git/info/excludeで除外済み）
```

一時的なsmoke選択後、root configを実cmp・SHA・modeで復元。正規の恒久smokeCommandsへ戻ったことを確認した。正式smoke生出力:

```text
smoke: 20261129-native-tui-pane-management
$ cd /workspaces/sodashiitsu-rust-smoke-pane-management && ./scripts/smoke --tui-pane-management
{"completed": ["default"]}
{"completed": ["default", "explicit"]}
{"completed": ["default", "explicit", "close-and-cancel"]}
{"completed": ["default", "explicit", "close-and-cancel", "last"]}
READY initial pane_ack request {'pane_id': '388a9378-40c4-4122-a8ba-06bd01f28102', 'run_id': '821ca1ea-0e22-4137-908c-c6120178f322', 'sequence': '1'}
READY raw PTY fence received GIT_READY_3f6aaebe65784d07addc9baeb5d61f69 baseline bytes 42
{"completed": ["default", "explicit", "close-and-cancel", "last", "app-only"]}
READY initial pane_ack request {'pane_id': 'b9bdb67a-17e0-4577-9b6f-d7dfd7a4ad43', 'run_id': 'eda10c4b-27b0-4a1e-add9-f707f1925ef5', 'sequence': '1'}
READY raw PTY fence received GIT_READY_9e090306a4dd40118d81b46819dd81d6 baseline bytes 42
{"completed": ["default", "explicit", "close-and-cancel", "last", "app-only", "tab-return"]}
READY initial pane_ack request {'pane_id': '23d2755c-7e3b-4513-a36a-462d87cc923f', 'run_id': '37fa0441-e5a1-4d91-a337-4cbdb3fc2728', 'sequence': '1'}
READY raw PTY fence received GIT_READY_09ed3599409043509918fa39a7e7f76b baseline bytes 42
{"completed": ["default", "explicit", "close-and-cancel", "last", "app-only", "tab-return", "workspace-return"]}
READY initial pane_ack request {'pane_id': 'b8d03777-b76f-4dbd-86aa-6ebe2107aebb', 'run_id': '7fdc4d32-da38-45c3-b81a-7ad2bfbb9a2d', 'sequence': '1'}
READY raw PTY fence received GIT_READY_f988b6d6030643dcad2d5bc75433fef3 baseline bytes 42
{"completed": ["default", "explicit", "close-and-cancel", "last", "app-only", "tab-return", "workspace-return", "stale-parent-run"]}
READY initial pane_ack request {'pane_id': '23ca5e55-3093-43fe-b82e-82548058414d', 'run_id': 'daaaaff2-92c1-4657-9caf-33327c25a4d9', 'sequence': '1'}
READY raw PTY fence received GIT_READY_f3a95b7c180149db98e1741bc1ad6c95 baseline bytes 42
{"completed": ["default", "explicit", "close-and-cancel", "last", "app-only", "tab-return", "workspace-return", "stale-parent-run", "stale-parent-focus"]}
{"completed": ["default", "explicit", "close-and-cancel", "last", "app-only", "tab-return", "workspace-return", "stale-parent-run", "stale-parent-focus", "stopped"]}
{"completed": ["default", "explicit", "close-and-cancel", "last", "app-only", "tab-return", "workspace-return", "stale-parent-run", "stale-parent-focus", "stopped", "zoom"]}
{"completed": ["default", "explicit", "close-and-cancel", "last", "app-only", "tab-return", "workspace-return", "stale-parent-run", "stale-parent-focus", "stopped", "zoom", "gates"]}
{"completed": ["default", "explicit", "close-and-cancel", "last", "app-only", "tab-return", "workspace-return", "stale-parent-run", "stale-parent-focus", "stopped", "zoom", "gates", "lost"]}
{"completed": ["default", "explicit", "close-and-cancel", "last", "app-only", "tab-return", "workspace-return", "stale-parent-run", "stale-parent-focus", "stopped", "zoom", "gates", "lost", "delayed-before-send"]}
{"completed": ["default", "explicit", "close-and-cancel", "last", "app-only", "tab-return", "workspace-return", "stale-parent-run", "stale-parent-focus", "stopped", "zoom", "gates", "lost", "delayed-before-send", "fixed-tab"]}
{"completed": ["default", "explicit", "close-and-cancel", "last", "app-only", "tab-return", "workspace-return", "stale-parent-run", "stale-parent-focus", "stopped", "zoom", "gates", "lost", "delayed-before-send", "fixed-tab", "fixed-pane"]}
READY initial pane_ack request {'pane_id': 'fdd15a07-cb1d-4612-9d2c-909e9db87d1e', 'run_id': '60f17b0c-86c7-4095-ac0f-80522e19b45f', 'sequence': '1'}
READY raw PTY fence received GIT_READY_5c298b8061c945aba944e37d11516410 baseline bytes 42
{"completed": ["default", "explicit", "close-and-cancel", "last", "app-only", "tab-return", "workspace-return", "stale-parent-run", "stale-parent-focus", "stopped", "zoom", "gates", "lost", "delayed-before-send", "fixed-tab", "fixed-pane", "remote"]}
smoke: pass (exit 0)

```

### test工程での利用フロー補強

停止全paneでの日本語改名→消去→終了を、毎回同じ停止run/PIDなし・保存値・完成VTで確認した。close-and-cancelは日本語名の確定後に編集取消/close取消で名前を保持し、名前付きの確認から閉じ、兄弟の同runへfresh入力を送る一続きの操作にした。v7の両caseは成功。新しいシナリオへ分割して件数を増やさず、187 uniqueのまま。変更はtest scriptのみで製品バイナリは同一。

進捗台帳の前回比較初回はnoteも基準定義に含むため失敗した。基準を更新せず元noteを復元し、検証リンクだけを追加、実装済み範囲と残範囲は親台帳と生成領域外の注記へ記録した。

```text
error: definition changed without a baseline version change
```

## 補強した2経路の正式起動確認 v3

同じ固定候補、更新コミット8c0e0694の外部worktreeで追加2経路のみ実行。root configを実cmp/SHA/modeで元へ復元し、無変更の残り15caseはv2の成功を再利用する。187 uniqueのまま。生出力:

```text
smoke: 20261129-native-tui-pane-management
$ cd /workspaces/sodashiitsu-rust-smoke-pane-management && SODA_TEST_TUI_PANE_MANAGEMENT_CASE=close-and-cancel SODA_TEST_TUI_PANE_MANAGEMENT_LOGDIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/formal-smoke-v3/tty-close-and-cancel ./scripts/smoke --tui-pane-management
{"completed": ["close-and-cancel"]}
$ cd /workspaces/sodashiitsu-rust-smoke-pane-management && SODA_TEST_TUI_PANE_MANAGEMENT_CASE=stopped SODA_TEST_TUI_PANE_MANAGEMENT_LOGDIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/pane-management-primary/formal-smoke-v3/tty-stopped ./scripts/smoke --tui-pane-management
{"completed": ["stopped"]}
smoke: pass (exit 0, 2 本)

```

## 受け入れ基準ごとの判定

| 基準 | 判定と証拠 |
|---|---|
| AC1 | pass: default/explicitで局所選択と保存focusを区別し、日本語名・消去を各再起動後に確認。元UUID/runと兄弟名は保持。 |
| AC2 | pass: 名前付きpaneの確認終了、対象PID回収、兄弟PID/run保持とfresh PTY入力。 |
| AC3 | pass: 全停止時の日本語改名/消去/終了とsame stopped run・PIDなし、zoom解除、親cascade、残存ゼロ自然終了とtermios復元。 |
| AC4 | pass: actorのdigest/layout/global focus/run競合、stale Return、確認後focus競合と安全終了。survivor run hashの実負対照。 |
| AC5 | pass: T1実保存保留/caller切断後の一回の完了、実TTYの適用済みlost200と受付前保留、再送なしと同run照合。D17の層別範囲。 |
| AC6 | pass: fixed tab/paneと実SSHでnotice、管理要求ゼロ、same-read通常入力保持。既存41case。 |
| AC-I1 | pass: 実TTYの改名/終了画面の名・短UUID・cursor/footer、Escape/Ctrl+Cとdraft破棄。 |
| AC-I2 | pass: 改名Enter、physical単独y、Enter/paste/mouse/複合不確定とn/Escape/Ctrl+C。physical guardの実負対照。 |
| AC-I3 | pass: 選択済みsecondの日本語改名から取消・確認終了・兄弟freshまでclose-and-cancelで一続きに実行。 |
| AC-I4 | pass: before/after actor verify、元run/Return、実描画ACK後の最終verifyとgate、自然/安全終了。app-onlyでも資源を作り直さない。 |
| AC-I5 | pass: 同read ghost、split paste、ACK前ConfirmationGateとACK後finalverify ResponseGate中の入力不達、fresh再開。実Viewer gate除去で失敗。 |

機械的coverage: 11/11、task3、no_ac/none/gapsすべて0。関連187成功・0失敗・0ignored。fresh final R1指摘0件で受入。
