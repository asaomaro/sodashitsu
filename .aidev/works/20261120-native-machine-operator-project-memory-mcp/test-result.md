# 検証 — 固定Bの作業メモ

## T1 — メモの共用保存とストレージのロック

独立した二つの物理workerで同じ元ペインへ保存した。最初の処理を最終認可後に停止し、呼出側を切断してから旧版の保存を試した。続いて実配置後の読戻しを停止し、配置で更新された版でも試した。どちらも先行の物理I/Oが終わるまで保存できなかった。決着を `TargetEffect::Replaced`、Bの本文とSHA-256、旧版を使った更新の拒否、最新の版による更新で確認した。

ステージがリンクの場合でも、本文が同じ保存は既存版を返す。版の指定が間違った新規作成は競合を返す。物理配置が必要な書き込みは拒否し、リンク先の内容が変わらないことを確認した。

作成直後とマーカー書込み前のロック取得の取消しで、その後の同じ名前を直ちに取得できた。掃除の途中に別の処理が同じ実体のflockを所有している場合、その名前を残した。

## 負対照

以下は、ロックを取得しないメモ処理、取得途中の旧掃除経路、配置直後の早期解放と非更新時のステージアクセス、掃除前のflockを外した順に確認した生出力。各差分を復元して `cmp` で一致を確認した。

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 56.32s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/0b27f09972bd8ab8/out/sodashitsu_server-0b27f09972bd8ab8)

running 1 test
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_file_lease_orders_independent_owners_before_version_check ... FAILED

failures:

---- runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_file_lease_orders_independent_owners_before_version_check stdout ----

thread 'runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_file_lease_orders_independent_owners_before_version_check' (2651924) panicked at crates/server/src/runtime/panes/tests/../../work_binding/memory/tests.rs:550:5:
the competing operation completed while the first owner held its lease
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_file_lease_orders_independent_owners_before_version_check

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 862 filtered out; finished in 0.04s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

```text
   Compiling sodashitsu-persist v0.1.0 (/workspaces/sodashiitsu-rust/crates/persist)
warning: function `remove_if_owned` is never used
   --> crates/persist/src/lock.rs:320:8
    |
320 |     fn remove_if_owned(parent: &ParentDir<'_>, name: &Path, owned: Identity) -> Result<()> {
    |        ^^^^^^^^^^^^^^^
    |
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-persist` (lib test) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.79s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-persist/7d1fbfffcca9bad0/out/sodashitsu_persist-7d1fbfffcca9bad0)

running 2 tests
test lock::linux::tests::cancellation_after_create_removes_the_unclaimed_lock ... FAILED
test lock::linux::tests::cancellation_before_marker_removes_the_uninitialized_lock ... FAILED

failures:

---- lock::linux::tests::cancellation_after_create_removes_the_unclaimed_lock stdout ----

thread 'lock::linux::tests::cancellation_after_create_removes_the_unclaimed_lock' (2679055) panicked at crates/persist/src/lock.rs:378:13:
unfinished acquisition left a lock
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- lock::linux::tests::cancellation_before_marker_removes_the_uninitialized_lock stdout ----

thread 'lock::linux::tests::cancellation_before_marker_removes_the_uninitialized_lock' (2679056) panicked at crates/persist/src/lock.rs:378:13:
unfinished acquisition left a lock


failures:
    lock::linux::tests::cancellation_after_create_removes_the_unclaimed_lock
    lock::linux::tests::cancellation_before_marker_removes_the_uninitialized_lock

test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 33 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-persist --lib`
```

```text
   Compiling sodashitsu-persist v0.1.0 (/workspaces/sodashiitsu-rust/crates/persist)
   Compiling sodashitsu-workspace-files v0.1.0 (/workspaces/sodashiitsu-rust/crates/workspace-files)
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
   Compiling sodashitsu-agent-usage v0.1.0 (/workspaces/sodashiitsu-rust/crates/agent-usage)
   Compiling sodashitsu-work-inspection v0.1.0 (/workspaces/sodashiitsu-rust/crates/work-inspection)
   Compiling sodashitsu-tasks v0.1.0 (/workspaces/sodashiitsu-rust/crates/tasks)
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1m 01s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/0b27f09972bd8ab8/out/sodashitsu_server-0b27f09972bd8ab8)

running 13 tests
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_does_not_prepare_in_a_symlinked_stage_and_keeps_reads_available ... FAILED
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_rechecks_directory_and_allows_pty_while_write_waits ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::local_work_memory_requires_current_parent_revision_and_physical_project ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_reads_without_creation_and_competes_by_content_version ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_recovers_when_preparation_has_abandoned_owned_shape ... ok
test runtime::panes::hub::topology::tests::reports::memory_http::actual_http_work_memory_revoked_after_rename_reveals_no_effect_until_new_login ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_rechecks_count_with_owned_preparation_present ... ok
test runtime::panes::hub::topology::tests::reports::memory_http::actual_http_work_memory_binds_body_slots_before_read_and_recovers_on_disconnect ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_has_count_size_mode_and_link_boundaries ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_and_binding_clear_share_the_writer_and_cancel_unpublished_data ... ok
test runtime::panes::hub::topology::tests::reports::memory_http::actual_http_work_memory_checks_authority_and_round_trips_maximum_escaping ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_file_lease_orders_independent_owners_before_version_check ... FAILED
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_after_deadline_reports_unknown_and_preserves_actual_bytes ... ok

failures:

---- runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_does_not_prepare_in_a_symlinked_stage_and_keeps_reads_available stdout ----

thread 'runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_does_not_prepare_in_a_symlinked_stage_and_keeps_reads_available' (2682000) panicked at crates/server/src/runtime/panes/tests/../../work_binding/memory/tests.rs:474:34:
called `Result::unwrap()` on an `Err` value: Unsupported
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_file_lease_orders_independent_owners_before_version_check stdout ----

thread 'runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_file_lease_orders_independent_owners_before_version_check' (2682001) panicked at crates/server/src/runtime/panes/tests/../../work_binding/memory/tests.rs:614:5:
the competitor used the new version before the first owner's physical readback


failures:
    runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_does_not_prepare_in_a_symlinked_stage_and_keeps_reads_available
    runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_file_lease_orders_independent_owners_before_version_check

test result: FAILED. 11 passed; 2 failed; 0 ignored; 0 measured; 850 filtered out; finished in 5.45s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

```text
   Compiling sodashitsu-persist v0.1.0 (/workspaces/sodashiitsu-rust/crates/persist)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.72s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-persist/7d1fbfffcca9bad0/out/sodashitsu_persist-7d1fbfffcca9bad0)

running 1 test
test lock::linux::tests::cancellation_leaves_the_name_while_another_collector_has_the_flock ... FAILED

failures:

---- lock::linux::tests::cancellation_leaves_the_name_while_another_collector_has_the_flock stdout ----

thread 'lock::linux::tests::cancellation_leaves_the_name_while_another_collector_has_the_flock' (2709478) panicked at crates/persist/src/lock.rs:457:13:
cancellation unlinked a lock held by another collector
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    lock::linux::tests::cancellation_leaves_the_name_while_another_collector_has_the_flock

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 35 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-persist --lib`
```

## T1 の復元後の結果

`cargo test --offline --locked -p sodashitsu-persist --features io --lib lock::linux::tests::` は4件、同crateの `--test locks` は9件、`cargo test --offline --locked -p sodashitsu-server --lib work_memory` は13件すべて成功。フォーマットと差分検査も成功。
