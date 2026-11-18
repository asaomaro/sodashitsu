# テスト結果: A側SSH接続

## T1 関連検証
登録情報の実保存/認証/取消/既知rename公開/identity/単一writer/8owner/実drainを検証中。formal受入ではなくT1担当slice。T2以降/committed外部smoke/公開proxy/Vue/親共同受入は未検証。

## T1 guard陰性の証跡
14有効guard。全てactual compile成功→指定試験FAILED→元bytes/SHA復元。最初10件と試験hook修正後4件のSHAはnegative/t1-results.jsonに保持。singlewriterの初回無効陰性は下に別記し成功件数へ含めない。

### private-mode

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::catalog::tests::malformed_unknown_duplicate_oversized_symlink_and_hardlink_catalogs_are_not_repaired' (2216088) panicked at crates/server/src/runtime/machines/catalog/tests.rs:190:5:
assertion failed: Store::load(f.files.clone(), f.clients.clone()).await.is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::catalog::tests::malformed_unknown_duplicate_oversized_symlink_and_hardlink_catalogs_are_not_repaired ... FAILED

failures:

failures:
    runtime::machines::catalog::tests::malformed_unknown_duplicate_oversized_symlink_and_hardlink_catalogs_are_not_repaired

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 478 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### single-link

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.08s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::catalog::tests::malformed_unknown_duplicate_oversized_symlink_and_hardlink_catalogs_are_not_repaired' (2216545) panicked at crates/server/src/runtime/machines/catalog/tests.rs:181:5:
assertion failed: Store::load(f.files.clone(), f.clients.clone()).await.is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::catalog::tests::malformed_unknown_duplicate_oversized_symlink_and_hardlink_catalogs_are_not_repaired ... FAILED

failures:

failures:
    runtime::machines::catalog::tests::malformed_unknown_duplicate_oversized_symlink_and_hardlink_catalogs_are_not_repaired

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 478 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### actual-runtime

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.12s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::catalog::tests::stale_revision_foreign_runtime_and_revoked_actual_caller_never_enter_save' (2217098) panicked at crates/server/src/runtime/machines/catalog/tests.rs:210:5:
assertion failed: matches!(store.save(other.grant.clone(), revision, next(), live()),
    Err(Error::Unauthorized))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::catalog::tests::stale_revision_foreign_runtime_and_revoked_actual_caller_never_enter_save ... FAILED

failures:

failures:
    runtime::machines::catalog::tests::stale_revision_foreign_runtime_and_revoked_actual_caller_never_enter_save

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 478 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### expected-revision

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::catalog::tests::stale_revision_foreign_runtime_and_revoked_actual_caller_never_enter_save' (2217777) panicked at crates/server/src/runtime/machines/catalog/tests.rs:206:5:
assertion failed: matches!(store.save(f.grant.clone(), id(), next(), live()),
    Err(Error::Conflict))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::catalog::tests::stale_revision_foreign_runtime_and_revoked_actual_caller_never_enter_save ... FAILED

failures:

failures:
    runtime::machines::catalog::tests::stale_revision_foreign_runtime_and_revoked_actual_caller_never_enter_save

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 478 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### commit-auth

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.11s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::catalog::tests::logout_after_prepare_rechecks_actual_auth_before_rename' (2218411) panicked at crates/server/src/runtime/machines/catalog/tests.rs:279:5:
assertion `left == right` failed
  left: Replaced
 right: None
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::catalog::tests::logout_after_prepare_rechecks_actual_auth_before_rename ... FAILED

failures:

failures:
    runtime::machines::catalog::tests::logout_after_prepare_rechecks_actual_auth_before_rename

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 478 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### commit-intent

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::catalog::tests::cancellation_after_prepare_checks_actual_intent_again_and_preserves_old_catalog' (2219020) panicked at crates/server/src/runtime/machines/catalog/tests.rs:253:5:
assertion `left == right` failed
  left: Replaced
 right: None
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::catalog::tests::cancellation_after_prepare_checks_actual_intent_again_and_preserves_old_catalog ... FAILED

failures:

failures:
    runtime::machines::catalog::tests::cancellation_after_prepare_checks_actual_intent_again_and_preserves_old_catalog

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 478 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### commit-disk

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::catalog::tests::external_disk_identity_change_after_prepare_is_not_overwritten_and_seals_admission' (2219635) panicked at crates/server/src/runtime/machines/catalog/tests.rs:348:5:
assertion `left == right` failed
  left: Replaced
 right: None
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::catalog::tests::external_disk_identity_change_after_prepare_is_not_overwritten_and_seals_admission ... FAILED

failures:

failures:
    runtime::machines::catalog::tests::external_disk_identity_change_after_prepare_is_not_overwritten_and_seals_admission

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 478 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### irreversible-publication

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::catalog::tests::cancelled_observer_after_known_rename_keeps_owner_and_publishes_despite_logout' (2220228) panicked at crates/server/src/runtime/machines/catalog/tests.rs:319:5:
assertion `left == right` failed
  left: Catalog { version: 1, revision: a13b1d0f-f31a-4969-b71c-ec243353f2fb, machines: [] }
 right: Catalog { version: 1, revision: 26c65389-74e8-46ed-b896-49c24072bacd, machines: [Profile { id: 0339bb71-43b6-4eb1-bcbc-8df1b352c0fd, label: "private", target: Target("fixture"), remote_state_dir: RemoteDirectory("/状態 $ (inert)"), enabled: true }] }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::catalog::tests::cancelled_observer_after_known_rename_keeps_owner_and_publishes_despite_logout ... FAILED

failures:

failures:
    runtime::machines::catalog::tests::cancelled_observer_after_known_rename_keeps_owner_and_publishes_despite_logout

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 478 filtered out; finished in 0.03s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### unsafe-seal

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.11s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::catalog::tests::external_disk_identity_change_after_prepare_is_not_overwritten_and_seals_admission' (2220898) panicked at crates/server/src/runtime/machines/catalog/tests.rs:349:5:
assertion failed: !report.known
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::catalog::tests::external_disk_identity_change_after_prepare_is_not_overwritten_and_seals_admission ... FAILED

failures:

failures:
    runtime::machines::catalog::tests::external_disk_identity_change_after_prepare_is_not_overwritten_and_seals_admission

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 478 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### eight-owners

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::catalog::tests::same_expected_revision_is_serialized_and_eight_actual_owners_bound_queue' (2221439) panicked at crates/server/src/runtime/machines/catalog/tests.rs:380:5:
assertion failed: matches!(store.save(f.grant.clone(), before.revision(), next(), live()),
    Err(Error::Busy))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'tokio-rt-worker' (2221440) panicked at crates/server/src/runtime/machines/catalog.rs:433:59:
called `Result::unwrap()` on an `Err` value: Disconnected
test runtime::machines::catalog::tests::same_expected_revision_is_serialized_and_eight_actual_owners_bound_queue ... FAILED

failures:

failures:
    runtime::machines::catalog::tests::same_expected_revision_is_serialized_and_eight_actual_owners_bound_queue

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 478 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### single-writer

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.11s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::catalog::tests::a_second_accepted_save_cannot_run_while_first_actual_worker_is_paused' (2224523) panicked at crates/server/src/runtime/machines/catalog/tests.rs:416:5:
single writer must own exclusion through real publication
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::catalog::tests::a_second_accepted_save_cannot_run_while_first_actual_worker_is_paused ... FAILED

failures:

failures:
    runtime::machines::catalog::tests::a_second_accepted_save_cannot_run_while_first_actual_worker_is_paused

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 478 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### namespace-authority

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::catalog::tests::actual_namespace_damage_before_commit_faults_clients_and_never_publishes_candidate' (2225127) panicked at crates/server/src/runtime/machines/catalog/tests.rs:466:5:
assertion `left == right` failed
  left: Running
 right: Fault
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::catalog::tests::actual_namespace_damage_before_commit_faults_clients_and_never_publishes_candidate ... FAILED

failures:

failures:
    runtime::machines::catalog::tests::actual_namespace_damage_before_commit_faults_clients_and_never_publishes_candidate

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 478 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### actual-monitor

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::catalog::tests::cancelled_observer_after_known_rename_keeps_owner_and_publishes_despite_logout' (2225801) panicked at crates/server/src/runtime/machines/catalog/tests.rs:311:5:
assertion failed: tokio::time::timeout(Duration::from_millis(20), &mut drain).await.is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'tokio-rt-worker' (2225802) panicked at crates/server/src/runtime/machines/catalog.rs:434:59:
called `Result::unwrap()` on an `Err` value: Disconnected
test runtime::machines::catalog::tests::cancelled_observer_after_known_rename_keeps_owner_and_publishes_despite_logout ... FAILED

failures:

failures:
    runtime::machines::catalog::tests::cancelled_observer_after_known_rename_keeps_owner_and_publishes_despite_logout

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 478 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### unknown-current

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.11s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::catalog::tests::external_disk_identity_change_after_prepare_is_not_overwritten_and_seals_admission' (2226276) panicked at crates/server/src/runtime/machines/catalog/tests.rs:354:5:
assertion failed: matches!(store.current(), Err(Error::OutcomeUnknown))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::catalog::tests::external_disk_identity_change_after_prepare_is_not_overwritten_and_seals_admission ... FAILED

failures:

failures:
    runtime::machines::catalog::tests::external_disk_identity_change_after_prepare_is_not_overwritten_and_seals_admission

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 478 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### 無効陰性（成功件数に含めない）

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test
test runtime::machines::catalog::tests::a_second_accepted_save_cannot_run_while_first_actual_worker_is_paused ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 478 filtered out; finished in 0.04s

```

## 起動確認（smoke）
T8/test工程でcommitted外部targetへ実行する。現時点では未実施。

## 未検証の穴
T2以降のactual SSH/link/manager/操作owner/startup、子cross/fresh final、親二server/SSH/公開proxy/served Vue/CLI共同受入、実第二UID process、他OS、正式性能。

## T1 復元後の通常検証

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 8.23s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 11 tests
test runtime::machines::catalog::tests::cancellation_after_prepare_checks_actual_intent_again_and_preserves_old_catalog ... ok
test runtime::machines::catalog::tests::actual_namespace_damage_before_commit_faults_clients_and_never_publishes_candidate ... ok
test runtime::machines::catalog::tests::known_rename_with_failed_post_read_reports_saved_catalog_but_seals_uncertain_disk ... ok
test runtime::machines::catalog::tests::same_expected_revision_is_serialized_and_eight_actual_owners_bound_queue ... ok
test runtime::machines::catalog::tests::logout_after_prepare_rechecks_actual_auth_before_rename ... ok
test runtime::machines::catalog::tests::external_disk_identity_change_after_prepare_is_not_overwritten_and_seals_admission ... ok
test runtime::machines::catalog::tests::missing_catalog_is_native_empty_and_actual_save_restores_exact_ids_and_private_mode ... ok
test runtime::machines::catalog::tests::malformed_unknown_duplicate_oversized_symlink_and_hardlink_catalogs_are_not_repaired ... ok
test runtime::machines::catalog::tests::stale_revision_foreign_runtime_and_revoked_actual_caller_never_enter_save ... ok
test runtime::machines::catalog::tests::cancelled_observer_after_known_rename_keeps_owner_and_publishes_despite_logout ... ok
test runtime::machines::catalog::tests::a_second_accepted_save_cannot_run_while_first_actual_worker_is_paused ... ok

test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 468 filtered out; finished in 0.07s

```

## T1 R1指摘修正の陰性確認

CreateOnly実EEXISTとcaller/intent実拒否を区別。3追加guardがcompile/named FAILED/exact復元、計17有効。

### create-only-classification

```text
warning: unused variable: `intent_rejected`
   --> crates/server/src/runtime/machines/catalog.rs:369:22
    |
369 |         let (actual, intent_rejected) =
    |                      ^^^^^^^^^^^^^^^ help: if this is intentional, prefix it with an underscore: `_intent_rejected`
    |
    = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib test) generated 1 warning (run `cargo fix --lib -p sodashitsu-server --tests` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::catalog::tests::actual_create_only_collision_after_last_check_seals_instead_of_claiming_old_empty_catalog' (2234324) panicked at crates/server/src/runtime/machines/catalog/tests.rs:493:5:
actual CreateOnly collision must seal catalog admission
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::catalog::tests::actual_create_only_collision_after_last_check_seals_instead_of_claiming_old_empty_catalog ... FAILED

failures:

failures:
    runtime::machines::catalog::tests::actual_create_only_collision_after_last_check_seals_instead_of_claiming_old_empty_catalog

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 479 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### r2-commit-auth

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::catalog::tests::logout_after_prepare_rechecks_actual_auth_before_rename' (2234932) panicked at crates/server/src/runtime/machines/catalog/tests.rs:279:5:
assertion `left == right` failed
  left: Replaced
 right: None
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::catalog::tests::logout_after_prepare_rechecks_actual_auth_before_rename ... FAILED

failures:

failures:
    runtime::machines::catalog::tests::logout_after_prepare_rechecks_actual_auth_before_rename

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 479 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### r2-commit-intent

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.11s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::catalog::tests::cancellation_after_prepare_checks_actual_intent_again_and_preserves_old_catalog' (2235521) panicked at crates/server/src/runtime/machines/catalog/tests.rs:253:5:
assertion `left == right` failed
  left: Replaced
 right: None
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::catalog::tests::cancellation_after_prepare_checks_actual_intent_again_and_preserves_old_catalog ... FAILED

failures:

failures:
    runtime::machines::catalog::tests::cancellation_after_prepare_checks_actual_intent_again_and_preserves_old_catalog

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 479 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T1 R2復元後の通常検証

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 13.17s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 12 tests
test runtime::machines::catalog::tests::cancellation_after_prepare_checks_actual_intent_again_and_preserves_old_catalog ... ok
test runtime::machines::catalog::tests::actual_namespace_damage_before_commit_faults_clients_and_never_publishes_candidate ... ok
test runtime::machines::catalog::tests::actual_create_only_collision_after_last_check_seals_instead_of_claiming_old_empty_catalog ... ok
test runtime::machines::catalog::tests::same_expected_revision_is_serialized_and_eight_actual_owners_bound_queue ... ok
test runtime::machines::catalog::tests::missing_catalog_is_native_empty_and_actual_save_restores_exact_ids_and_private_mode ... ok
test runtime::machines::catalog::tests::known_rename_with_failed_post_read_reports_saved_catalog_but_seals_uncertain_disk ... ok
test runtime::machines::catalog::tests::logout_after_prepare_rechecks_actual_auth_before_rename ... ok
test runtime::machines::catalog::tests::external_disk_identity_change_after_prepare_is_not_overwritten_and_seals_admission ... ok
test runtime::machines::catalog::tests::malformed_unknown_duplicate_oversized_symlink_and_hardlink_catalogs_are_not_repaired ... ok
test runtime::machines::catalog::tests::stale_revision_foreign_runtime_and_revoked_actual_caller_never_enter_save ... ok
test runtime::machines::catalog::tests::cancelled_observer_after_known_rename_keeps_owner_and_publishes_despite_logout ... ok
test runtime::machines::catalog::tests::a_second_accepted_save_cannot_run_while_first_actual_worker_is_paused ... ok

test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 468 filtered out; finished in 0.08s

```

## T2 SSH producerの関連検証（進行中）

private actual OpenSSH/公開鍵/known_hosts/固定exec＋契約peer。7通常試験でnonce/capability/EOF/未知host/stderr超過、actual2handshake/4child予算、取消/observer drop/actualjoin/sequence継続を確認。Bのactual Rust serviceとの共同受入はここで代替しない。9guardは全compile成功・指定FAILED・exact bytes/SHA復元。

### T2 hello-nonce

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::ssh::tests::unproven_hello_nonce_capability_eof_unknown_host_and_stderr_overflow_never_become_connected' (2317353) panicked at crates/server/src/runtime/machines/ssh/tests.rs:187:9:
unproven SSH peer was accepted, exceeded deadline, or changed trust
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::ssh::tests::unproven_hello_nonce_capability_eof_unknown_host_and_stderr_overflow_never_become_connected ... FAILED

failures:

failures:
    runtime::machines::ssh::tests::unproven_hello_nonce_capability_eof_unknown_host_and_stderr_overflow_never_become_connected

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 486 filtered out; finished in 0.58s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T2 host-trust

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.12s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::ssh::tests::unproven_hello_nonce_capability_eof_unknown_host_and_stderr_overflow_never_become_connected' (2317905) panicked at crates/server/src/runtime/machines/ssh/tests.rs:112:9:
private SSH contract fixture failed
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::ssh::tests::unproven_hello_nonce_capability_eof_unknown_host_and_stderr_overflow_never_become_connected ... FAILED

failures:

failures:
    runtime::machines::ssh::tests::unproven_hello_nonce_capability_eof_unknown_host_and_stderr_overflow_never_become_connected

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 486 filtered out; finished in 2.49s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T2 stderr-limit

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.12s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::ssh::tests::unproven_hello_nonce_capability_eof_unknown_host_and_stderr_overflow_never_become_connected' (2318569) panicked at crates/server/src/runtime/machines/ssh/tests.rs:187:9:
unproven SSH peer was accepted, exceeded deadline, or changed trust
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::ssh::tests::unproven_hello_nonce_capability_eof_unknown_host_and_stderr_overflow_never_become_connected ... FAILED

failures:

failures:
    runtime::machines::ssh::tests::unproven_hello_nonce_capability_eof_unknown_host_and_stderr_overflow_never_become_connected

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 486 filtered out; finished in 8.37s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T2 no-handshake-replay

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::ssh::tests::dropping_handshake_observer_keeps_actual_child_and_cannot_replay_partial_handshake' (2325114) panicked at crates/server/src/runtime/machines/ssh/tests.rs:242:5:
cancelled close waiter must retain actual reaper JoinHandle
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::ssh::tests::dropping_handshake_observer_keeps_actual_child_and_cannot_replay_partial_handshake ... FAILED

failures:

failures:
    runtime::machines::ssh::tests::dropping_handshake_observer_keeps_actual_child_and_cannot_replay_partial_handshake

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 486 filtered out; finished in 0.71s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T2 reaper-wait-owner

```text
warning: variable does not need to be mutable
  --> crates/server/src/runtime/machines/ssh/process.rs:91:21
   |
91 |         if let Some(mut task) = self.task.take() {
   |                     ----^^^^
   |                     |
   |                     help: remove this `mut`
   |
   = note: `#[warn(unused_mut)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib test) generated 1 warning (run `cargo fix --lib -p sodashitsu-server --tests` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.14s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::ssh::tests::dropping_handshake_observer_keeps_actual_child_and_cannot_replay_partial_handshake' (2329081) panicked at crates/server/src/runtime/machines/ssh/tests.rs:242:5:
cancelled close waiter must retain actual reaper JoinHandle
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::ssh::tests::dropping_handshake_observer_keeps_actual_child_and_cannot_replay_partial_handshake ... FAILED

failures:

failures:
    runtime::machines::ssh::tests::dropping_handshake_observer_keeps_actual_child_and_cannot_replay_partial_handshake

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 486 filtered out; finished in 0.65s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T2 connect-budget

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.12s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::ssh::tests::real_child_budget_limits_two_unproven_handshakes_and_four_proven_connections' (2333443) panicked at crates/server/src/runtime/machines/ssh/tests.rs:298:5:
assertion failed: connect_limited && active_limited && all_complete
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::ssh::tests::real_child_budget_limits_two_unproven_handshakes_and_four_proven_connections ... FAILED

failures:

failures:
    runtime::machines::ssh::tests::real_child_budget_limits_two_unproven_handshakes_and_four_proven_connections

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 486 filtered out; finished in 3.21s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T2 active-budget

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.11s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::ssh::tests::real_child_budget_limits_two_unproven_handshakes_and_four_proven_connections' (2333972) panicked at crates/server/src/runtime/machines/ssh/tests.rs:298:5:
assertion failed: connect_limited && active_limited && all_complete
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::ssh::tests::real_child_budget_limits_two_unproven_handshakes_and_four_proven_connections ... FAILED

failures:

failures:
    runtime::machines::ssh::tests::real_child_budget_limits_two_unproven_handshakes_and_four_proven_connections

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 486 filtered out; finished in 2.86s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T2 connect-release

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.11s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::ssh::tests::private_real_openssh_auth_fixed_command_fragmented_hello_and_both_sequences_continue' (2336907) panicked at crates/server/src/runtime/machines/ssh/tests.rs:157:5:
assertion `left == right` failed
  left: (1, 1)
 right: (1, 0)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::ssh::tests::private_real_openssh_auth_fixed_command_fragmented_hello_and_both_sequences_continue ... FAILED

failures:

failures:
    runtime::machines::ssh::tests::private_real_openssh_auth_fixed_command_fragmented_hello_and_both_sequences_continue

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 486 filtered out; finished in 0.54s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T2 remote-argv

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.11s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::ssh::tests::profile_path_never_reaches_remote_command_and_ssh_modes_are_explicit' (2338574) panicked at crates/server/src/runtime/machines/ssh/tests.rs:252:5:
assertion `left == right` failed
  left: ["fixture", "soda", "bridge", "/状態 ' $(touch MUST_NOT_RUN)"]
 right: ["--", "fixture", "soda", "bridge"]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::ssh::tests::profile_path_never_reaches_remote_command_and_ssh_modes_are_explicit ... FAILED

failures:

failures:
    runtime::machines::ssh::tests::profile_path_never_reaches_remote_command_and_ssh_modes_are_explicit

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 486 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T2 復元後の関連19試験

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 8.86s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 19 tests
test runtime::machines::ssh::tests::profile_path_never_reaches_remote_command_and_ssh_modes_are_explicit ... ok
test runtime::machines::catalog::tests::actual_create_only_collision_after_last_check_seals_instead_of_claiming_old_empty_catalog ... ok
test runtime::machines::catalog::tests::actual_namespace_damage_before_commit_faults_clients_and_never_publishes_candidate ... ok
test runtime::machines::catalog::tests::cancellation_after_prepare_checks_actual_intent_again_and_preserves_old_catalog ... ok
test runtime::machines::catalog::tests::known_rename_with_failed_post_read_reports_saved_catalog_but_seals_uncertain_disk ... ok
test runtime::machines::catalog::tests::missing_catalog_is_native_empty_and_actual_save_restores_exact_ids_and_private_mode ... ok
test runtime::machines::catalog::tests::same_expected_revision_is_serialized_and_eight_actual_owners_bound_queue ... ok
test runtime::machines::catalog::tests::logout_after_prepare_rechecks_actual_auth_before_rename ... ok
test runtime::machines::catalog::tests::external_disk_identity_change_after_prepare_is_not_overwritten_and_seals_admission ... ok
test runtime::machines::catalog::tests::malformed_unknown_duplicate_oversized_symlink_and_hardlink_catalogs_are_not_repaired ... ok
test runtime::machines::catalog::tests::stale_revision_foreign_runtime_and_revoked_actual_caller_never_enter_save ... ok
test runtime::machines::catalog::tests::cancelled_observer_after_known_rename_keeps_owner_and_publishes_despite_logout ... ok
test runtime::machines::catalog::tests::a_second_accepted_save_cannot_run_while_first_actual_worker_is_paused ... ok
test runtime::machines::ssh::tests::dropping_handshake_observer_keeps_actual_child_and_cannot_replay_partial_handshake ... ok
test runtime::machines::ssh::tests::actual_cancel_during_hello_joins_child_and_stderr_before_budget_is_returned ... ok
test runtime::machines::ssh::tests::dropping_attempt_keeps_actual_child_budget_until_background_reaper_really_finishes ... ok
test runtime::machines::ssh::tests::private_real_openssh_auth_fixed_command_fragmented_hello_and_both_sequences_continue ... ok
test runtime::machines::ssh::tests::real_child_budget_limits_two_unproven_handshakes_and_four_proven_connections ... ok
test runtime::machines::ssh::tests::unproven_hello_nonce_capability_eof_unknown_host_and_stderr_overflow_never_become_connected ... ok

test result: ok. 19 passed; 0 failed; 0 ignored; 0 measured; 468 filtered out; finished in 3.66s

```

## T3 control owner: 関連slice（独立再点検待ち）

初期12通常試験/15重要guard、R1 buffered未受領cancelの修正後15通常試験/5追加guard。T3計20有効、子計46有効guard。actual B endpoint/kernel/Auth/realm/serviceとadversarial framing componentを区別する。T4 caller/scope/公開proxy、T7 actual startup、子formal外部/親共同受入は未受入。

### T3 pending-capacity

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::thirty_two_pending_requests_hold_capacity_after_queue_is_empty_and_stop_is_immediately_closed' (2423074) panicked at crates/server/src/runtime/machines/link/tests.rs:296:5:
assertion failed: limited && closed && complete && unknown
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::thirty_two_pending_requests_hold_capacity_after_queue_is_empty_and_stop_is_immediately_closed ... FAILED

failures:

failures:
    runtime::machines::link::tests::thirty_two_pending_requests_hold_capacity_after_queue_is_empty_and_stop_is_immediately_closed

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 498 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 pending-deadline

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::pending_control_deadline_closes_link_and_never_reports_unconfirmed_request_as_unexecuted' (2423470) panicked at crates/server/src/runtime/machines/link/tests.rs:325:5:
assertion failed: timely && complete && h.is_closed()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::pending_control_deadline_closes_link_and_never_reports_unconfirmed_request_as_unexecuted ... FAILED

failures:

failures:
    runtime::machines::link::tests::pending_control_deadline_closes_link_and_never_reports_unconfirmed_request_as_unexecuted

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 498 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 stop-current

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::thirty_two_pending_requests_hold_capacity_after_queue_is_empty_and_stop_is_immediately_closed' (2424006) panicked at crates/server/src/runtime/machines/link/tests.rs:296:5:
assertion failed: limited && closed && complete && unknown
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::thirty_two_pending_requests_hold_capacity_after_queue_is_empty_and_stop_is_immediately_closed ... FAILED

failures:

failures:
    runtime::machines::link::tests::thirty_two_pending_requests_hold_capacity_after_queue_is_empty_and_stop_is_immediately_closed

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 498 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 request-correlation

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.12s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::unknown_request_and_wrong_realm_role_are_rejected_before_capability_adoption' (2424515) panicked at crates/server/src/runtime/machines/link/tests.rs:354:9:
assertion failed: unknown(&result) && complete && h.is_closed()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::unknown_request_and_wrong_realm_role_are_rejected_before_capability_adoption ... FAILED

failures:

failures:
    runtime::machines::link::tests::unknown_request_and_wrong_realm_role_are_rejected_before_capability_adoption

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 498 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 create-role

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.08s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::unknown_request_and_wrong_realm_role_are_rejected_before_capability_adoption' (2425031) panicked at crates/server/src/runtime/machines/link/tests.rs:354:9:
assertion failed: unknown(&result) && complete && h.is_closed()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::unknown_request_and_wrong_realm_role_are_rejected_before_capability_adoption ... FAILED

failures:

failures:
    runtime::machines::link::tests::unknown_request_and_wrong_realm_role_are_rejected_before_capability_adoption

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 498 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 resume-id

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::resumed_realm_cannot_replace_its_id_role_or_fixed_capability' (2425482) panicked at crates/server/src/runtime/machines/link/tests.rs:445:9:
assertion failed: unknown(&result) && complete
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::resumed_realm_cannot_replace_its_id_role_or_fixed_capability ... FAILED

failures:

failures:
    runtime::machines::link::tests::resumed_realm_cannot_replace_its_id_role_or_fixed_capability

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 498 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 resume-role

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::resumed_realm_cannot_replace_its_id_role_or_fixed_capability' (2425948) panicked at crates/server/src/runtime/machines/link/tests.rs:445:9:
assertion failed: unknown(&result) && complete
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::resumed_realm_cannot_replace_its_id_role_or_fixed_capability ... FAILED

failures:

failures:
    runtime::machines::link::tests::resumed_realm_cannot_replace_its_id_role_or_fixed_capability

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 498 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 resume-token

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::resumed_realm_cannot_replace_its_id_role_or_fixed_capability' (2426365) panicked at crates/server/src/runtime/machines/link/tests.rs:445:9:
assertion failed: unknown(&result) && complete
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::resumed_realm_cannot_replace_its_id_role_or_fixed_capability ... FAILED

failures:

failures:
    runtime::machines::link::tests::resumed_realm_cannot_replace_its_id_role_or_fixed_capability

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 498 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 opened-channel

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::mismatched_opened_request_and_channel_never_grant_either_pending_stream' (2426749) panicked at crates/server/src/runtime/machines/link/tests.rs:385:5:
assertion failed: denied && unknown(&second.await) && complete
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::mismatched_opened_request_and_channel_never_grant_either_pending_stream ... FAILED

failures:

failures:
    runtime::machines::link::tests::mismatched_opened_request_and_channel_never_grant_either_pending_stream

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 498 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 late-adoption

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::reply_held_until_after_absolute_deadline_is_never_adopted_even_before_timer_branch_runs' (2427237) panicked at crates/server/src/runtime/machines/link/tests.rs:520:5:
expired matching reply must not resurrect an accepted request
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::reply_held_until_after_absolute_deadline_is_never_adopted_even_before_timer_branch_runs ... FAILED

failures:

failures:
    runtime::machines::link::tests::reply_held_until_after_absolute_deadline_is_never_adopted_even_before_timer_branch_runs

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 498 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 foreign-peer

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::same_actual_b_realm_resumes_fixed_token_on_new_connection_and_foreign_peer_is_not_sent_capability' (2427770) panicked at crates/server/src/runtime/machines/link/tests.rs:148:5:
assertion failed: denied && no_foreign_realm
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::same_actual_b_realm_resumes_fixed_token_on_new_connection_and_foreign_peer_is_not_sent_capability ... FAILED

failures:

failures:
    runtime::machines::link::tests::same_actual_b_realm_resumes_fixed_token_on_new_connection_and_foreign_peer_is_not_sent_capability

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 498 filtered out; finished in 0.46s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 late-realm-cleanup

```text
warning: unused variable: `ready`
   --> crates/server/src/runtime/machines/link/driver.rs:189:40
    |
189 |             if let Err(Ok(Reply::Ready(ready))) = sender.send(Ok(Reply::Ready(ready))) {
    |                                        ^^^^^ help: if this is intentional, prefix it with an underscore: `_ready`
    |
    = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib test) generated 1 warning (run `cargo fix --lib -p sodashitsu-server --tests` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.08s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::unobserved_actual_realm_ready_is_closed_with_its_owned_cleanup_request' (2428391) panicked at crates/server/src/runtime/machines/link/tests.rs:177:5:
late actual RealmReady must retain cleanup until B admission closes
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::unobserved_actual_realm_ready_is_closed_with_its_owned_cleanup_request ... FAILED

failures:

failures:
    runtime::machines::link::tests::unobserved_actual_realm_ready_is_closed_with_its_owned_cleanup_request

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 498 filtered out; finished in 4.23s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 actual-opened

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::correlated_actual_opened_enables_stream_only_after_its_real_ack_adoption' (2429034) panicked at crates/server/src/runtime/machines/link/tests.rs:486:5:
only actual correlated Opened may publish data credit
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::correlated_actual_opened_enables_stream_only_after_its_real_ack_adoption ... FAILED

failures:

failures:
    runtime::machines::link::tests::correlated_actual_opened_enables_stream_only_after_its_real_ack_adoption

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 498 filtered out; finished in 0.03s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 actual-rejected

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::actual_b_definitive_role_error_releases_open_without_faulting_unrelated_channel' (2429399) panicked at crates/server/src/runtime/machines/link/tests.rs:117:5:
assertion failed: all_rejected && unrelated && alive && complete
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::actual_b_definitive_role_error_releases_open_without_faulting_unrelated_channel ... FAILED

failures:

failures:
    runtime::machines::link::tests::actual_b_definitive_role_error_releases_open_without_faulting_unrelated_channel

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 498 filtered out; finished in 0.23s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 unknown-outcome

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::thirty_two_pending_requests_hold_capacity_after_queue_is_empty_and_stop_is_immediately_closed' (2430074) panicked at crates/server/src/runtime/machines/link/tests.rs:296:5:
assertion failed: limited && closed && complete && unknown
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::thirty_two_pending_requests_hold_capacity_after_queue_is_empty_and_stop_is_immediately_closed ... FAILED

failures:

failures:
    runtime::machines::link::tests::thirty_two_pending_requests_hold_capacity_after_queue_is_empty_and_stop_is_immediately_closed

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 498 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 r2-unreceived-drop

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::buffered_unreceived_actual_realm_ready_retains_slot_and_closes_on_receiver_drop' (2530513) panicked at crates/server/src/runtime/machines/link/tests.rs:560:5:
a buffered unreceived capability must own its actual cleanup
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::buffered_unreceived_actual_realm_ready_retains_slot_and_closes_on_receiver_drop ... FAILED

failures:

failures:
    runtime::machines::link::tests::buffered_unreceived_actual_realm_ready_retains_slot_and_closes_on_receiver_drop

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 501 filtered out; finished in 2.23s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 r2-adopt-deadline

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::buffered_delivery_cannot_be_adopted_after_its_deadline_or_stop_request' (2531134) panicked at crates/server/src/runtime/machines/link/tests.rs:624:9:
assertion failed: denied && complete
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::buffered_delivery_cannot_be_adopted_after_its_deadline_or_stop_request ... FAILED

failures:

failures:
    runtime::machines::link::tests::buffered_delivery_cannot_be_adopted_after_its_deadline_or_stop_request

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 501 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 r2-adopt-stop

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::buffered_delivery_cannot_be_adopted_after_its_deadline_or_stop_request' (2531615) panicked at crates/server/src/runtime/machines/link/tests.rs:624:9:
assertion failed: denied && complete
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::buffered_delivery_cannot_be_adopted_after_its_deadline_or_stop_request ... FAILED

failures:

failures:
    runtime::machines::link::tests::buffered_delivery_cannot_be_adopted_after_its_deadline_or_stop_request

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 501 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 r2-delivery-slot

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::buffered_unreceived_actual_realm_ready_retains_slot_and_closes_on_receiver_drop' (2532069) panicked at crates/server/src/runtime/machines/link/tests.rs:560:5:
a buffered unreceived capability must own its actual cleanup
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::buffered_unreceived_actual_realm_ready_retains_slot_and_closes_on_receiver_drop ... FAILED

failures:

failures:
    runtime::machines::link::tests::buffered_unreceived_actual_realm_ready_retains_slot_and_closes_on_receiver_drop

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 501 filtered out; finished in 0.23s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 r2-adopt-disarm

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::actually_adopted_delivery_disarms_unreceived_cleanup_instead_of_closing_live_realm' (2532601) panicked at crates/server/src/runtime/machines/link/tests.rs:660:5:
actual adoption must transfer responsibility without queuing RealmClose
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::actually_adopted_delivery_disarms_unreceived_cleanup_instead_of_closing_live_realm ... FAILED

failures:

failures:
    runtime::machines::link::tests::actually_adopted_delivery_disarms_unreceived_cleanup_instead_of_closing_live_realm

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 501 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 internal observer assertの初期失敗（product formal NO-GOではない）

内部sender喪失は外部APIでOutcomeUnknownとなるため、raw receiverのRecvErrorをその意味へ正規化した。

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 11.37s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 10 tests
test runtime::machines::link::tests::pending_control_deadline_closes_link_and_never_reports_unconfirmed_request_as_unexecuted ... ok
test runtime::machines::link::tests::resumed_realm_cannot_replace_its_fixed_capability_token ... FAILED
test runtime::machines::link::tests::mismatched_opened_request_and_channel_never_grant_either_pending_stream ... FAILED
test runtime::machines::link::tests::unknown_request_and_wrong_realm_role_are_rejected_before_capability_adoption ... FAILED
test runtime::machines::link::tests::thirty_two_pending_requests_hold_capacity_after_queue_is_empty_and_stop_is_immediately_closed ... ok
test runtime::machines::link::tests::unobserved_actual_realm_ready_is_closed_with_its_owned_cleanup_request ... ok
test runtime::machines::link::tests::unobserved_actual_opened_closes_its_real_b_virtual_transport_without_losing_link ... ok
test runtime::machines::link::tests::actual_b_definitive_role_error_releases_open_without_faulting_unrelated_channel ... ok
test runtime::machines::link::tests::actual_b_realm_and_http_use_current_service_without_normal_credential_save_or_pty_stop ... ok
test runtime::machines::link::tests::same_actual_b_realm_resumes_fixed_token_on_new_connection_and_foreign_peer_is_not_sent_capability ... ok

failures:

---- runtime::machines::link::tests::resumed_realm_cannot_replace_its_fixed_capability_token stdout ----

thread 'runtime::machines::link::tests::resumed_realm_cannot_replace_its_fixed_capability_token' (2384345) panicked at crates/server/src/runtime/machines/link/tests.rs:400:5:
assertion failed: matches!(result, Ok(Err(Error::OutcomeUnknown))) && complete

---- runtime::machines::link::tests::mismatched_opened_request_and_channel_never_grant_either_pending_stream stdout ----

thread 'runtime::machines::link::tests::mismatched_opened_request_and_channel_never_grant_either_pending_stream' (2384343) panicked at crates/server/src/runtime/machines/link/tests.rs:349:5:
assertion failed: denied && matches!(second.await, Ok(Err(Error::OutcomeUnknown))) && complete
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::machines::link::tests::unknown_request_and_wrong_realm_role_are_rejected_before_capability_adoption stdout ----

thread 'runtime::machines::link::tests::unknown_request_and_wrong_realm_role_are_rejected_before_capability_adoption' (2384348) panicked at crates/server/src/runtime/machines/link/tests.rs:318:9:
assertion failed: matches!(result, Ok(Err(Error::OutcomeUnknown))) && complete && h.is_closed()


failures:
    runtime::machines::link::tests::mismatched_opened_request_and_channel_never_grant_either_pending_stream
    runtime::machines::link::tests::resumed_realm_cannot_replace_its_fixed_capability_token
    runtime::machines::link::tests::unknown_request_and_wrong_realm_role_are_rejected_before_capability_adoption

test result: FAILED. 7 passed; 3 failed; 0 ignored; 0 measured; 487 filtered out; finished in 0.49s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### R1前の関連31試験

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 9.72s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 31 tests
test runtime::machines::link::tests::reply_held_until_after_absolute_deadline_is_never_adopted_even_before_timer_branch_runs ... ok
test runtime::machines::link::tests::pending_control_deadline_closes_link_and_never_reports_unconfirmed_request_as_unexecuted ... ok
test runtime::machines::link::tests::mismatched_opened_request_and_channel_never_grant_either_pending_stream ... ok
test runtime::machines::link::tests::correlated_actual_opened_enables_stream_only_after_its_real_ack_adoption ... ok
test runtime::machines::link::tests::unknown_request_and_wrong_realm_role_are_rejected_before_capability_adoption ... ok
test runtime::machines::ssh::tests::profile_path_never_reaches_remote_command_and_ssh_modes_are_explicit ... ok
test runtime::machines::link::tests::thirty_two_pending_requests_hold_capacity_after_queue_is_empty_and_stop_is_immediately_closed ... ok
test runtime::machines::catalog::tests::cancellation_after_prepare_checks_actual_intent_again_and_preserves_old_catalog ... ok
test runtime::machines::link::tests::resumed_realm_cannot_replace_its_id_role_or_fixed_capability ... ok
test runtime::machines::catalog::tests::missing_catalog_is_native_empty_and_actual_save_restores_exact_ids_and_private_mode ... ok
test runtime::machines::catalog::tests::actual_create_only_collision_after_last_check_seals_instead_of_claiming_old_empty_catalog ... ok
test runtime::machines::catalog::tests::known_rename_with_failed_post_read_reports_saved_catalog_but_seals_uncertain_disk ... ok
test runtime::machines::catalog::tests::same_expected_revision_is_serialized_and_eight_actual_owners_bound_queue ... ok
test runtime::machines::catalog::tests::actual_namespace_damage_before_commit_faults_clients_and_never_publishes_candidate ... ok
test runtime::machines::catalog::tests::external_disk_identity_change_after_prepare_is_not_overwritten_and_seals_admission ... ok
test runtime::machines::catalog::tests::logout_after_prepare_rechecks_actual_auth_before_rename ... ok
test runtime::machines::catalog::tests::malformed_unknown_duplicate_oversized_symlink_and_hardlink_catalogs_are_not_repaired ... ok
test runtime::machines::catalog::tests::stale_revision_foreign_runtime_and_revoked_actual_caller_never_enter_save ... ok
test runtime::machines::catalog::tests::cancelled_observer_after_known_rename_keeps_owner_and_publishes_despite_logout ... ok
test runtime::machines::catalog::tests::a_second_accepted_save_cannot_run_while_first_actual_worker_is_paused ... ok
test runtime::machines::link::tests::unobserved_actual_realm_ready_is_closed_with_its_owned_cleanup_request ... ok
test runtime::machines::link::tests::unobserved_actual_opened_closes_its_real_b_virtual_transport_without_losing_link ... ok
test runtime::machines::link::tests::actual_b_realm_and_http_use_current_service_without_normal_credential_save_or_pty_stop ... ok
test runtime::machines::link::tests::actual_b_definitive_role_error_releases_open_without_faulting_unrelated_channel ... ok
test runtime::machines::link::tests::same_actual_b_realm_resumes_fixed_token_on_new_connection_and_foreign_peer_is_not_sent_capability ... ok
test runtime::machines::ssh::tests::dropping_attempt_keeps_actual_child_budget_until_background_reaper_really_finishes ... ok
test runtime::machines::ssh::tests::dropping_handshake_observer_keeps_actual_child_and_cannot_replay_partial_handshake ... ok
test runtime::machines::ssh::tests::actual_cancel_during_hello_joins_child_and_stderr_before_budget_is_returned ... ok
test runtime::machines::ssh::tests::private_real_openssh_auth_fixed_command_fragmented_hello_and_both_sequences_continue ... ok
test runtime::machines::ssh::tests::real_child_budget_limits_two_unproven_handshakes_and_four_proven_connections ... ok
test runtime::machines::ssh::tests::unproven_hello_nonce_capability_eof_unknown_host_and_stderr_overflow_never_become_connected ... ok

test result: ok. 31 passed; 0 failed; 0 ignored; 0 measured; 468 filtered out; finished in 3.46s

```

### R1修正後の15 control試験

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 9.19s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 15 tests
test runtime::machines::link::tests::pending_control_deadline_closes_link_and_never_reports_unconfirmed_request_as_unexecuted ... ok
test runtime::machines::link::tests::reply_held_until_after_absolute_deadline_is_never_adopted_even_before_timer_branch_runs ... ok
test runtime::machines::link::tests::mismatched_opened_request_and_channel_never_grant_either_pending_stream ... ok
test runtime::machines::link::tests::correlated_actual_opened_enables_stream_only_after_its_real_ack_adoption ... ok
test runtime::machines::link::tests::unknown_request_and_wrong_realm_role_are_rejected_before_capability_adoption ... ok
test runtime::machines::link::tests::buffered_delivery_cannot_be_adopted_after_its_deadline_or_stop_request ... ok
test runtime::machines::link::tests::thirty_two_pending_requests_hold_capacity_after_queue_is_empty_and_stop_is_immediately_closed ... ok
test runtime::machines::link::tests::resumed_realm_cannot_replace_its_id_role_or_fixed_capability ... ok
test runtime::machines::link::tests::actually_adopted_delivery_disarms_unreceived_cleanup_instead_of_closing_live_realm ... ok
test runtime::machines::link::tests::actual_b_definitive_role_error_releases_open_without_faulting_unrelated_channel ... ok
test runtime::machines::link::tests::buffered_unreceived_actual_realm_ready_retains_slot_and_closes_on_receiver_drop ... ok
test runtime::machines::link::tests::unobserved_actual_opened_closes_its_real_b_virtual_transport_without_losing_link ... ok
test runtime::machines::link::tests::unobserved_actual_realm_ready_is_closed_with_its_owned_cleanup_request ... ok
test runtime::machines::link::tests::actual_b_realm_and_http_use_current_service_without_normal_credential_save_or_pty_stop ... ok
test runtime::machines::link::tests::same_actual_b_realm_resumes_fixed_token_on_new_connection_and_foreign_peer_is_not_sent_capability ... ok

test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 487 filtered out; finished in 0.50s

```

## T3 R2のqueued Close失効の修正

queue取消/期限/peer拒否を、observer有無でなくWanted::Closeで分類する。内部/明示Closeとも捨てず、不能時はactual link終結へ進む。正常19/有効陰性実行25（途中の再検証含む）、子有効陰性実行51。個別独立点検は上限2、最後の修正差分はcross/fresh finalへ引き継ぐ。

### T3 queued-cleanup-deadline

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::cleanup_expired_while_queued_seals_physical_link_instead_of_forgetting_owned_realm' (2545408) panicked at crates/server/src/runtime/machines/link/tests.rs:703:5:
an expired owned Close must seal the link rather than disappear
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::cleanup_expired_while_queued_seals_physical_link_instead_of_forgetting_owned_realm ... FAILED

failures:

failures:
    runtime::machines::link::tests::cleanup_expired_while_queued_seals_physical_link_instead_of_forgetting_owned_realm

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 502 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 owned-close-expiry-internal

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.11s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::cleanup_expired_while_queued_seals_physical_link_instead_of_forgetting_owned_realm' (2557847) panicked at crates/server/src/runtime/machines/link/tests.rs:703:5:
an expired owned Close must seal the link rather than disappear
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::cleanup_expired_while_queued_seals_physical_link_instead_of_forgetting_owned_realm ... FAILED

failures:

failures:
    runtime::machines::link::tests::cleanup_expired_while_queued_seals_physical_link_instead_of_forgetting_owned_realm

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 505 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 owned-close-dispatch

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::explicit_realm_close_is_owned_even_when_its_observer_disappears_before_dispatch' (2558353) panicked at crates/server/src/runtime/machines/link/tests.rs:740:5:
accepted revocation intent must survive observer drop before send
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::explicit_realm_close_is_owned_even_when_its_observer_disappears_before_dispatch ... FAILED

failures:

failures:
    runtime::machines::link::tests::explicit_realm_close_is_owned_even_when_its_observer_disappears_before_dispatch

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 505 filtered out; finished in 0.03s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 owned-close-expiry-explicit

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::expired_queued_explicit_close_is_fail_closed_even_with_a_live_response_observer' (2558808) panicked at crates/server/src/runtime/machines/link/tests.rs:763:5:
owned revocation is not an ordinary unsent caller query
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::expired_queued_explicit_close_is_fail_closed_even_with_a_live_response_observer ... FAILED

failures:

failures:
    runtime::machines::link::tests::expired_queued_explicit_close_is_fail_closed_even_with_a_live_response_observer

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 505 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 owned-close-rejection

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::link::tests::rejected_explicit_revocation_keeps_known_error_but_seals_unconfirmed_realm_ownership' (2559294) panicked at crates/server/src/runtime/machines/link/tests.rs:795:5:
failed owned revocation must not leave a live unowned realm
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::link::tests::rejected_explicit_revocation_keeps_known_error_but_seals_unconfirmed_realm_ownership ... FAILED

failures:

failures:
    runtime::machines::link::tests::rejected_explicit_revocation_keeps_known_error_but_seals_unconfirmed_realm_ownership

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 505 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3 control最終19試験（陰性後は関連全件を再確認）

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 10.64s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 19 tests
test runtime::machines::link::tests::expired_queued_explicit_close_is_fail_closed_even_with_a_live_response_observer ... ok
test runtime::machines::link::tests::cleanup_expired_while_queued_seals_physical_link_instead_of_forgetting_owned_realm ... ok
test runtime::machines::link::tests::correlated_actual_opened_enables_stream_only_after_its_real_ack_adoption ... ok
test runtime::machines::link::tests::explicit_realm_close_is_owned_even_when_its_observer_disappears_before_dispatch ... ok
test runtime::machines::link::tests::rejected_explicit_revocation_keeps_known_error_but_seals_unconfirmed_realm_ownership ... ok
test runtime::machines::link::tests::pending_control_deadline_closes_link_and_never_reports_unconfirmed_request_as_unexecuted ... ok
test runtime::machines::link::tests::buffered_delivery_cannot_be_adopted_after_its_deadline_or_stop_request ... ok
test runtime::machines::link::tests::reply_held_until_after_absolute_deadline_is_never_adopted_even_before_timer_branch_runs ... ok
test runtime::machines::link::tests::mismatched_opened_request_and_channel_never_grant_either_pending_stream ... ok
test runtime::machines::link::tests::unknown_request_and_wrong_realm_role_are_rejected_before_capability_adoption ... ok
test runtime::machines::link::tests::resumed_realm_cannot_replace_its_id_role_or_fixed_capability ... ok
test runtime::machines::link::tests::thirty_two_pending_requests_hold_capacity_after_queue_is_empty_and_stop_is_immediately_closed ... ok
test runtime::machines::link::tests::actually_adopted_delivery_disarms_unreceived_cleanup_instead_of_closing_live_realm ... ok
test runtime::machines::link::tests::buffered_unreceived_actual_realm_ready_retains_slot_and_closes_on_receiver_drop ... ok
test runtime::machines::link::tests::unobserved_actual_opened_closes_its_real_b_virtual_transport_without_losing_link ... ok
test runtime::machines::link::tests::actual_b_realm_and_http_use_current_service_without_normal_credential_save_or_pty_stop ... ok
test runtime::machines::link::tests::unobserved_actual_realm_ready_is_closed_with_its_owned_cleanup_request ... ok
test runtime::machines::link::tests::actual_b_definitive_role_error_releases_open_without_faulting_unrelated_channel ... ok
test runtime::machines::link::tests::same_actual_b_realm_resumes_fixed_token_on_new_connection_and_foreign_peer_is_not_sent_capability ... ok

test result: ok. 19 passed; 0 failed; 0 ignored; 0 measured; 487 filtered out; finished in 0.53s

```

## T3 全陰性復元後の関連38試験

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 7.29s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 38 tests
test runtime::machines::link::tests::expired_queued_explicit_close_is_fail_closed_even_with_a_live_response_observer ... ok
test runtime::machines::link::tests::rejected_explicit_revocation_keeps_known_error_but_seals_unconfirmed_realm_ownership ... ok
test runtime::machines::link::tests::mismatched_opened_request_and_channel_never_grant_either_pending_stream ... ok
test runtime::machines::link::tests::explicit_realm_close_is_owned_even_when_its_observer_disappears_before_dispatch ... ok
test runtime::machines::link::tests::cleanup_expired_while_queued_seals_physical_link_instead_of_forgetting_owned_realm ... ok
test runtime::machines::link::tests::pending_control_deadline_closes_link_and_never_reports_unconfirmed_request_as_unexecuted ... ok
test runtime::machines::link::tests::correlated_actual_opened_enables_stream_only_after_its_real_ack_adoption ... ok
test runtime::machines::link::tests::reply_held_until_after_absolute_deadline_is_never_adopted_even_before_timer_branch_runs ... ok
test runtime::machines::link::tests::buffered_delivery_cannot_be_adopted_after_its_deadline_or_stop_request ... ok
test runtime::machines::link::tests::unknown_request_and_wrong_realm_role_are_rejected_before_capability_adoption ... ok
test runtime::machines::link::tests::thirty_two_pending_requests_hold_capacity_after_queue_is_empty_and_stop_is_immediately_closed ... ok
test runtime::machines::link::tests::actually_adopted_delivery_disarms_unreceived_cleanup_instead_of_closing_live_realm ... ok
test runtime::machines::ssh::tests::profile_path_never_reaches_remote_command_and_ssh_modes_are_explicit ... ok
test runtime::machines::catalog::tests::actual_namespace_damage_before_commit_faults_clients_and_never_publishes_candidate ... ok
test runtime::machines::link::tests::resumed_realm_cannot_replace_its_id_role_or_fixed_capability ... ok
test runtime::machines::catalog::tests::cancellation_after_prepare_checks_actual_intent_again_and_preserves_old_catalog ... ok
test runtime::machines::catalog::tests::actual_create_only_collision_after_last_check_seals_instead_of_claiming_old_empty_catalog ... ok
test runtime::machines::catalog::tests::known_rename_with_failed_post_read_reports_saved_catalog_but_seals_uncertain_disk ... ok
test runtime::machines::catalog::tests::missing_catalog_is_native_empty_and_actual_save_restores_exact_ids_and_private_mode ... ok
test runtime::machines::catalog::tests::same_expected_revision_is_serialized_and_eight_actual_owners_bound_queue ... ok
test runtime::machines::catalog::tests::logout_after_prepare_rechecks_actual_auth_before_rename ... ok
test runtime::machines::catalog::tests::external_disk_identity_change_after_prepare_is_not_overwritten_and_seals_admission ... ok
test runtime::machines::catalog::tests::stale_revision_foreign_runtime_and_revoked_actual_caller_never_enter_save ... ok
test runtime::machines::catalog::tests::malformed_unknown_duplicate_oversized_symlink_and_hardlink_catalogs_are_not_repaired ... ok
test runtime::machines::catalog::tests::cancelled_observer_after_known_rename_keeps_owner_and_publishes_despite_logout ... ok
test runtime::machines::catalog::tests::a_second_accepted_save_cannot_run_while_first_actual_worker_is_paused ... ok
test runtime::machines::link::tests::buffered_unreceived_actual_realm_ready_retains_slot_and_closes_on_receiver_drop ... ok
test runtime::machines::link::tests::unobserved_actual_opened_closes_its_real_b_virtual_transport_without_losing_link ... ok
test runtime::machines::link::tests::unobserved_actual_realm_ready_is_closed_with_its_owned_cleanup_request ... ok
test runtime::machines::link::tests::actual_b_realm_and_http_use_current_service_without_normal_credential_save_or_pty_stop ... ok
test runtime::machines::link::tests::actual_b_definitive_role_error_releases_open_without_faulting_unrelated_channel ... ok
test runtime::machines::link::tests::same_actual_b_realm_resumes_fixed_token_on_new_connection_and_foreign_peer_is_not_sent_capability ... ok
test runtime::machines::ssh::tests::actual_cancel_during_hello_joins_child_and_stderr_before_budget_is_returned ... ok
test runtime::machines::ssh::tests::dropping_handshake_observer_keeps_actual_child_and_cannot_replay_partial_handshake ... ok
test runtime::machines::ssh::tests::private_real_openssh_auth_fixed_command_fragmented_hello_and_both_sequences_continue ... ok
test runtime::machines::ssh::tests::dropping_attempt_keeps_actual_child_budget_until_background_reaper_really_finishes ... ok
test runtime::machines::ssh::tests::real_child_budget_limits_two_unproven_handshakes_and_four_proven_connections ... ok
test runtime::machines::ssh::tests::unproven_hello_nonce_capability_eof_unknown_host_and_stderr_overflow_never_become_connected ... ok

test result: ok. 38 passed; 0 failed; 0 ignored; 0 measured; 468 filtered out; finished in 3.37s

```

## T4 scope担当slice（正式外部検証前）

actual local login/B service/owner logout-reset/epoch/newpeer/同peer resume/旧pin/late Opened/未知createの再送無し/TTL/64global・15terminal/32control飽和時の他owner維持/stop受付競合/actual IO終了を15件で検証。飽和fixture初回はchannel16上限のため32枠へ到達せず中止（t4-saturation-fixture-incomplete.log）、合否/陰性件数外。fixtureを実control32件へ替えた後に全件成功。外部test工程・公開proxy/CLI/UI/正式性能・他OSは未受入。

### T4個別guard陰性14実行
全件compile成功、指定test FAILED/nonzeroを確認し、元bytes/SHAをfinallyで復元。SHA/exitはnegative/t4-results.json、buildと生出力は同directoryのt4-*.log。

#### pin-owner

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.11s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::scope::tests::actual_scope_pins_authenticated_owner_epoch_peer_realm_and_runtime_without_summary_access' (2635823) panicked at crates/server/src/runtime/machines/scope/tests.rs:97:5:
assertion failed: pin.check(&stranger).is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::scope::tests::actual_scope_pins_authenticated_owner_epoch_peer_realm_and_runtime_without_summary_access ... FAILED

failures:

failures:
    runtime::machines::scope::tests::actual_scope_pins_authenticated_owner_epoch_peer_realm_and_runtime_without_summary_access

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 520 filtered out; finished in 0.05s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### actual-runtime-owner

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::scope::tests::actual_scope_pins_authenticated_owner_epoch_peer_realm_and_runtime_without_summary_access' (2636230) panicked at crates/server/src/runtime/machines/scope/tests.rs:106:5:
assertion `left == right` failed
  left: 2
 right: 1
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::scope::tests::actual_scope_pins_authenticated_owner_epoch_peer_realm_and_runtime_without_summary_access ... FAILED

failures:

failures:
    runtime::machines::scope::tests::actual_scope_pins_authenticated_owner_epoch_peer_realm_and_runtime_without_summary_access

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 520 filtered out; finished in 0.05s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### scope-epoch

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::scope::tests::actual_epoch_change_and_local_reset_close_old_scopes_and_never_reuse_generation' (2636646) panicked at crates/server/src/runtime/machines/scope/tests.rs:167:5:
assertion failed: old.check(&grant).is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::scope::tests::actual_epoch_change_and_local_reset_close_old_scopes_and_never_reuse_generation ... FAILED

failures:

failures:
    runtime::machines::scope::tests::actual_epoch_change_and_local_reset_close_old_scopes_and_never_reuse_generation

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 520 filtered out; finished in 0.07s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### summary-role

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::scope::tests::actual_scope_pins_authenticated_owner_epoch_peer_realm_and_runtime_without_summary_access' (2637289) panicked at crates/server/src/runtime/machines/scope/tests.rs:100:5:
assertion failed: matches!(pin.open(&grant, ChannelKind::Summary).await,
    Err(Error::Unsupported))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::scope::tests::actual_scope_pins_authenticated_owner_epoch_peer_realm_and_runtime_without_summary_access ... FAILED

failures:

failures:
    runtime::machines::scope::tests::actual_scope_pins_authenticated_owner_epoch_peer_realm_and_runtime_without_summary_access

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 520 filtered out; finished in 0.05s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### terminal-budget

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.12s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::scope::tests::actual_terminal_budget_reserves_sixteenth_realm_for_separate_summary_role' (2637845) panicked at crates/server/src/runtime/machines/scope/tests.rs:444:5:
assertion failed: matches!(registry.open(&grant, &Epoch::new(id()).unwrap(), h.clone()).await,
    Err(Error::Busy))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::scope::tests::actual_terminal_budget_reserves_sixteenth_realm_for_separate_summary_role ... FAILED

failures:

failures:
    runtime::machines::scope::tests::actual_terminal_budget_reserves_sixteenth_realm_for_separate_summary_role

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 520 filtered out; finished in 0.04s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### global-budget

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::scope::tests::global_sixty_four_scope_budget_is_retained_until_actual_revocation_settles' (2638264) panicked at crates/server/src/runtime/machines/scope/tests.rs:494:5:
assertion `left == right` failed
  left: 1
 right: 0
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::scope::tests::global_sixty_four_scope_budget_is_retained_until_actual_revocation_settles ... FAILED

failures:

failures:
    runtime::machines::scope::tests::global_sixty_four_scope_budget_is_retained_until_actual_revocation_settles

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 520 filtered out; finished in 0.06s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### late-stream-adopt

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.08s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::scope::tests::invalidated_scope_never_adopts_a_late_opened_stream' (2638797) panicked at crates/server/src/runtime/machines/scope/tests.rs:569:5:
invalidated late stream must not be adopted
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::scope::tests::invalidated_scope_never_adopts_a_late_opened_stream ... FAILED

failures:

failures:
    runtime::machines::scope::tests::invalidated_scope_never_adopts_a_late_opened_stream

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 520 filtered out; finished in 0.23s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### actual-close

```text
warning: unused variable: `ready`
   --> crates/server/src/runtime/machines/scope.rs:432:17
    |
432 |     if let Some(ready) = ready {
    |                 ^^^^^ help: if this is intentional, prefix it with an underscore: `_ready`
    |
    = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib test) generated 1 warning (run `cargo fix --lib -p sodashitsu-server --tests` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::scope::tests::actual_logout_closes_only_owner_realm_and_preserves_other_owner_and_remote_pty' (2639375) panicked at crates/server/src/runtime/machines/scope/tests.rs:137:5:
assertion `left == right` failed
  left: 2
 right: 1
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::scope::tests::actual_logout_closes_only_owner_realm_and_preserves_other_owner_and_remote_pty ... FAILED

failures:

failures:
    runtime::machines::scope::tests::actual_logout_closes_only_owner_realm_and_preserves_other_owner_and_remote_pty

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 520 filtered out; finished in 0.05s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### new-peer-revocation

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.11s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::scope::tests::new_peer_notification_revokes_old_pin_immediately_and_closes_actual_old_realm' (2639904) panicked at crates/server/src/runtime/machines/scope/tests.rs:468:5:
assertion failed: old.check(&grant).is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::scope::tests::new_peer_notification_revokes_old_pin_immediately_and_closes_actual_old_realm ... FAILED

failures:

failures:
    runtime::machines::scope::tests::new_peer_notification_revokes_old_pin_immediately_and_closes_actual_old_realm

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 520 filtered out; finished in 0.03s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### ttl-retention

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::scope::tests::remote_absolute_ttl_closes_owned_scope_without_refresh_or_idle_poll' (2640450) panicked at crates/server/src/runtime/machines/scope/tests.rs:272:10:
called `Result::unwrap()` on an `Err` value: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::scope::tests::remote_absolute_ttl_closes_owned_scope_without_refresh_or_idle_poll ... FAILED

failures:

failures:
    runtime::machines::scope::tests::remote_absolute_ttl_closes_owned_scope_without_refresh_or_idle_poll

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 520 filtered out; finished in 2.03s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### unknown-no-replay

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.13s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::scope::tests::unknown_creation_is_retained_and_never_replayed_on_same_peer_reconnect' (2641093) panicked at crates/server/src/runtime/machines/scope/tests.rs:410:5:
assertion failed: matches!(result, Err(Error::OutcomeUnknown))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::scope::tests::unknown_creation_is_retained_and_never_replayed_on_same_peer_reconnect ... FAILED

failures:

failures:
    runtime::machines::scope::tests::unknown_creation_is_retained_and_never_replayed_on_same_peer_reconnect

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 520 filtered out; finished in 0.03s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### stop-admission

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.08s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::scope::tests::completed_stop_closes_admission_even_after_an_earlier_successful_authorization' (2641623) panicked at crates/server/src/runtime/machines/scope/tests.rs:602:5:
completed shutdown must close the actual admission boundary
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::scope::tests::completed_stop_closes_admission_even_after_an_earlier_successful_authorization ... FAILED

failures:

failures:
    runtime::machines::scope::tests::completed_stop_closes_admission_even_after_an_earlier_successful_authorization

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 520 filtered out; finished in 0.26s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### actual-io-join

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::scope::tests::admission_close_does_not_publish_drained_until_actual_owned_io_ends' (2642220) panicked at crates/server/src/runtime/machines/scope/tests.rs:741:5:
admission closure must not return the actual IO ownership early
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::scope::tests::admission_close_does_not_publish_drained_until_actual_owned_io_ends ... FAILED

failures:

failures:
    runtime::machines::scope::tests::admission_close_does_not_publish_drained_until_actual_owned_io_ends

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 520 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### owned-close-capacity

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::scope::tests::logout_waits_for_occupied_control_slots_without_disconnecting_another_owner' (2642940) panicked at crates/server/src/runtime/machines/scope/tests.rs:664:5:
temporary request pressure must retain only this owner's revocation
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::scope::tests::logout_waits_for_occupied_control_slots_without_disconnecting_another_owner ... FAILED

failures:

failures:
    runtime::machines::scope::tests::logout_waits_for_occupied_control_slots_without_disconnecting_another_owner

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 520 filtered out; finished in 0.25s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T4 最後のresume ACK不明保持（Root一次点検）
再接続の確認応答不明で既存Ready/tokenを破棄すると、次の利用時に別realmを作れるため、論理scope/固定capabilityを保持してsamepeer actual detach後のresumeだけを再試行できるよう修正。closedな試行も元capabilityの失効とはしない。入力/業務操作の再送はしない。追加adversarial component回帰と元guard陰性を実行。T4点検上限2後の最小差分なので独立判断は予定のcross/fresh finalへ明記して渡す。

#### resume-cap-retention

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.11s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::scope::tests::lost_resume_ack_retains_same_scope_and_fixed_capability_without_recreating_realm' (2651548) panicked at crates/server/src/runtime/machines/scope/tests.rs:775:9:
unconfirmed resume must retain its original scope/capability
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::scope::tests::lost_resume_ack_retains_same_scope_and_fixed_capability_without_recreating_realm ... FAILED

failures:

failures:
    runtime::machines::scope::tests::lost_resume_ack_retains_same_scope_and_fixed_capability_without_recreating_realm

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 521 filtered out; finished in 0.23s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

T4復元後最終関連: `t4-machines-final-positive.log` 54 passed/0 failed/0 ignored（catalog12/SSH7/link19/scope16）。`t4-check.log` production cargo check成功、cargo fmt -- --check成功。T4 guard陰性15/子累計66有効実行、compile失敗/中止fixtureは含めない。T4 R2 zero後のresume fatal条件最小差分は予定cross/fresh finalで独立確認する。

## T5 profile manager担当slice（正式外部検証前）

private real OpenSSH contract peerで実Hello/online/4active・2unproven/label保持/disable・remove-dir変更/actualchild join/manual-reconnect/finite backoff/park・rollback/known publication8/observer drop/stop後予約済み反映/実PIDの登録失敗とactual reapを17件で検証。actualRust Bの共同受入・公開API・正式外部/OS/性能は未受入。最初の5profile fixtureはlabel重複でstrict catalogが拒否（t5-fixture-duplicate-label-invalid.log、成功件数外）、unique labelへ修正。

### T5 個別guard陰性16実行
全件compile成功→指定test FAILED/nonzero→元bytes/SHAをfinallyで復元。build/raw/exit/SHAはnegative/t5-*.logとt5-results.json。

#### enabled-generation

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.13s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::manager::tests::real_ssh_online_label_only_keeps_epoch_and_connection_then_disable_joins_actual_child' (2756653) panicked at crates/server/src/runtime/machines/manager/tests.rs:115:5:
assertion failed: link.is_closed()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::manager::tests::real_ssh_online_label_only_keeps_epoch_and_connection_then_disable_joins_actual_child ... FAILED

failures:

failures:
    runtime::machines::manager::tests::real_ssh_online_label_only_keeps_epoch_and_connection_then_disable_joins_actual_child

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 538 filtered out; finished in 0.67s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### directory-generation

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::manager::tests::changed_remote_directory_retires_old_generation_and_actual_child_before_new_connection' (2758512) panicked at crates/server/src/runtime/machines/manager/tests.rs:469:5:
assertion `left != right` failed
  left: 8bb3d6e2-b89b-41a7-b70d-82cff97548dd
 right: 8bb3d6e2-b89b-41a7-b70d-82cff97548dd
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::manager::tests::changed_remote_directory_retires_old_generation_and_actual_child_before_new_connection ... FAILED

failures:

failures:
    runtime::machines::manager::tests::changed_remote_directory_retires_old_generation_and_actual_child_before_new_connection

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 538 filtered out; finished in 1.03s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### expected-generation

```text
warning: unused variable: `generation`
   --> crates/server/src/runtime/machines/manager.rs:380:36
    |
380 |     pub fn online(&self, id: Uuid, generation: Uuid) -> Result<(Epoch, link::Handle)> {
    |                                    ^^^^^^^^^^ help: if this is intentional, prefix it with an underscore: `_generation`
    |
    = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib test) generated 1 warning (run `cargo fix --lib -p sodashitsu-server --tests` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.12s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::manager::tests::real_ssh_online_label_only_keeps_epoch_and_connection_then_disable_joins_actual_child' (2767601) panicked at crates/server/src/runtime/machines/manager/tests.rs:92:5:
assertion failed: matches!(h.online(p.id(), id()), Err(Error::Conflict))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::manager::tests::real_ssh_online_label_only_keeps_epoch_and_connection_then_disable_joins_actual_child ... FAILED

failures:

failures:
    runtime::machines::manager::tests::real_ssh_online_label_only_keeps_epoch_and_connection_then_disable_joins_actual_child

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 538 filtered out; finished in 0.49s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### publication-budget

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.13s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::manager::tests::eight_owned_publications_keep_their_budget_after_observers_drop_and_stop_closes_admission' (2775107) panicked at crates/server/src/runtime/machines/manager/tests.rs:402:5:
assertion `left == right` failed
  left: 1
 right: 0
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::manager::tests::eight_owned_publications_keep_their_budget_after_observers_drop_and_stop_closes_admission ... FAILED

failures:

failures:
    runtime::machines::manager::tests::eight_owned_publications_keep_their_budget_after_observers_drop_and_stop_closes_admission

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 538 filtered out; finished in 0.04s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### publication-revision

```text
warning: unused variable: `previous`
   --> crates/server/src/runtime/machines/manager.rs:530:5
    |
530 |     previous: Uuid,
    |     ^^^^^^^^ help: if this is intentional, prefix it with an underscore: `_previous`
    |
    = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib test) generated 1 warning (run `cargo fix --lib -p sodashitsu-server --tests` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.11s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::manager::tests::owned_publication_survives_observer_drop_and_old_boot_revision_is_not_adopted' (2775754) panicked at crates/server/src/runtime/machines/manager/tests.rs:328:5:
assertion failed: h.publish(catalog.revision(), Catalog::new(id(), vec![]).unwrap(),
                    None).unwrap().wait().await.is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::manager::tests::owned_publication_survives_observer_drop_and_old_boot_revision_is_not_adopted ... FAILED

failures:

failures:
    runtime::machines::manager::tests::owned_publication_survives_observer_drop_and_old_boot_revision_is_not_adopted

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 538 filtered out; finished in 0.03s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### actual-child-join

```text
warning: variable does not need to be mutable
   --> crates/server/src/runtime/machines/manager.rs:734:25
    |
734 |             Ok((handle, mut owner)) => {
    |                         ----^^^^^
    |                         |
    |                         help: remove this `mut`
    |
    = note: `#[warn(unused_mut)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib test) generated 1 warning (run `cargo fix --lib -p sodashitsu-server --tests` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.14s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::manager::tests::real_ssh_online_label_only_keeps_epoch_and_connection_then_disable_joins_actual_child' (2776348) panicked at crates/server/src/runtime/machines/manager/tests.rs:117:5:
assertion `left == right` failed
  left: (1, 0)
 right: (0, 0)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::manager::tests::real_ssh_online_label_only_keeps_epoch_and_connection_then_disable_joins_actual_child ... FAILED

failures:

failures:
    runtime::machines::manager::tests::real_ssh_online_label_only_keeps_epoch_and_connection_then_disable_joins_actual_child

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 538 filtered out; finished in 0.52s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### actual-cancelled-handshake-join

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::manager::tests::stopping_an_unproven_connection_reaps_it_before_disabled_generation_is_published' (2779547) panicked at crates/server/src/runtime/machines/manager/tests.rs:232:5:
assertion `left == right` failed
  left: (1, 1)
 right: (0, 0)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::manager::tests::stopping_an_unproven_connection_reaps_it_before_disabled_generation_is_published ... FAILED

failures:

failures:
    runtime::machines::manager::tests::stopping_an_unproven_connection_reaps_it_before_disabled_generation_is_published

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 538 filtered out; finished in 0.80s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### backoff-cap

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.14s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::manager::tests::retry_is_one_to_sixty_seconds_and_only_sixty_healthy_seconds_reset_it' (2780183) panicked at crates/server/src/runtime/machines/manager/tests.rs:210:5:
assertion `left == right` failed
  left: [1, 2, 4, 8, 16, 32, 64, 120, 120]
 right: [1, 2, 4, 8, 16, 32, 60, 60, 60]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::manager::tests::retry_is_one_to_sixty_seconds_and_only_sixty_healthy_seconds_reset_it ... FAILED

failures:

failures:
    runtime::machines::manager::tests::retry_is_one_to_sixty_seconds_and_only_sixty_healthy_seconds_reset_it

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 538 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### healthy-reset

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::manager::tests::retry_is_one_to_sixty_seconds_and_only_sixty_healthy_seconds_reset_it' (2780606) panicked at crates/server/src/runtime/machines/manager/tests.rs:212:5:
assertion `left == right` failed
  left: 1
 right: 60
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::manager::tests::retry_is_one_to_sixty_seconds_and_only_sixty_healthy_seconds_reset_it ... FAILED

failures:

failures:
    runtime::machines::manager::tests::retry_is_one_to_sixty_seconds_and_only_sixty_healthy_seconds_reset_it

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 538 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### observer-independent-publication

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::manager::tests::owned_publication_survives_observer_drop_and_old_boot_revision_is_not_adopted' (2781206) panicked at crates/server/src/runtime/machines/manager/tests.rs:326:6:
called `Result::unwrap()` on an `Err` value: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::manager::tests::owned_publication_survives_observer_drop_and_old_boot_revision_is_not_adopted ... FAILED

failures:

failures:
    runtime::machines::manager::tests::owned_publication_survives_observer_drop_and_old_boot_revision_is_not_adopted

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 538 filtered out; finished in 2.04s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### abandoned-suspension

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::manager::tests::abandoned_suspension_seals_machine_admission_instead_of_racing_unjoined_probe_cleanup' (2781943) panicked at crates/server/src/runtime/machines/manager/tests.rs:428:5:
assertion failed: h.reserve_probe().is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::manager::tests::abandoned_suspension_seals_machine_admission_instead_of_racing_unjoined_probe_cleanup ... FAILED

failures:

failures:
    runtime::machines::manager::tests::abandoned_suspension_seals_machine_admission_instead_of_racing_unjoined_probe_cleanup

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 538 filtered out; finished in 0.03s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### registration-actual-reap

```text
warning: unused variable: `cleanup`
   --> crates/server/src/runtime/machines/manager.rs:639:9
    |
639 |     let cleanup = reservation.cleanup();
    |         ^^^^^^^ help: if this is intentional, prefix it with an underscore: `_cleanup`
    |
    = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib test) generated 1 warning (run `cargo fix --lib -p sodashitsu-server --tests` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.11s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::manager::tests::registration_failure_keeps_profile_owned_until_actual_spawned_pid_is_reaped' (2782830) panicked at crates/server/src/runtime/machines/manager/tests.rs:558:5:
assertion `left == right` failed
  left: (1, 1)
 right: (0, 0)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::manager::tests::registration_failure_keeps_profile_owned_until_actual_spawned_pid_is_reaped ... FAILED

failures:

failures:
    runtime::machines::manager::tests::registration_failure_keeps_profile_owned_until_actual_spawned_pid_is_reaped

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 538 filtered out; finished in 0.42s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### global-pool-drain

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::manager::tests::shutdown_retains_external_probe_reservation_until_its_actual_owner_releases_it' (2783646) panicked at crates/server/src/runtime/machines/manager/tests.rs:582:5:
drain must retain the actual global reservation, including fallback cleanup
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::manager::tests::shutdown_retains_external_probe_reservation_until_its_actual_owner_releases_it ... FAILED

failures:

failures:
    runtime::machines::manager::tests::shutdown_retains_external_probe_reservation_until_its_actual_owner_releases_it

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 538 filtered out; finished in 0.25s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### registration-completion-order

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.16s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::manager::tests::registration_failure_keeps_profile_owned_until_actual_spawned_pid_is_reaped' (2784438) panicked at crates/server/src/runtime/machines/manager/tests.rs:558:5:
assertion `left == right` failed
  left: (1, 1)
 right: (0, 0)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::manager::tests::registration_failure_keeps_profile_owned_until_actual_spawned_pid_is_reaped ... FAILED

failures:

failures:
    runtime::machines::manager::tests::registration_failure_keeps_profile_owned_until_actual_spawned_pid_is_reaped

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 538 filtered out; finished in 0.34s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### actual-active-budget

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.13s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::manager::tests::private_real_ssh_budget_keeps_fifth_profile_waiting_and_shutdown_joins_all_slots' (2785162) panicked at crates/server/src/runtime/machines/manager/tests.rs:189:5:
assertion `left == right` failed
  left: 0
 right: 1
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::manager::tests::private_real_ssh_budget_keeps_fifth_profile_waiting_and_shutdown_joins_all_slots ... FAILED

failures:

failures:
    runtime::machines::manager::tests::private_real_ssh_budget_keeps_fifth_profile_waiting_and_shutdown_joins_all_slots

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 538 filtered out; finished in 2.56s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### actual-connect-budget

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::manager::tests::two_private_unproven_ssh_handshakes_bound_actual_child_starts' (2785946) panicked at crates/server/src/runtime/machines/manager/tests.rs:279:5:
assertion `left == right` failed
  left: 4
 right: 2
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::manager::tests::two_private_unproven_ssh_handshakes_bound_actual_child_starts ... FAILED

failures:

failures:
    runtime::machines::manager::tests::two_private_unproven_ssh_handshakes_bound_actual_child_starts

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 538 filtered out; finished in 2.31s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### 件数外: redundantな失敗経路closeの初回陰性
FD正常登録後にhandshakeが自ら失敗したときは、既存Attempt::handshakeが既にactual close/joinを済ませるため、manager側の重複closeを外しても試験は通る。成功陰性には含めない。outer selectがhandshakeを途中で中断した実経路へ試験を替え、actual-cancelled-handshake-joinの有効FAILED/復元を確認した。

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test
test runtime::machines::manager::tests::failed_real_probe_reaps_before_backoff_and_automatic_retry_reuses_the_same_epoch ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 538 filtered out; finished in 2.68s

```

T5復元後最終: t5-machines-positive.log 71 passed/0 failed/0 ignored、production t5-check.log/fmt/diffcheck成功、T5 R2追加指摘0。子累計82有効陰性実行（同guardの改修途中再実行を含み、unique logical guard数ではない）。T3/T4の上限後最小修正は引き続きcross/fresh finalで独立確認する。

## T6 actual caller / catalog操作担当slice（正式外部検証前）

20正常試験: actualAuth/StateFiles/Store、actualOpenSSH contract peer、同intent/異intent/owner/boot/current revision/8job/明示取消/queued logout/stop/15m/None・Replaced/known rename後logout/actual child probe・adopt・rollback/disabled reconnect/capacity待ちと別profile disable/実PID ECHILD＋取消を検証。実Rust B共同受入/公開HTTP-CLI/Vue/実startup/drain/正式外部・OS・性能は未受入。clock試験はminimal actualAuth fixture（PTY/SSH無し）でsetup IO完了後にpauseし、cleanup IO前にresume。

### T6 個別guard陰性14実行
全件compile成功→指定test FAILED/nonzero→元bytes/SHAをfinallyで復元。negative/t6-results.jsonと各build/rawに保持。

#### actual-caller-runtime

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::operations::tests::foreign_runtime_caller_and_old_boot_are_rejected_before_job_or_save_admission' (2903569) panicked at crates/server/src/runtime/machines/operations/tests.rs:164:5:
assertion failed: matches!(f.handle.submit(foreign.grant.clone(), request.clone()),
    Err(Error::Unauthorized))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::operations::tests::foreign_runtime_caller_and_old_boot_are_rejected_before_job_or_save_admission ... FAILED

failures:

failures:
    runtime::machines::operations::tests::foreign_runtime_caller_and_old_boot_are_rejected_before_job_or_save_admission

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 558 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### boot-before-admission

```text
warning: unused variable: `reference`
   --> crates/server/src/runtime/machines/operations.rs:121:47
    |
121 |     fn authorize(&self, caller: &CallerGrant, reference: OperationRef) -> Result<()> {
    |                                               ^^^^^^^^^ help: if this is intentional, prefix it with an underscore: `_reference`
    |
    = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib test) generated 1 warning (run `cargo fix --lib -p sodashitsu-server --tests` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::operations::tests::eight_accepted_jobs_remain_owned_and_duplicates_do_not_need_an_extra_queue_slot' (2904038) panicked at crates/server/src/runtime/machines/operations/tests.rs:353:5:
assertion failed: matches!(f.handle.submit(f.auth.grant.clone(), old_boot),
    Err(Error::Conflict))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::operations::tests::eight_accepted_jobs_remain_owned_and_duplicates_do_not_need_an_extra_queue_slot ... FAILED

failures:

failures:
    runtime::machines::operations::tests::eight_accepted_jobs_remain_owned_and_duplicates_do_not_need_an_extra_queue_slot

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 558 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### owner-receipt

```text
warning: unused variable: `owner`
   --> crates/machines/src/operations/book.rs:195:25
    |
195 |     fn entry(&mut self, owner: &[u8; 32], reference: OperationRef) -> Result<&mut Entry> {
    |                         ^^^^^ help: if this is intentional, prefix it with an underscore: `_owner`
    |
    = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-machines` (lib) generated 1 warning (run `cargo fix --lib -p sodashitsu-machines` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.19s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::operations::tests::actual_other_login_cannot_observe_cancel_or_deduplicate_another_owners_operation' (2904791) panicked at crates/server/src/runtime/machines/operations/tests.rs:323:5:
assertion failed: f.handle.observe(&other, first.reference()).is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::operations::tests::actual_other_login_cannot_observe_cancel_or_deduplicate_another_owners_operation ... FAILED

failures:

failures:
    runtime::machines::operations::tests::actual_other_login_cannot_observe_cancel_or_deduplicate_another_owners_operation

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 558 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### owned-queue-budget

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::operations::tests::eight_accepted_jobs_remain_owned_and_duplicates_do_not_need_an_extra_queue_slot' (2905508) panicked at crates/server/src/runtime/machines/operations/tests.rs:346:5:
assertion `left == right` failed
  left: 1
 right: 0
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::operations::tests::eight_accepted_jobs_remain_owned_and_duplicates_do_not_need_an_extra_queue_slot ... FAILED

failures:

failures:
    runtime::machines::operations::tests::eight_accepted_jobs_remain_owned_and_duplicates_do_not_need_an_extra_queue_slot

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 558 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### expected-catalog

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::operations::tests::stale_expected_revision_is_rejected_before_any_probe_and_saving_cannot_be_cancelled' (2906091) panicked at crates/server/src/runtime/machines/operations/tests.rs:744:5:
assertion `left == right` failed
  left: Some(Unavailable)
 right: Some(Changed)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::operations::tests::stale_expected_revision_is_rejected_before_any_probe_and_saving_cannot_be_cancelled ... FAILED

failures:

failures:
    runtime::machines::operations::tests::stale_expected_revision_is_rejected_before_any_probe_and_saving_cannot_be_cancelled

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 558 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### queued-current-caller

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::operations::tests::queued_logout_never_starts_an_ssh_probe_under_another_servers_authority' (2906729) panicked at crates/server/src/runtime/machines/operations/tests.rs:981:5:
assertion `left == right` failed
  left: Some(Unavailable)
 right: Some(Unauthorized)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::operations::tests::queued_logout_never_starts_an_ssh_probe_under_another_servers_authority ... FAILED

failures:

failures:
    runtime::machines::operations::tests::queued_logout_never_starts_an_ssh_probe_under_another_servers_authority

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 558 filtered out; finished in 0.58s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### queued-stop-before-child

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::operations::tests::stopped_operation_admission_does_not_spawn_a_queued_probe_even_while_auth_is_current' (2907217) panicked at crates/server/src/runtime/machines/operations/tests.rs:1035:5:
an accepted queued operation must check stop before starting any child
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::operations::tests::stopped_operation_admission_does_not_spawn_a_queued_probe_even_while_auth_is_current ... FAILED

failures:

failures:
    runtime::machines::operations::tests::stopped_operation_admission_does_not_spawn_a_queued_probe_even_while_auth_is_current

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 558 filtered out; finished in 0.30s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### deadline-at-admission

```text
warning: unused variable: `deadline`
   --> crates/server/src/runtime/machines/operations.rs:158:13
    |
158 |         let deadline = self.0.origin
    |             ^^^^^^^^ help: if this is intentional, prefix it with an underscore: `_deadline`
    |
    = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib test) generated 1 warning (run `cargo fix --lib -p sodashitsu-server --tests` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::operations::tests::queued_deadline_is_from_acceptance_and_expiry_never_reaches_storage' (2907888) panicked at crates/server/src/runtime/machines/operations/tests.rs:521:5:
assertion `left == right` failed
  left: Succeeded
 right: Failed
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::operations::tests::queued_deadline_is_from_acceptance_and_expiry_never_reaches_storage ... FAILED

failures:

failures:
    runtime::machines::operations::tests::queued_deadline_is_from_acceptance_and_expiry_never_reaches_storage

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 558 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### probe-before-save

```text
warning: unused variable: `probe`
   --> crates/server/src/runtime/machines/operations.rs:355:20
    |
355 |         let (next, probe) = candidate(&before, self.request.change(), self.machine)?;
    |                    ^^^^^ help: if this is intentional, prefix it with an underscore: `_probe`
    |
    = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib test) generated 1 warning (run `cargo fix --lib -p sodashitsu-server --tests` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::operations::tests::actual_failed_ssh_probe_never_saves_or_publishes_candidate' (2908416) panicked at crates/server/src/runtime/machines/operations/tests.rs:264:5:
assertion `left == right` failed
  left: Succeeded
 right: Failed
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::operations::tests::actual_failed_ssh_probe_never_saves_or_publishes_candidate ... FAILED

failures:

failures:
    runtime::machines::operations::tests::actual_failed_ssh_probe_never_saves_or_publishes_candidate

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 558 filtered out; finished in 0.32s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### known-effect-after-logout

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.09s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::operations::tests::actual_replaced_catalog_publishes_and_keeps_effect_even_after_caller_logout' (2908985) panicked at crates/server/src/runtime/machines/operations/tests.rs:477:5:
assertion `left == right` failed
  left: Unknown
 right: Succeeded
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::operations::tests::actual_replaced_catalog_publishes_and_keeps_effect_even_after_caller_logout ... FAILED

failures:

failures:
    runtime::machines::operations::tests::actual_replaced_catalog_publishes_and_keeps_effect_even_after_caller_logout

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 558 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### replace-rollback

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::operations::tests::actual_failed_live_replacement_restores_old_catalog_and_epoch_after_probe_reap' (2909545) panicked at crates/server/src/runtime/machines/operations/tests.rs:701:6:
called `Result::unwrap()` on an `Err` value: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::operations::tests::actual_failed_live_replacement_restores_old_catalog_and_epoch_after_probe_reap ... FAILED

failures:

failures:
    runtime::machines::operations::tests::actual_failed_live_replacement_restores_old_catalog_and_epoch_after_probe_reap

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 558 filtered out; finished in 4.85s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### cleanup-before-cancelled

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::operations::tests::cancelled_probe_with_actual_reap_ownership_loss_is_unknown_not_cancelled' (2910339) panicked at crates/server/src/runtime/machines/operations/tests.rs:838:5:
actual cleanup uncertainty must take priority over requested cancellation
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::operations::tests::cancelled_probe_with_actual_reap_ownership_loss_is_unknown_not_cancelled ... FAILED

failures:

failures:
    runtime::machines::operations::tests::cancelled_probe_with_actual_reap_ownership_loss_is_unknown_not_cancelled

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 558 filtered out; finished in 0.38s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### reconnect-releases-serial

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::operations::tests::waiting_reconnect_releases_catalog_serial_so_disabling_another_profile_can_free_capacity' (2910961) panicked at crates/server/src/runtime/machines/operations/tests.rs:100:10:
called `Result::unwrap()` on an `Err` value: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::operations::tests::waiting_reconnect_releases_catalog_serial_so_disabling_another_profile_can_free_capacity ... FAILED

failures:

failures:
    runtime::machines::operations::tests::waiting_reconnect_releases_catalog_serial_so_disabling_another_profile_can_free_capacity

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 558 filtered out; finished in 8.02s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### disabled-reconnect

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.12s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::operations::tests::disabled_reconnect_fails_promptly_without_blocking_later_changes_or_sealing_manager' (2911910) panicked at crates/server/src/runtime/machines/operations/tests.rs:100:10:
called `Result::unwrap()` on an `Err` value: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::operations::tests::disabled_reconnect_fails_promptly_without_blocking_later_changes_or_sealing_manager ... FAILED

failures:

failures:
    runtime::machines::operations::tests::disabled_reconnect_fails_promptly_without_blocking_later_changes_or_sealing_manager

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 558 filtered out; finished in 6.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

T6復元後最終: t6-machines-positive.log 91 passed/0 failed/0 ignored、t6-check.log production成功、fmt/diffcheck成功。T6 R2追加指摘0。子累計96有効陰性実行（同guard途中再検証を含みunique logical数ではない）。T3/T4最終最小差分はcross/fresh finalへ引き続き渡す。

## T7 actual startup/drain担当slice（正式外部検証前）

実server boot/actualB instance共有、native通常保存/restart/oldboot拒否、broken machine configの副作用前拒否、actual bridge後partial startup cleanup/retry、broken bridge record非修復と既開始service終了、known commit保留中のshutdown/endpoint/Flock保持、actualSSHを持つfacade実joinを6ケースで検証。公開API/実RustBとのSSH共同受入/正式外部・OS・性能はまだ未受入。後続04の入口/DTOだけに限定expectを残し、全module allowは削除。

### T7 個別guard陰性4実行
全てcompile成功、指定test FAILED/nonzero、元bytes/SHAのfinally復元。negative/t7-results.jsonと各build/rawに保持。

#### actual-boot-identity

```text
warning: field `instance` is never read
  --> crates/server/src/runtime/bridge/service.rs:21:5
   |
20 | pub(in crate::runtime) struct Owner {
   |                               ----- field in this struct
21 |     instance: Uuid,
   |     ^^^^^^^^
   |
   = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: method `instance` is never used
  --> crates/server/src/runtime/bridge/service.rs:29:31
   |
28 | impl Owner {
   | ---------- method in this implementation
29 |     pub(in crate::runtime) fn instance(&self) -> Uuid {
   |                               ^^^^^^^^

warning: `sodashitsu-server` (lib test) generated 2 warnings
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.11s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::tests::actual_boot_uses_published_bridge_instance_and_normal_restart_restores_ids_not_receipts' (3014944) panicked at crates/server/src/runtime/machines/tests.rs:58:5:
assertion `left == right` failed
  left: String("d357d295-314e-4f2d-a9fb-5587b6c9322f")
 right: "7047a2a0-86ee-437a-98ce-b15f714d0dfd"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::tests::actual_boot_uses_published_bridge_instance_and_normal_restart_restores_ids_not_receipts ... FAILED

failures:

failures:
    runtime::machines::tests::actual_boot_uses_published_bridge_instance_and_normal_restart_restores_ids_not_receipts

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 564 filtered out; finished in 0.03s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### facade-actual-ssh-join

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.11s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::tests::facade_drain_keeps_actual_ssh_owner_until_real_child_and_io_join' (3015927) panicked at crates/server/src/runtime/machines/tests.rs:372:5:
facade must not report complete before the actual SSH owner joins
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::tests::facade_drain_keeps_actual_ssh_owner_until_real_child_and_io_join ... FAILED

failures:

failures:
    runtime::machines::tests::facade_drain_keeps_actual_ssh_owner_until_real_child_and_io_join

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 564 filtered out; finished in 0.98s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### partial-startup-owned-cleanup

```text
warning: variable does not need to be mutable
   --> crates/server/src/runtime/mod.rs:175:9
    |
175 |     let mut cleanup =
    |         ----^^^^^^^
    |         |
    |         help: remove this `mut`
    |
    = note: `#[warn(unused_mut)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib test) generated 1 warning (run `cargo fix --lib -p sodashitsu-server --tests` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.15s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::tests::failure_after_actual_bridge_start_joins_services_and_endpoint_before_retry' (3017122) panicked at crates/server/src/runtime/machines/tests.rs:262:5:
assertion failed: !root.join("bridge.json").exists()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::tests::failure_after_actual_bridge_start_joins_services_and_endpoint_before_retry ... FAILED

failures:

failures:
    runtime::machines::tests::failure_after_actual_bridge_start_joins_services_and_endpoint_before_retry

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 564 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

#### catalog-before-service-side-effects

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.12s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test

thread 'runtime::machines::tests::malformed_machine_catalog_fails_before_auth_domain_or_bridge_start_and_releases_lock' (3018319) panicked at crates/server/src/runtime/machines/tests.rs:159:5:
assertion failed: !root.join("auth.json").exists()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::machines::tests::malformed_machine_catalog_fails_before_auth_domain_or_bridge_start_and_releases_lock ... FAILED

failures:

failures:
    runtime::machines::tests::malformed_machine_catalog_fails_before_auth_domain_or_bridge_start_and_releases_lock

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 564 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

T7復元後最終: t7-machines-positive.log97/bridge-regression54/runtime-regression4/transport-regression1、計156 non-overlap関連outcomes、0failed/0ignored。t7-check.log production warnings0/fmt/diffcheck成功。T7 R1追加指摘0。有効陰性4、子累計100実行。正式全体/actualRustB-SSH/外部targetはT8/親へ残す。

## Cross R1 修正の検証
- runtime::machines の102件が成功。修正後に実 B の realm を同じトークンで再開でき、元の猶予を過ぎた応答では Active を公開しない。
- 取消の旧子プロセス回収待ち、保存不明と実 ECHILD の合成、無効 profile の既知保存の反映を回帰で確認。5個の個別 guard を戻すと指定テストがコンパイル成功後に失敗し、元の SHA/bytes を復元した。生出力は `negative/cross-r1/`。
- SSH smoke は接続中の実 OpenSSH を2回観測し、その PID と開始時刻の組が A の終了時に消えたことを確認。leader のみにした独立コピーは子 PID を見つけられず指定の断言で失敗。正負の生出力は `t8-local-ssh-smoke.log` と `negative/cross-r1/ssh-leader-only.log`。
- production cargo check（警告0）、cargo fmt、シェル/Pythonの構文検査、差分検査が成功。

## Cross R2 修正の検証
unsafe disk・保存効果 None・実 SSH 回収成功でも receipt は Unknown / SaveUnknown、cleanup_incomplete は false。有効な回帰1件と、旧判定に戻した compile成功→指定FAILED→SHA/bytes復元を確認した。生出力は `cross-r2-unsafe-catalog.log` と `negative/cross-r1/unsafe-catalog-clean-reap.log`。

## 外部の起動確認と受入範囲
ローカルコミット `52a8b0c8f2b82763b72e7f19586a7134e4db4099` を別 worktree / target でビルドした。Linux の隔離環境で `--machine-bridge` と `--machine-ssh` を実行。

```text
smoke: pass (exit 0, 2 本)
```

Rust 643件（保存3、機械契約46、サーバ571、統合23）が成功、失敗・無視は0。Bのサーバ／bridge／拒否の既存プロセス検証は12件。Aの追加検証は、認証済みSSHリンク2本、未知ホスト鍵の拒否1件、実Hello/Ping/Pong、実子の回収、Aの再起動後のcatalog維持、BのPTY維持。生ログは `external-ssh-smoke.log`、SHAと環境は `external-ssh-env.json`。設定の33コマンドをbyte単位で復元し、外部worktreeのtracked cleanを確認した。

公開API/CLI/Vueの結合、別UIDの実プロセス、他OS、正式な資源比較は後続の検証範囲に残る。

## 最終レビュー R1 の差し戻し修正
- 対象109件が成功。実 SSH の旧子が回収できない場合、Disable/Remove は保存済み revision を公開して既知 Replaced と回収不明を記録、Replace/Reconnect は旧 worker の回収不明を記録する。Book の確定取消を通知前に検査し、停止済みの phase を待機中に戻さない。
- 旧条件の負対照5件で、compile成功、指定テストFAILED、bytes/SHA復元を確認。生ログは `negative/final-r1/`。production check（警告0）と差分検査を通過。
- 修正コミット `5c6141ba83d89971aa5a9f3b828499e20f3ab480` で独立 worktree / target から `--machine-ssh` を再実行し、`smoke: pass (exit 0)`。実 SSH 2本、未知ホスト鍵の拒否、再起動、終了時の実子の回収、BのPTY維持を再確認した。生ログは `external-final-r1-smoke.log`、設定とSHAの証拠は `external-final-r1-env.json`。変更に関連する109件を再実行し、前コミットの643件の結果と区別した。

## 最終レビュー R2 の差し戻し修正
- 実 SSH 子が接続確立中、または別操作で Pausing に切り替わった場合に、前の実回収を deadline 後まで待ち ECHILD を ShutdownIncomplete と返す2件を追加。restore 後の関連111件、production check（警告0）、整形/差分検査が成功した。
- 前の実回収の待機を外すと2件ともコンパイル成功後に指定FAILED。SHA/bytes復元あり。最初の時刻未経過の実行は陰性として不成立で、件数に入れない。証拠は `negative/final-r2/`。
- 最終修正コミット `56d14c583ee281c12bc6cd4bfa2f5954b5451444` の独立 worktree / target で `--machine-ssh` を再実行し、`smoke: pass (exit 0)`。最終コミットの production 実 SSH、host key拒否、子回収と再開を確認。生ログと復元証跡は `external-final-r2-smoke.log` と `external-final-r2-env.json`。

## 最終レビュー R3 の差し戻し修正
- 独立デバッグの D1 を受け、実証済み SSH の取得時の意図と回収通知を cell の公開前に結び付けた。旧回線の回収を実プロセスで止める2件により、worker初回poll前の Reconnect/Suspend が旧回線の回収前に終わらず、次のSSHを始めないこと、回収後の新しい接続と Paused のみを確認した。
- 関連113件、production check（警告0）、整形と差分検査が成功。古い意図を無視した2つの負対照がコンパイル成功後に指定FAILED、全bytes/SHA復元。証拠は `negative/final-r3/`。
- 外部 worktree / target の修正コミット `b9de7f1f7eb2f2608afdedb6eef7e072cac8192a` で `--machine-ssh` を再実行し、`smoke: pass (exit 0)`。生ログと環境は `external-final-r3-smoke.log` と `external-final-r3-env.json`。

## 親統合 R1 からの再検証

統合時の `external-joint.log` で、3番目のフレームを検証した後の fixture 終了だけが失敗した。正常終了を確認する試験だったが、Pong を受信した時点で SSH 子へ停止を送り、試験用 OpenSSH 相手の終了ステータス送信と競合していた。PTY とは無関係の試験用接続を閉じ、SSH 子を自然終了で回収し、試験用相手の正常終了も確認する。SSH 子自身の終了コードは所有処理が公開しない。停止・回収を検証する他の fixture は保持。修正後は実 OpenSSH の関連7件が通過した。

同じビルドの該当テストを独立した5回の起動で再実行し、5回とも正常終了を確認した。7件の合格とは別に反復として記録する。

R5 で確認したとおり、5秒で自然に終わらない場合も明示停止し、SSH 子と試験用相手を回収してから失敗を報告する。修正行の再ビルド後、関連7件を再実行して成功。OpenSSH 自身については自然終結と回収の完了を観測しており、試験用相手の終了コードとは分けて記録した。
