# 検証記録

## T1 R1修正前の再現
独立findingをreport後に、実Controller採用RunContext／Source／実file openとsettings保存を通して中間失効を再現。project2＋script1が実際のassertでFAILED。

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 7.78s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/dab6cc7e3b972dcb/out/sodashitsu_server-dab6cc7e3b972dcb)

running 2 tests
test runtime::artifacts::tests::project_round_trip_while_file_is_open_cannot_publish_a_late_reference ... FAILED
test runtime::artifacts::tests::project_round_trip_before_sweep_never_revalidates_an_old_target ... FAILED

failures:

---- runtime::artifacts::tests::project_round_trip_while_file_is_open_cannot_publish_a_late_reference stdout ----

thread 'runtime::artifacts::tests::project_round_trip_while_file_is_open_cannot_publish_a_late_reference' (852155) panicked at crates/server/src/runtime/artifacts/tests.rs:606:5:
the pending open must retain the intermediate project revocation
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::artifacts::tests::project_round_trip_before_sweep_never_revalidates_an_old_target stdout ----

thread 'runtime::artifacts::tests::project_round_trip_before_sweep_never_revalidates_an_old_target' (852154) panicked at crates/server/src/runtime/artifacts/tests.rs:566:5:
a coalesced project round trip must retain its revocation history


failures:
    runtime::artifacts::tests::project_round_trip_before_sweep_never_revalidates_an_old_target
    runtime::artifacts::tests::project_round_trip_while_file_is_open_cannot_publish_a_late_reference

test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 189 filtered out; finished in 2.02s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.08s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/dab6cc7e3b972dcb/out/sodashitsu_server-dab6cc7e3b972dcb)

running 1 test
test runtime::artifacts::tests::script_round_trip_never_revalidates_an_old_target ... FAILED

failures:

---- runtime::artifacts::tests::script_round_trip_never_revalidates_an_old_target stdout ----

thread 'runtime::artifacts::tests::script_round_trip_never_revalidates_an_old_target' (852230) panicked at crates/server/src/runtime/artifacts/tests.rs:583:5:
current script true must not revive a target admitted before disable
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::artifacts::tests::script_round_trip_never_revalidates_an_old_target

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 190 filtered out; finished in 2.02s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T1修正後の負対照
一保護ごと実Rust rebuild、6指定caseのFAILEDを確認し、全sourceをfinally exact bytesへ復元。hashはt1-negative-restore.json。実認可／現在instanceと世代／実script gate／別owner close／run quotaを外すと落ちる。

### source-version
```text

running 1 test
test runtime::artifacts::tests::project_round_trip_before_sweep_never_revalidates_an_old_target ... FAILED

failures:

---- runtime::artifacts::tests::project_round_trip_before_sweep_never_revalidates_an_old_target stdout ----

thread 'runtime::artifacts::tests::project_round_trip_before_sweep_never_revalidates_an_old_target' (860124) panicked at crates/server/src/runtime/artifacts/tests.rs:566:5:
a coalesced project round trip must retain its revocation history
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::artifacts::tests::project_round_trip_before_sweep_never_revalidates_an_old_target

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 191 filtered out; finished in 2.02s

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
warning: field `source_version` is never read
 --> crates/server/src/runtime/artifacts/targets.rs:7:5
  |
4 | pub(super) struct Target {
  |                   ------ field in this struct
...
7 |     source_version: u64,
  |     ^^^^^^^^^^^^^^
  |
  = note: `Target` has a derived impl for the trait `Clone`, but this is intentionally ignored during dead code analysis
  = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib test) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.55s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/dab6cc7e3b972dcb/out/sodashitsu_server-dab6cc7e3b972dcb)
error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### script-version
```text

running 1 test
test runtime::artifacts::tests::script_round_trip_never_revalidates_an_old_target ... FAILED

failures:

---- runtime::artifacts::tests::script_round_trip_never_revalidates_an_old_target stdout ----

thread 'runtime::artifacts::tests::script_round_trip_never_revalidates_an_old_target' (860523) panicked at crates/server/src/runtime/artifacts/tests.rs:583:5:
current script true must not revive a target admitted before disable
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::artifacts::tests::script_round_trip_never_revalidates_an_old_target

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 191 filtered out; finished in 2.02s

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
warning: field `script_version` is never read
 --> crates/server/src/runtime/artifacts/targets.rs:8:5
  |
4 | pub(super) struct Target {
  |                   ------ field in this struct
...
8 |     script_version: sodashitsu_display::Id,
  |     ^^^^^^^^^^^^^^
  |
  = note: `Target` has a derived impl for the trait `Clone`, but this is intentionally ignored during dead code analysis
  = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib test) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.40s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/dab6cc7e3b972dcb/out/sodashitsu_server-dab6cc7e3b972dcb)
error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### allow
```text

running 1 test
test runtime::artifacts::tests::a_valid_binding_without_actual_script_allow_still_cannot_open ... FAILED

failures:

---- runtime::artifacts::tests::a_valid_binding_without_actual_script_allow_still_cannot_open stdout ----

thread 'runtime::artifacts::tests::a_valid_binding_without_actual_script_allow_still_cannot_open' (860913) panicked at crates/server/src/runtime/artifacts/tests.rs:451:5:
assertion `left == right` failed
  left: Ok(Object {"expires_in_ms": Number(900000), "path": String("/display-artifacts/5dfa7739b5330a3cb3937117ab8e669897dec624a1c1ec8c8bfd4e50387d2b43"), "token": String("5dfa7739b5330a3cb3937117ab8e669897dec624a1c1ec8c8bfd4e50387d2b43")})
 right: Err(Unauthorized)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::artifacts::tests::a_valid_binding_without_actual_script_allow_still_cannot_open

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 191 filtered out; finished in 0.02s

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
warning: unused import: `registration::Allow`
  --> crates/server/src/runtime/artifacts/mod.rs:18:5
   |
18 |     registration::Allow,
   |     ^^^^^^^^^^^^^^^^^^^
   |
   = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib test) generated 1 warning (run `cargo fix --lib -p sodashitsu-server --tests` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.48s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/dab6cc7e3b972dcb/out/sodashitsu_server-dab6cc7e3b972dcb)
error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### policy
```text

running 1 test
test runtime::artifacts::tests::global_script_off_rejects_new_opens_and_reclaims_current_entries ... FAILED

failures:

---- runtime::artifacts::tests::global_script_off_rejects_new_opens_and_reclaims_current_entries stdout ----

thread 'runtime::artifacts::tests::global_script_off_rejects_new_opens_and_reclaims_current_entries' (861285) panicked at crates/server/src/runtime/artifacts/tests.rs:340:5:
assertion failed: f.open().await.is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::artifacts::tests::global_script_off_rejects_new_opens_and_reclaims_current_entries

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 191 filtered out; finished in 0.02s

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.51s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/dab6cc7e3b972dcb/out/sodashitsu_server-dab6cc7e3b972dcb)
error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### close-owner
```text

running 1 test
test runtime::artifacts::tests::actual_run_binding_and_selected_file_open_with_owner_only_close ... FAILED

failures:

---- runtime::artifacts::tests::actual_run_binding_and_selected_file_open_with_owner_only_close stdout ----

thread 'runtime::artifacts::tests::actual_run_binding_and_selected_file_open_with_owner_only_close' (861659) panicked at crates/server/src/runtime/artifacts/tests.rs:300:5:
assertion `left == right` failed
  left: 0
 right: 1
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::artifacts::tests::actual_run_binding_and_selected_file_open_with_owner_only_close

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 191 filtered out; finished in 0.02s

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.20s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/dab6cc7e3b972dcb/out/sodashitsu_server-dab6cc7e3b972dcb)
error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### run-quota
```text

running 1 test
test runtime::artifacts::tests::run_quota_and_rate_are_non_destructive_and_owner_close_releases_entries ... FAILED

failures:

---- runtime::artifacts::tests::run_quota_and_rate_are_non_destructive_and_owner_close_releases_entries stdout ----

thread 'runtime::artifacts::tests::run_quota_and_rate_are_non_destructive_and_owner_close_releases_entries' (862093) panicked at crates/server/src/runtime/artifacts/tests.rs:369:5:
assertion `left == right` failed
  left: Ok(Object {"expires_in_ms": Number(900000), "path": String("/display-artifacts/86a1a9e338ac82457a65908277564368b773317cf311c8474c1c3b5f6c08e7ef"), "token": String("86a1a9e338ac82457a65908277564368b773317cf311c8474c1c3b5f6c08e7ef")})
 right: Err(Busy)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::artifacts::tests::run_quota_and_rate_are_non_destructive_and_owner_close_releases_entries

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 191 filtered out; finished in 0.02s

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
warning: unused variable: `owner_count`
  --> crates/server/src/runtime/artifacts/open.rs:88:17
   |
88 |             let owner_count = state
   |                 ^^^^^^^^^^^ help: if this is intentional, prefix it with an underscore: `_owner_count`
   |
   = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib test) generated 1 warning (run `cargo fix --lib -p sodashitsu-server --tests` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 5.45s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/dab6cc7e3b972dcb/out/sodashitsu_server-dab6cc7e3b972dcb)
error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T1最終のscoped検証
actual artifact runtime16 passed／0 failed／176 filtered（filteredはpassに数えない）。別Source/Hub回帰21 passed／0 failed／171 filtered、両コマンドは異なるtest群。Core36は不変更の前子の証拠を再利用し加算しない。6負対照後に16を再PASS、workspace fmt check PASS。T1のlib checkではEntry.file/kindのdead_code警告が残るが、T2 HTTP consumerで使用する凍結されたproducer fieldであり、final clippyは接続後に通す。抑制attributeは足さない。HTTP／CSP／SDK／servedは未結合。
