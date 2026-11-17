# 検証記録

## T1 current値
13 unique passed、clippy全targets -D warningsとworkspace fmt check PASS。pure parseは許可を証明しない。負対照は一保護のみを変更して毎回actual Rust rebuild、対象testのFAILEDを確認。各回finally source exact bytes／SHA2d13a84f7b5fe0302456ecd243dabce39ccc3ed05deb8dad409baea42de085a0へ復元、正の13testを再PASS。

### T1負対照 decimal
```text

running 1 test
test filesystem_unsigned_integers_require_canonical_exact_decimal_strings ... FAILED

failures:

---- filesystem_unsigned_integers_require_canonical_exact_decimal_strings stdout ----

thread 'filesystem_unsigned_integers_require_canonical_exact_decimal_strings' (749476) panicked at crates/artifacts/tests/values.rs:76:39:
called `Result::unwrap_err()` on an `Ok` value: Open { pane_id: Id(11111111-1111-4111-8111-111111111111), instance_id: Id(11111111-1111-4111-8111-111111111111), kind: Html, .. }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    filesystem_unsigned_integers_require_canonical_exact_decimal_strings

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 12 filtered out; finished in 0.00s

   Compiling sodashitsu-artifacts v0.1.0 (/workspaces/sodashiitsu-rust/crates/artifacts)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.53s
     Running tests/values.rs (target/debug/build/sodashitsu-artifacts/4e86ffddacda88ee/out/values-4e86ffddacda88ee)
error: test failed, to rerun pass `-p sodashitsu-artifacts --test values`
```

### T1負対照 traversal
```text

running 1 test
test relative_paths_reject_normalization_traversal_and_platform_prefixes ... FAILED

failures:

---- relative_paths_reject_normalization_traversal_and_platform_prefixes stdout ----

thread 'relative_paths_reject_normalization_traversal_and_platform_prefixes' (749706) panicked at crates/artifacts/tests/values.rs:168:46:
called `Result::unwrap_err()` on an `Ok` value: RelativePath { bytes: 3, .. }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    relative_paths_reject_normalization_traversal_and_platform_prefixes

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 12 filtered out; finished in 0.00s

   Compiling sodashitsu-artifacts v0.1.0 (/workspaces/sodashiitsu-rust/crates/artifacts)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.44s
     Running tests/values.rs (target/debug/build/sodashitsu-artifacts/4e86ffddacda88ee/out/values-4e86ffddacda88ee)
error: test failed, to rerun pass `-p sodashitsu-artifacts --test values`
```

### T1負対照 size
```text

running 1 test
test file_size_budget_is_inclusive_and_independent_from_integer_range ... FAILED

failures:

---- file_size_budget_is_inclusive_and_independent_from_integer_range stdout ----

thread 'file_size_budget_is_inclusive_and_independent_from_integer_range' (749914) panicked at crates/artifacts/tests/values.rs:125:5:
assertion `left == right` failed
  left: Ok(Stamp { size: 1073741825, device: 0, inode: 0, modified_seconds: 0, modified_nanos: 0 })
 right: Err(Limit)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    file_size_budget_is_inclusive_and_independent_from_integer_range

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 12 filtered out; finished in 0.00s

   Compiling sodashitsu-artifacts v0.1.0 (/workspaces/sodashiitsu-rust/crates/artifacts)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.43s
     Running tests/values.rs (target/debug/build/sodashitsu-artifacts/4e86ffddacda88ee/out/values-4e86ffddacda88ee)
error: test failed, to rerun pass `-p sodashitsu-artifacts --test values`
```

## T2 pinned FS／bounded pread
14 file＋13不変更values＝27 unique passed。ctime同値のfixture前提を観測条件へ修正後PASS。FIFO負対照は1秒後の限定writerで回帰時のblocking readを解放し、500ms未満という対象assertのFAILEDに落とす（suiteをhangさせない）。一保護ごとactual Rust rebuild／指定FAILED／finally exact source SHA17ebeb62dfc73f300ace539dcbab9a0f2fb0fec1c39559b79e0f781960062ed0復元、最後の正27を再PASS。

### T2負対照 fifo
```text

running 1 test
test file::linux::tests::refuses_fifo_swapped_immediately_before_open_without_waiting_for_a_writer ... FAILED

failures:

---- file::linux::tests::refuses_fifo_swapped_immediately_before_open_without_waiting_for_a_writer stdout ----

thread 'file::linux::tests::refuses_fifo_swapped_immediately_before_open_without_waiting_for_a_writer' (759354) panicked at crates/artifacts/src/file/linux/tests.rs:193:5:
assertion failed: elapsed < Duration::from_millis(500)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    file::linux::tests::refuses_fifo_swapped_immediately_before_open_without_waiting_for_a_writer

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 13 filtered out; finished in 1.00s

   Compiling sodashitsu-artifacts v0.1.0 (/workspaces/sodashiitsu-rust/crates/artifacts)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.50s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-artifacts/7b04c09a35b618ee/out/sodashitsu_artifacts-7b04c09a35b618ee)
error: test failed, to rerun pass `-p sodashitsu-artifacts --lib`
```

### T2負対照 ctime
```text

running 1 test
test file::linux::tests::ctime_detects_write_even_if_size_and_mtime_are_restored ... FAILED

failures:

---- file::linux::tests::ctime_detects_write_even_if_size_and_mtime_are_restored stdout ----

thread 'file::linux::tests::ctime_detects_write_even_if_size_and_mtime_are_restored' (759559) panicked at crates/artifacts/src/file/linux/tests.rs:155:5:
assertion `left == right` failed
  left: Ok(Stamp { size: 5, device: 2096, inode: 1885249, modified_seconds: 1794884866, modified_nanos: 619567093 })
 right: Err(Changed)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    file::linux::tests::ctime_detects_write_even_if_size_and_mtime_are_restored

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 13 filtered out; finished in 0.00s

   Compiling sodashitsu-artifacts v0.1.0 (/workspaces/sodashiitsu-rust/crates/artifacts)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.41s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-artifacts/7b04c09a35b618ee/out/sodashitsu_artifacts-7b04c09a35b618ee)
error: test failed, to rerun pass `-p sodashitsu-artifacts --lib`
```

### T2負対照 chunk
```text

running 1 test
test file::linux::tests::streams_bounded_chunks_at_independent_offsets_without_shared_seek ... FAILED

failures:

---- file::linux::tests::streams_bounded_chunks_at_independent_offsets_without_shared_seek stdout ----

thread 'file::linux::tests::streams_bounded_chunks_at_independent_offsets_without_shared_seek' (759720) panicked at crates/artifacts/src/file/linux/tests.rs:57:9:
assertion failed: chunk.len() <= limits::CHUNK_BYTES
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    file::linux::tests::streams_bounded_chunks_at_independent_offsets_without_shared_seek

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 13 filtered out; finished in 0.00s

   Compiling sodashitsu-artifacts v0.1.0 (/workspaces/sodashiitsu-rust/crates/artifacts)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.41s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-artifacts/7b04c09a35b618ee/out/sodashitsu_artifacts-7b04c09a35b618ee)
error: test failed, to rerun pass `-p sodashitsu-artifacts --lib`
```

## T3 owned IO
9IO＋14FS＋13values＝36 unique passed、0 failed。caller取消／期限切れでもstarted仕事のpending/activeを減らさず、実完了後に回収する。shutdownのjoin待ち取消後も同じhandleを待ち直せる。private test-only barrierは実spawn_blocking workerを停止し、常にRAII releaseする。実製品認可はまだ未結合。
一保護ずつactual rebuild／指定FAILED／exact source復元。io.rs SHA b213e5ee77fde224920379d582c293fe615c59fd4d6d56b2c914e9bc10883581、limits.rs SHA8065eed04b8d1d56fa48d4dbac505436ce9b64706e6b3c8d361b52f255180463、最後の正36を再PASS。T1〜T3で9有効負対照。

### T3負対照 cancel
```text

running 1 test
test io::tests::dropped_active_caller_cancels_but_keeps_started_work_owned_until_settled ... FAILED

failures:

---- io::tests::dropped_active_caller_cancels_but_keeps_started_work_owned_until_settled stdout ----

thread 'io::tests::dropped_active_caller_cancels_but_keeps_started_work_owned_until_settled' (769749) panicked at crates/artifacts/src/io/tests.rs:166:5:
assertion failed: observed.load(Ordering::Acquire)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    io::tests::dropped_active_caller_cancels_but_keeps_started_work_owned_until_settled

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 22 filtered out; finished in 0.01s

   Compiling sodashitsu-artifacts v0.1.0 (/workspaces/sodashiitsu-rust/crates/artifacts)
warning: field `0` is never read
  --> crates/artifacts/src/io.rs:68:21
   |
68 | struct CancelCaller(Cancellation);
   |        ------------ ^^^^^^^^^^^^
   |        |
   |        field in this struct
   |
   = help: consider removing this field
   = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-artifacts` (lib test) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.92s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-artifacts/566aa9c5576d3b06/out/sodashitsu_artifacts-566aa9c5576d3b06)
error: test failed, to rerun pass `-p sodashitsu-artifacts --lib`
```

### T3負対照 join
```text

running 1 test
test io::tests::shutdown_rejects_queued_and_new_calls_but_waits_for_started_syscalls ... FAILED

failures:

---- io::tests::shutdown_rejects_queued_and_new_calls_but_waits_for_started_syscalls stdout ----

thread 'io::tests::shutdown_rejects_queued_and_new_calls_but_waits_for_started_syscalls' (770010) panicked at crates/artifacts/src/io/tests.rs:217:5:
assertion failed: !shutdown.is_finished()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    io::tests::shutdown_rejects_queued_and_new_calls_but_waits_for_started_syscalls

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 22 filtered out; finished in 0.01s

   Compiling sodashitsu-artifacts v0.1.0 (/workspaces/sodashiitsu-rust/crates/artifacts)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.82s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-artifacts/566aa9c5576d3b06/out/sodashitsu_artifacts-566aa9c5576d3b06)
error: test failed, to rerun pass `-p sodashitsu-artifacts --lib`
```

### T3負対照 queue
```text

running 1 test
test io::tests::active_four_queue_eight_and_busy_does_not_start_an_extra_job ... FAILED

failures:

---- io::tests::active_four_queue_eight_and_busy_does_not_start_an_extra_job stdout ----

thread 'io::tests::active_four_queue_eight_and_busy_does_not_start_an_extra_job' (770277) panicked at crates/artifacts/src/io/tests.rs:70:9:
observable owner condition did not arrive
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    io::tests::active_four_queue_eight_and_busy_does_not_start_an_extra_job

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 22 filtered out; finished in 3.01s

   Compiling sodashitsu-artifacts v0.1.0 (/workspaces/sodashiitsu-rust/crates/artifacts)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.81s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-artifacts/566aa9c5576d3b06/out/sodashitsu_artifacts-566aa9c5576d3b06)
error: test failed, to rerun pass `-p sodashitsu-artifacts --lib`
```
