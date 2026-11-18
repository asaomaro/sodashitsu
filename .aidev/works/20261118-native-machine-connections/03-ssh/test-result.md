# テスト結果: A側SSH接続（進行中）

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
