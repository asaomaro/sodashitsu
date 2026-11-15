# 検証記録

## T1
native_width3/response_role5の8試験成功。ASCII/currentemoji/結合/全角/両buffer/history/分割/resize/checkpoint/RIS/OwnerReplica/finite予算を確認、Cell16byteもassert。旧133case/width oracleは実行せず、新規手製入力で検査。workspace allfeature/alltarget compiler成功。

Python probe validator/collector/cleanup/失敗証跡/統計13試験成功（t1-probe-tests-restored.txt）。初回のreference handshaketest fixtureにimplementationとprofile設定の取り残しがあり2件失敗、fixture修正だけで成功。clippy初回はConfig.width削除で不要になったlib試験のdefault指定1件、削除後成功（t1-clippy-restored.txt）。fmt/Node構文/release terminalと実probe empty/history/rich（native2引数/schema2/widthSource）、旧幅argv拒否も成功。

製品仕様として旧幅選択を削除する変更であり、既存不具合修正ではないためfix-only負対照は追加しない。raw失敗出力は保持。

## 失敗の証跡
```text
test_changed_width_addon_is_rejected_before_launch_or_result_creation (test_terminal_engine_memory.RunnerTests.test_changed_width_addon_is_rejected_before_launch_or_result_creation) ... ok
test_closed_child_stdin_cannot_erase_ready_and_collector_evidence (test_terminal_engine_memory.RunnerTests.test_closed_child_stdin_cannot_erase_ready_and_collector_evidence) ... ok
test_failed_collector_fragment_is_retained_and_never_summarized (test_terminal_engine_memory.RunnerTests.test_failed_collector_fragment_is_retained_and_never_summarized) ... ok
test_gc_phases_and_repetition_medians_are_kept_separate (test_terminal_engine_memory.RunnerTests.test_gc_phases_and_repetition_medians_are_kept_separate) ... ok
test_native_ready_rejects_old_handshake_and_width_selection (test_terminal_engine_memory.RunnerTests.test_native_ready_rejects_old_handshake_and_width_selection) ... ERROR
test_observation_types_and_real_history_cannot_be_faked (test_terminal_engine_memory.RunnerTests.test_observation_types_and_real_history_cannot_be_faked) ... ok
test_paired_stats_keep_artifact_roles_and_repetitions_distinct (test_terminal_engine_memory.RunnerTests.test_paired_stats_keep_artifact_roles_and_repetitions_distinct) ... ok
test_partial_stdout_timeout_and_eof_are_collected_and_reaped (test_terminal_engine_memory.RunnerTests.test_partial_stdout_timeout_and_eof_are_collected_and_reaped) ... ok
test_pinned_imports_keep_measured_artifacts_when_package_links_change (test_terminal_engine_memory.RunnerTests.test_pinned_imports_keep_measured_artifacts_when_package_links_change) ... ok
test_previous_output_is_never_replaced (test_terminal_engine_memory.RunnerTests.test_previous_output_is_never_replaced) ... ok
test_ready_cost_records_are_process_counters_not_idle_sample_cpu (test_terminal_engine_memory.RunnerTests.test_ready_cost_records_are_process_counters_not_idle_sample_cpu) ... ok
test_rich_ready_requires_actual_combining_text_and_encoded_input_bytes (test_terminal_engine_memory.RunnerTests.test_rich_ready_requires_actual_combining_text_and_encoded_input_bytes) ... ok
test_unsuccessful_exit_and_bad_gc_acknowledgment_are_failures (test_terminal_engine_memory.RunnerTests.test_unsuccessful_exit_and_bad_gc_acknowledgment_are_failures) ... FAIL

======================================================================
ERROR: test_native_ready_rejects_old_handshake_and_width_selection (test_terminal_engine_memory.RunnerTests.test_native_ready_rejects_old_handshake_and_width_selection)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/tools/perf/test_terminal_engine_memory.py", line 47, in test_native_ready_rejects_old_handshake_and_width_selection
    p.validate_ready(reference, 'reference', 1, 11, 'empty')
  File "/workspaces/sodashiitsu-rust/tools/perf/terminal_engine_memory.py", line 81, in validate_ready
    raise ProtocolError('child observation differs: ' + key)
terminal_engine_memory.ProtocolError: child observation differs: implementation

======================================================================
FAIL: test_unsuccessful_exit_and_bad_gc_acknowledgment_are_failures (test_terminal_engine_memory.RunnerTests.test_unsuccessful_exit_and_bad_gc_acknowledgment_are_failures)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/tools/perf/test_terminal_engine_memory.py", line 133, in test_unsuccessful_exit_and_bad_gc_acknowledgment_are_failures
    self.assertIn('acknowledgment', wrong_gc['failure'])
AssertionError: 'acknowledgment' not found in 'child observation differs: profile'

----------------------------------------------------------------------
Ran 13 tests in 0.491s

FAILED (failures=1, errors=1)
```

```text
    Checking alacritty_terminal v0.26.0 (/workspaces/sodashiitsu-rust/third_party/alacritty_terminal)
    Checking sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
error: struct update has no effect, all the fields in the struct have already been specified
   --> crates/terminal/src/lib.rs:480:15
    |
480 |             ..Config::default()
    |               ^^^^^^^^^^^^^^^^^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#needless_update
    = note: `-D clippy::needless-update` implied by `-D warnings`
    = help: to override `-D warnings` add `#[allow(clippy::needless_update)]`

error: could not compile `sodashitsu-terminal` (lib test) due to 1 previous error
warning: build failed, waiting for other jobs to finish...
```

## 未検証の穴
残るxterm state/query/parser/metadata quirksと旧alias/他oracle/tools全体は親T3の次leafで撤去。本leafの8+13試験・native起動だけでそれらの完了や製品live/他OS/正式性能合格を主張しない。旧oracle一致は受入に使わない。

## T2
root current幅API/table/hook不存在とprobe/Cell/役割/残存範囲を監査（t2-root-audit.txt）。既存正常lib3件をexact指定で実行し、応答count/byte/Replica native Event抑制/admission不変を確認、旧metadata oracle等は実行しない。current資料と14smoke入口を同期、cross R1ゼロ。

## 起動確認（smoke）
committedd9a3b22の外部detached worktreeでnative14入口成功。config完全bytes/SHA復元（external-smoke-env.json）。

```text
smoke: 20261115-native-terminal-width
$ cd /tmp/soda-native-width-external-hbw5enxk/worktree && ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
$ cd /tmp/soda-native-width-external-hbw5enxk/worktree && ./scripts/smoke --session
native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)
$ cd /tmp/soda-native-width-external-hbw5enxk/worktree && ./scripts/smoke --frames
native frame smoke: pass (file/hex, raw bytes, UUID/Unicode/BOM/errors; 15 invocations)
$ cd /tmp/soda-native-width-external-hbw5enxk/worktree && ./scripts/smoke --lines
native line smoke: pass (CRLF/BOM/invalid/partial/overflow/recovery; 7 invocations)
$ cd /tmp/soda-native-width-external-hbw5enxk/worktree && ./scripts/smoke --streams
native streams smoke: pass (UTF8/CRLF/BOM/chunk/overflow/recovery/logs/sanitize/EOF)
$ cd /tmp/soda-native-width-external-hbw5enxk/worktree && ./scripts/smoke --json
native JSON smoke: pass (standard Value/UTF8/integer/f64/roundtrip/duplicate/node/output limits)
$ cd /tmp/soda-native-width-external-hbw5enxk/worktree && ./scripts/smoke --rpc
native RPC smoke: pass (owned values/integer/Unicode/reply/notification/queue/limits/reset/stop)
$ cd /tmp/soda-native-width-external-hbw5enxk/worktree && ./scripts/smoke --state
native extension state smoke: pass (current schema/keys/roundtrip/enable/retention/strict reject)
$ cd /tmp/soda-native-width-external-hbw5enxk/worktree && ./scripts/smoke --registration
native registration smoke: pass (Node/native argv/main-view/views/permissions/defaults/roundtrip/strict reject)
$ cd /tmp/soda-native-width-external-hbw5enxk/worktree && ./scripts/smoke --trust
native trust smoke: pass (fingerprint/scope/key/approve/deny/previous/roundtrip/revoke/current schema)
$ cd /tmp/soda-native-width-external-hbw5enxk/worktree && ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
$ cd /tmp/soda-native-width-external-hbw5enxk/worktree && ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
$ cd /tmp/soda-native-width-external-hbw5enxk/worktree && ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-native-width-external-hbw5enxk/worktree && ./scripts/smoke --terminal
native terminal smoke: Unicode width/combining/wide, buffers/history, resize/checkpoint/reset, owner/replica replies; finite session only
smoke: pass (exit 0, 14 本)
```

## 受け入れ基準ごとの判定
- AC1: pass — 幅profile/table/hook物理削除と全consumer更新、root audit/compiler。
- AC2: pass — native8+正常lib3/Python13、Cell16bytes/OwnerReplica/finite予算、static。残るquirk範囲明記。
- AC3: pass — release端末/実probe3scenario・旧argv拒否、外部14smoke/taskcheck/cross。fresh finalへ進む。
