# 検証結果

## T1 · 長時間待機した入力欄

追加した実VTの試験を、画面判定の修正を入れる前に実行した。

```text
failures:

---- detect::tests::claude_composer_without_agent_navigation_requires_its_exact_footer_and_empty_input stdout ----

thread 'detect::tests::claude_composer_without_agent_navigation_requires_its_exact_footer_and_empty_input' (3370746) panicked at crates/agent-observation/src/detect/tests.rs:327:5:
assertion `left == right` failed
  left: None
 right: ScreenIdle
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    detect::tests::claude_composer_without_agent_navigation_requires_its_exact_footer_and_empty_input

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 37 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-agent-observation --lib`
```

観測クレートの実行後は38件成功。

## T2 · 送信直前の物理境界

画面世代の比較を無効にした負対照では、変更後に旧い本文がカーネルへ届いた。

```text
failures:

---- linux::tests::split_prompt_keeps_queue_order_and_rechecks_permission_before_enter stdout ----

thread 'linux::tests::split_prompt_keeps_queue_order_and_rechecks_permission_before_enter' (3389094) panicked at crates/pty/src/linux/mod.rs:519:9:
assertion `left == right` failed
  left: Written(18)
 right: Unwritten
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    linux::tests::split_prompt_keeps_queue_order_and_rechecks_permission_before_enter

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 36 filtered out; finished in 0.12s

error: test failed, to rerun pass `-p sodashitsu-pty --lib`
```

実行ファイルの照合を無効にした負対照では、同じPIDと前面の別実行にカーネルが本文を渡した。

```text
failures:

---- linux::observation::tests::same_pid_exec_changes_agent_identity_but_keeps_the_owned_root_pin stdout ----

thread 'linux::observation::tests::same_pid_exec_changes_agent_identity_but_keeps_the_owned_root_pin' (3395264) panicked at crates/pty/src/linux/observation/tests.rs:197:5:
assertion `left == right` failed
  left: Written(10)
 right: Unwritten
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    linux::observation::tests::same_pid_exec_changes_agent_identity_but_keeps_the_owned_root_pin

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 36 filtered out; finished in 0.06s

error: test failed, to rerun pass `-p sodashitsu-pty --lib`
```

前面グループ番号が変わらないまま、観測したプロセスが同じ実行ファイルでグループを離れた。プロセス自身の所属確認を無効にした負対照。

```text
failures:

---- linux::observation::tests::unchanged_foreground_rejects_a_live_actor_that_left_its_group stdout ----

thread 'linux::observation::tests::unchanged_foreground_rejects_a_live_actor_that_left_its_group' (3429087) panicked at crates/pty/src/linux/observation/tests.rs:266:5:
assertion `left == right` failed
  left: Written(11)
 right: Unwritten
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    linux::observation::tests::unchanged_foreground_rejects_a_live_actor_that_left_its_group

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 37 filtered out; finished in 0.07s

error: test failed, to rerun pass `-p sodashitsu-pty --lib`
```

実PTYの通常受付経路で、保持認可を検査だけに戻した負対照。端末の所有者が実書き込みに進む前に、回線を停止できた。

```text
failures:

---- runtime::machines::scope::tests::machine_launch::actual_link_revocation_is_ordered_with_the_pty_body_and_blocks_enter stdout ----

thread 'runtime::machines::scope::tests::machine_launch::actual_link_revocation_is_ordered_with_the_pty_body_and_blocks_enter' (3437732) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch.rs:1345:5:
link stop completed before the protected syscall
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::machines::scope::tests::machine_launch::actual_link_revocation_is_ordered_with_the_pty_body_and_blocks_enter

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 874 filtered out; finished in 0.07s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

通常経路で物理枠を二枠使用している間、保持観測は退けられた。通常の処理を終えた後は、保持観測の最終利用時刻と期限が同一だった。公式候補が無い状態と消費済み候補の状態では物理観測回数が増えないことも、実追加入力の試験で確認した。通常観測が同じ担当UUIDを報告し直しても、入力用の実行ファイルの参照は元の期限で開放された。対象のRust合計は3クレートの142件と、その後に追加した参照期限の1件、実操作・観測サーバーの55件。

## T3 · Claude CodeとOpenSSHの隔離スモーク

初回応答の表示後、公式通知を実行ごとに観測して17秒以上経過してからBに依頼を登録した。Aに保存した本文と指示ID、Bの確定と同じ入力が実モデルに一度だけ届くこと、同じ元ファイルで受付し直しても4秒間新たに送られないことを確認した。専用HOMEとループバックモデルを使用した。

```jsonl
{"engine": "claude", "sdk": "rust", "actual_initial_model_input": true}
{"engine": "claude", "sdk": "node", "actual_initial_model_input": true}
{"sdk": "rust", "official_idle_wait_seconds": 17.085}
{"sdk": "node", "official_idle_wait_seconds": 17.307}
{"engine": "claude", "sdk": "rust", "actual_followup_model_input": true}
{"engine": "claude", "sdk": "node", "actual_followup_model_input": true}
```

同じ入口を旧リリースの `9bffa30` で実行した負対照。初回応答と公式の待機通知は届き、固定Bの指示は両SDKともqueuedのままモデルの追加入力が届かなかった。

```text
{"engine": "claude", "sdk": "rust", "actual_initial_model_input": true}
{"engine": "claude", "sdk": "node", "actual_initial_model_input": true}
{"sdk": "rust", "official_idle_wait_seconds": 17.216}
{"sdk": "node", "official_idle_wait_seconds": 17.329}
{"sdk": "rust", "followup_state": {"instruction_id": "42e70846-4ec4-426a-aadd-ca14f33cf986", "request_id": "604263bd-f53f-4211-b6ac-a4078c8bd168", "state": "queued", "task_file": "actual-followup-rust.md"}, "hook_events": ["SessionStart", "UserPromptSubmit", "Notification"]}
{"sdk": "node", "followup_state": {"instruction_id": "d86f016c-4501-4250-b09c-9969e0707487", "request_id": "069341f8-098a-4620-b17a-39e0d83ce1a4", "state": "queued", "task_file": "actual-followup-node.md"}, "hook_events": ["SessionStart", "UserPromptSubmit", "Notification"]}
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_operator_real_input.py", line 394, in <module>
    run(args[0], args[1], args[2:], screen_only=screen_only, deferred=deferred)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_operator_real_input.py", line 378, in run
    run_fixture(partial(check, engine, hits, screen_only=screen_only, deferred=deferred),
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_operator_project_exec_a.py", line 443, in run_fixture
    exercise_cases(aurl, atoken, astate, peer, workspace, rows, cwd)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_machine_operator_real_input.py", line 278, in check
    pane, model_input = hits.get(timeout=12 if deferred else 79)
                        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/usr/lib/python3.12/queue.py", line 179, in get
    raise Empty
_queue.Empty
```

## 全タスクの点検後の再検証

実PTYのペインで同じパスを別inodeに置き換え、同じPIDと前面グループで実行し直した。デバイス番号とinodeの照合を外すと、旧担当への本文とEnterがカーネルに届いた。

```text
failures:

---- linux::observation::tests::unchanged_executable_path_does_not_authorize_a_new_inode stdout ----

thread 'linux::observation::tests::unchanged_executable_path_does_not_authorize_a_new_inode' (3455319) panicked at crates/pty/src/linux/observation/tests.rs:265:5:
assertion `left == right` failed
  left: Written(10)
 right: Unwritten
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    linux::observation::tests::unchanged_executable_path_does_not_authorize_a_new_inode

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.03s

error: test failed, to rerun pass `-p sodashitsu-pty --lib`
```

本文の書き込み前とEnter前にそれぞれ物理照合を行い、100msを過ぎた照合を使わない。本文のあと二度目の照合に失敗すると実端末の受信が本文だけで終わる。プロトコル、担当観測、PTYの実行は合計144件成功した。

肯定結果が返る照合を意図的に120ms以上停止した。開始時刻を使う修正を戻すと本文とEnterが届いた。

```text
failures:

---- runtime::agents::tests::slow_positive_image_check_does_not_reach_the_pty stdout ----

thread 'runtime::agents::tests::slow_positive_image_check_does_not_reach_the_pty' (3467294) panicked at crates/server/src/runtime/agents/tests.rs:527:5:
assertion `left == right` failed
  left: Written(9)
 right: Unwritten
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::agents::tests::slow_positive_image_check_does_not_reach_the_pty

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 875 filtered out; finished in 0.15s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## 最終レビュー R1 の修正

両方の物理枠が通常の観測で埋まった間、短い期限の照合は送れないまま終わる。期限が残る照合は待機し、物理枠が解放されてから同じ実行ファイルを確認できた。即座に拒否する修正前の動作では次のように失敗した。

```text
failures:

---- runtime::agents::tests::held_observation_uses_the_same_physical_slots_without_renewing_login stdout ----

thread 'runtime::agents::tests::held_observation_uses_the_same_physical_slots_without_renewing_login' (3483905) panicked at crates/server/src/runtime/agents/tests.rs:478:5:
temporary observation pressure ended a valid check
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::agents::tests::held_observation_uses_the_same_physical_slots_without_renewing_login

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 875 filtered out; finished in 0.06s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## 受け入れ

`8025e4c` の独立worktreeで、長時間待機、従来の実入力、実画面観測の三系統が `aidev smoke` で成功。起動用Rustの操作・観測試験56件と、プロトコル・PTY・観測の144件を確認した。`a5b25bf` の独立worktreeでは変更した長時間待機を再実行し、両SDKで公式通知から17秒以上経過した同じ会話に一回ずつ届いた。観測枠の競合試験も成功した。
