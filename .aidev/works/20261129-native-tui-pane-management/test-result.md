# テスト結果: 通常TUIの個別ペイン管理

## 状態

T1をsource-freeze-t1-v1（1264 Rust/buildファイル）で検証し、関連30 uniqueが合格、失敗/ignored0。T1独立taskcheck R1は指摘0件。T1負対照は意図した失敗と復元後の同一正例の再合格まで完了。T2/T3、cross/fresh final、別worktree smokeは未完了。証跡は `.git/aidev-notification-fixtures/pane-management-primary/`。

## 実行したもの

- `cargo fmt -- --check`: pass。

## 失敗の証跡

検証開始時点ではまだ失敗を観測していない。

## 起動確認（smoke）

未実施。

## 未検証の穴

T1の30件は合格。app/view保護は純粋planであり、実際にappを起動した終了E2Eとは扱わない。親workspace消失時の有効/blocked/stale Return、停止・権限失効と切断継続は実private/actor試験で補完済み。T2/T3の実行、別worktree smoke、cross/fresh finalは未実施。停止後Busy等の全物理障害注入まで検証済みとはしない。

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
