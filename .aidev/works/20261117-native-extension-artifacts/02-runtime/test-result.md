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

## T2 HTTP／body scoped検証
artifact23 unique passed／0 failed／176 filtered。新規7caseとT1の16case。内訳はactual Native HTTP1、direct actual Broker／Coreとbody契約6。実HTTPは通常の現Rust save/restartだけ（Node初回移行無し）、production採用contextを観測したservice producerと実routeを使用。bearer GET／HEADにcookie／偽ConnectionGrantを要求せず、Host／Origin／namespace／405／metadata409→404を確認。実Rust／Node SDK NDJSON／served GUIは03／親へ残す。5MiB超の全byteを64KiBずつ照合、4stream／idle／15秒最大寿命、HEAD非同期後・chunk確定前の失効を検証。23再PASS後、focus／active tabを既存label caseへ実入力として追加（新case数へ加算しない）。
初回native HTTP fixtureのreqwestが暗号provider未指定で失敗したため、既存native試験と同じring provider導入をfixture内に明示した。製品fallbackは追加しない。server clippy全targets -D warningsとworkspace fmt checkはPASS。既存style lintだけの修正はD5へ記録。
T2の6一保護負対照は毎回実Rust rebuild／指定FAILED／finally exact source復元（t2-negative-restore.json）。最後の正23もPASS。T1＋T2で12有効負対照、Core9は別子の証拠として保持し加算しない。

### T2負対照 head-final
```text

running 1 test
test runtime::artifacts::tests::async_head_stat_rechecks_script_revocation_before_headers ... FAILED

failures:

---- runtime::artifacts::tests::async_head_stat_rechecks_script_revocation_before_headers stdout ----

thread 'runtime::artifacts::tests::async_head_stat_rechecks_script_revocation_before_headers' (942794) panicked at crates/server/src/runtime/artifacts/tests.rs:675:5:
assertion failed: caller.await.unwrap().is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::artifacts::tests::async_head_stat_rechecks_script_revocation_before_headers

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 198 filtered out; finished in 0.02s

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 8.67s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/dab6cc7e3b972dcb/out/sodashitsu_server-dab6cc7e3b972dcb)
error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T2負対照 chunk-final
```text

running 1 test
test runtime::artifacts::tests::final_chunk_admission_discards_bytes_after_a_project_round_trip ... FAILED

failures:

---- runtime::artifacts::tests::final_chunk_admission_discards_bytes_after_a_project_round_trip stdout ----

thread 'runtime::artifacts::tests::final_chunk_admission_discards_bytes_after_a_project_round_trip' (943251) panicked at crates/server/src/runtime/artifacts/tests.rs:888:5:
assertion failed: reader.await.unwrap().unwrap().is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::artifacts::tests::final_chunk_admission_discards_bytes_after_a_project_round_trip

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 198 filtered out; finished in 0.02s

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 6.45s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/dab6cc7e3b972dcb/out/sodashitsu_server-dab6cc7e3b972dcb)
error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T2負対照 stream-quota
```text

running 1 test
test runtime::artifacts::tests::four_streams_are_bounded_and_body_drop_or_idle_expiry_returns_the_slot ... FAILED

failures:

---- runtime::artifacts::tests::four_streams_are_bounded_and_body_drop_or_idle_expiry_returns_the_slot stdout ----

thread 'runtime::artifacts::tests::four_streams_are_bounded_and_body_drop_or_idle_expiry_returns_the_slot' (943699) panicked at crates/server/src/runtime/artifacts/tests.rs:687:5:
assertion failed: matches!(f.broker.head(token.clone()).await, Err(Error::Busy))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::artifacts::tests::four_streams_are_bounded_and_body_drop_or_idle_expiry_returns_the_slot

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 198 filtered out; finished in 0.02s

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 6.12s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/dab6cc7e3b972dcb/out/sodashitsu_server-dab6cc7e3b972dcb)
error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T2負対照 lifetime
```text

running 1 test
test runtime::artifacts::tests::large_file_is_read_in_bounded_chunks_with_an_absolute_stream_lifetime ... FAILED

failures:

---- runtime::artifacts::tests::large_file_is_read_in_bounded_chunks_with_an_absolute_stream_lifetime stdout ----

thread 'runtime::artifacts::tests::large_file_is_read_in_bounded_chunks_with_an_absolute_stream_lifetime' (944191) panicked at crates/server/src/runtime/artifacts/tests.rs:861:5:
assertion failed: stream.next().await.unwrap().is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::artifacts::tests::large_file_is_read_in_bounded_chunks_with_an_absolute_stream_lifetime

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 198 filtered out; finished in 0.08s

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 5.77s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/dab6cc7e3b972dcb/out/sodashitsu_server-dab6cc7e3b972dcb)
error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T2負対照 changed-status
```text

running 1 test
test runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file ... FAILED

failures:

---- runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file stdout ----

thread 'runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file' (944575) panicked at crates/server/src/runtime/artifacts/tests.rs:822:5:
assertion `left == right` failed
  left: 404
 right: 409
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 198 filtered out; finished in 2.06s

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.68s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/dab6cc7e3b972dcb/out/sodashitsu_server-dab6cc7e3b972dcb)
error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T2負対照 preflight
```text

running 1 test
test runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file ... FAILED

failures:

---- runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file stdout ----

thread 'runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file' (945271) panicked at crates/server/src/runtime/artifacts/tests.rs:780:5:
assertion `left == right` failed
  left: 413
 right: 405
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 198 filtered out; finished in 2.05s

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 6.31s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/dab6cc7e3b972dcb/out/sodashitsu_server-dab6cc7e3b972dcb)
error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T3隔離header／限定CSP
assets5（既存3＋追加2）と実native HTTP1 PASS。Hostの単一許可値／HTTP-HTTPS-IPv6整形、script frameのorigin＋artifact path限定、main／static維持、artifact成功／失敗のopaque sandbox／CSP／Permissions-Policy／noStore-noRef-nosniffを確認。6一保護負対照でactual rebuild／指定FAILED／finally exact bytes復元（t3-negative-restore.json）。T1〜T3の有効負対照18。Core9は別子の証拠で加算しない。
復元後、`cargo test -p sodashitsu-server --lib`は201 unique passed／0 failed／0 ignored／0 filtered、18.82秒。scopedと同caseの再実行を201へ加算しない。clippy全targets -D warningsとworkspace fmt checkもPASS。

### T3負対照 opaque
```text

running 1 test
test runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file ... FAILED

failures:

---- runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file stdout ----

thread 'runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file' (1024735) panicked at crates/server/src/runtime/artifacts/tests.rs:794:9:
assertion failed: csp.split(';').map(str::trim).any(|value| value == directive)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 200 filtered out; finished in 2.06s

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.64s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/dab6cc7e3b972dcb/out/sodashitsu_server-dab6cc7e3b972dcb)
error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3負対照 sandbox
```text

running 1 test
test runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file ... FAILED

failures:

---- runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file stdout ----

thread 'runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file' (1026048) panicked at crates/server/src/runtime/artifacts/tests.rs:794:9:
assertion failed: csp.split(';').map(str::trim).any(|value| value == directive)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 200 filtered out; finished in 2.05s

    Blocking waiting for file lock on package cache
    Blocking waiting for file lock on package cache
    Blocking waiting for file lock on package cache
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.63s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/dab6cc7e3b972dcb/out/sodashitsu_server-dab6cc7e3b972dcb)
error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3負対照 path
```text

running 1 test
test runtime::assets::tests::only_script_frame_gets_the_exact_validated_origin_artifact_path ... FAILED

failures:

---- runtime::assets::tests::only_script_frame_gets_the_exact_validated_origin_artifact_path stdout ----

thread 'runtime::assets::tests::only_script_frame_gets_the_exact_validated_origin_artifact_path' (1026721) panicked at crates/server/src/runtime/assets.rs:228:9:
assertion `left == right` failed
  left: Some("frame-src https://display.example:8443/")
 right: Some("frame-src https://display.example:8443/display-artifacts/")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::assets::tests::only_script_frame_gets_the_exact_validated_origin_artifact_path

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 200 filtered out; finished in 0.00s

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.96s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/dab6cc7e3b972dcb/out/sodashitsu_server-dab6cc7e3b972dcb)
error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3負対照 host
```text

running 1 test
test runtime::assets::tests::origin_interpolation_uses_only_a_single_allowed_host_and_current_scheme ... FAILED

failures:

---- runtime::assets::tests::origin_interpolation_uses_only_a_single_allowed_host_and_current_scheme stdout ----

thread 'runtime::assets::tests::origin_interpolation_uses_only_a_single_allowed_host_and_current_scheme' (1027534) panicked at crates/server/src/runtime/assets.rs:257:9:
assertion failed: script_origin(&access, &headers).is_none()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::assets::tests::origin_interpolation_uses_only_a_single_allowed_host_and_current_scheme

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 200 filtered out; finished in 0.00s

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 5.83s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/dab6cc7e3b972dcb/out/sodashitsu_server-dab6cc7e3b972dcb)
error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3負対照 errors
```text

running 1 test
test runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file ... FAILED

failures:

---- runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file stdout ----

thread 'runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file' (1028054) panicked at crates/server/src/runtime/artifacts/tests.rs:822:23:
no entry found for key "content-security-policy"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 200 filtered out; finished in 2.05s

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 6.77s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/dab6cc7e3b972dcb/out/sodashitsu_server-dab6cc7e3b972dcb)
error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3負対照 permissions
```text

running 1 test
test runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file ... FAILED

failures:

---- runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file stdout ----

thread 'runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file' (1028536) panicked at crates/server/src/runtime/artifacts/tests.rs:805:5:
assertion failed: head.headers()["permissions-policy"].to_str().unwrap().contains("clipboard-read=()")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::artifacts::tests::real_native_http_bearer_get_head_namespace_and_changed_file

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 200 filtered out; finished in 2.04s

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 4.16s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/dab6cc7e3b972dcb/out/sodashitsu_server-dab6cc7e3b972dcb)
error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## ブラウザの実測した非保証範囲
WebRTCはCSP directive付き／controlともloopback UDP到達。全ネットワーク遮断を201 PASSで保証しない。通常HTTP／WebSocket／frame／DOMの隔離と信頼したscript-htmlの既存境界に限定し、親D6／requirements明確化／docs/displayへ引継ぎ。
```text
{"browser":"153.0.8010.12","results":[{"policy":"webrtc-block","loopbackSTUNPackets":4,"constructorDenied":false},{"policy":"control","loopbackSTUNPackets":4,"constructorDenied":false}]}
```
