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

## 正式testの実行範囲
`cargo test -p sodashitsu-artifacts`: FS14＋IO9＋values13＝36 unique passed／0 failed／0 ignored。T3修正後のt3-positive.logを再利用する（同じsuiteを無意味に再実行しない）。`cargo clippy -p sodashitsu-artifacts --all-targets -- -D warnings`と`cargo fmt -- --check`はPASS。負対照9件をpassedへ加算しない。

## 受け入れ基準ごとの判定
- AC1: Core範囲pass — strict current Open／Close／UUID／Token／exact整数のみ。実作者／実run認可は親へ残す。
- AC2: Core範囲pass — 実private FSのtraversal拒否、NOFOLLOW／NONBLOCK、root／親／file置換・外部へのrename・FIFO・old stamp・metadata確認とRAII。
- AC3: Core範囲pass — caller取消／期限／IO owner停止後もstarted workerを所有しjoin、queuedを実行せず、late SelectedFileを回収。Source／global scriptによる失効は親へ残す。
- AC4: Core範囲pass — 実FSの0byte／1GiB sparse／64KiB chunkと独立offset。HTTP GET／HEAD／header／slow readerは後続。
- AC5: Core範囲pass — actual IO4／queue8／busy／5秒deadline／panic fault／shutdown待機取消とjoin保持、診断非漏洩。製品参照128／run8／rate／TTLは後続。
- AC7: Core範囲test pass — 各3taskcheck／cross R1=0、9実build負対照／exact復元。外部committed Core起動とfresh finalは以下へ記録する。

## 失敗の証跡
正式testでは未解決失敗無し。coding中のctime試験はFSの時刻粒度で前提不成立だったため、変更されたctimeを実観測してから保護を試すよう修正。コンパイル中のtest assertが必要としたDebugは秘密値へderiveせずmatches!へ修正した。回帰捕捉のraw出力は上記9負対照節に保持。

## 未検証の穴（skip / 環境不足）
本子はcurrent DTO／実Linux FS／owned IO producerまで。actual Authority／現在Source／UUID main-view binding／global script、参照台帳とexpiry／rate、HTTP GET／HEAD／header／active stream／server lease、実Rust／Node作者とserved Vue／opaque nested入力は02-runtime／03-sdk-browserと親の全結合で閉じる。Coreがfileを開けたことを製品許可の証拠としない。Linux以外／正式資源測定／上位残機能は未受入。ランナーskipは0、未実施の結合をpassへ加算しない。

## 起動確認（committed外部Core smoke）
外部worktree @7b53d18／独立Cargo targetでrelease Core36がGO。actual filesystem／IO workerを起動・停止したscoped producer確認であり、未接続のserver／SDK／browser受入ではない。恒久23configはfinally exact bytes／SHA739fb1a2bdf0997c29eca821604ac09f43b9c4e29bd8d33f3a68357bb4e730cf復元、外部tracked clean（external-env.json）。新しい製品入口はまだ増えていない。03で完成providerの恒久artifact入口を追加する。
```text
smoke: 20261117-native-extension-artifacts/01-core
note: 起動確認は work 全体の性質なので、記録は親 20261117-native-extension-artifacts に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && cargo test --release -p sodashitsu-artifacts
   Compiling tokio v1.54.1
   Compiling sodashitsu-artifacts v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/artifacts)
    Finished `release` profile [optimized] target(s) in 8.21s
     Running unittests src/lib.rs (target/release/build/sodashitsu-artifacts/c9d6bb428e21e96e/out/sodashitsu_artifacts-c9d6bb428e21e96e)

running 23 tests
test file::linux::tests::empty_files_are_regular_and_do_not_underflow_the_last_byte ... ok
test file::linux::tests::exact_maximum_size_can_be_selected_without_reading_the_whole_file ... ok
test file::linux::tests::cancellation_and_deadline_are_checked_before_and_after_selection ... ok
test file::linux::tests::rejects_external_and_internal_symlinks_in_every_relative_component ... ok
test file::linux::tests::rejects_file_or_parent_replacement_after_selection ... ok
test file::linux::tests::rejects_parent_moved_outside_project_during_open ... ok
test file::linux::tests::rejects_project_root_replacement_after_selection ... ok
test file::linux::tests::rejects_selected_directory_and_an_oversized_sparse_file ... ok
test file::linux::tests::ctime_detects_write_even_if_size_and_mtime_are_restored ... ok
test file::linux::tests::selected_debug_and_failures_redact_private_paths ... ok
test file::linux::tests::rejects_stale_stamps_and_same_size_content_changes ... ok
test io::tests::active_four_queue_eight_and_busy_does_not_start_an_extra_job ... ok
test file::linux::tests::streams_bounded_chunks_at_independent_offsets_without_shared_seek ... ok
test io::tests::actual_open_stat_and_independent_reads_use_the_owned_worker ... ok
test file::linux::tests::deep_paths_retain_only_root_and_file_descriptors ... ok
test io::tests::cancelled_shutdown_waiter_does_not_detach_the_manager_or_lose_join ... ok
test io::tests::dropped_active_caller_cancels_but_keeps_started_work_owned_until_settled ... ok
test io::tests::dropped_queued_caller_is_never_executed_and_releases_its_slot ... ok
test io::tests::late_opened_file_is_dropped_when_its_caller_has_gone ... ok
test io::tests::worker_panic_faults_owner_and_joins_other_started_jobs ... ok
test io::tests::shutdown_rejects_queued_and_new_calls_but_waits_for_started_syscalls ... ok
test file::linux::tests::refuses_fifo_swapped_immediately_before_open_without_waiting_for_a_writer ... ok
test io::tests::deadline_returns_to_caller_without_claiming_started_work_has_finished ... ok

test result: ok. 23 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.05s

     Running tests/values.rs (target/release/build/sodashitsu-artifacts/b4c43293e5b1841d/out/values-b4c43293e5b1841d)

running 13 tests
test close_is_strict_and_unknown_token_ownership_is_left_to_the_runtime ... ok
test current_open_has_exact_required_fields_and_no_old_aliases ... ok
test duplicate_decoded_keys_bad_utf8_and_deep_values_are_rejected ... ok
test errors_and_debug_do_not_expose_paths_tokens_or_author_content ... ok
test exact_stamp_roundtrips_large_integers_and_signed_time ... ok
test file_size_budget_is_inclusive_and_independent_from_integer_range ... ok
test filesystem_signed_seconds_and_nanos_have_exact_ranges ... ok
test kind_is_fixed_and_not_a_caller_controlled_mime_header ... ok
test filesystem_unsigned_integers_require_canonical_exact_decimal_strings ... ok
test pane_and_instance_ids_are_canonical_nonnil_full_uuids ... ok
test relative_paths_reject_normalization_traversal_and_platform_prefixes ... ok
test token_is_csprng_256_bits_and_has_strict_url_shape ... ok
test paths_use_utf8_byte_and_literal_component_budgets ... ok

test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests sodashitsu_artifacts

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

smoke: pass (exit 0)
```

Core fresh final R1=CHECK: ok/FINDINGS: 0。子review承認後は02-runtimeへ自動前進。親全体やT7を完了としない。
