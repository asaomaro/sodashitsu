# テスト結果: 02-api current登録編集の認可・target・所有・HTTP consumer

## 実行したもの
- T1 private model4件+公開model10件成功。T2 lib35+controller_files9+controller_model10+controller_registration5+controller_runtime19=78件成功。
- T3 `cargo test -p sodashitsu-server --lib runtime::extensions::`: owner/journal17 passed / 0 failed。
- T5最終 `SODA_TEST_EXTENSION_BIN=... cargo test --locked -p sodashitsu-server --features test-support --test extension_registrations --test extension_controls --test extension_runtime`: 新登録10+既存control7+既存runtime6=23 passed / 0 failed / 0 skipped。実Rust fixtureは同repoでbuild、Node fixtureは現在sourceと実Node実行ファイルを使う。
- server+sodactl all-target/all-feature clippy、workspace fmt、server auth-only feature成功。同じsuiteの途中実行は累積件数に足さない。各段階の実コマンドと出力はt1–t5*.txt。
- 修正/保護の負対照はread無publish/本文前auth/native raw JSON/canonical UUIDを1点ずつ外し、実buildで指定失敗→source bytes/SHA厳密復元→再build正対照成功。負対照は他のedit/build/test/reviewerと排他で実行。

## 受け入れ基準ごとの判定（子scope）
- AC1: pass。実HTTPのuser/project/current/missing/invalid/unsafe、ready8field/opaque version、canonical64KiB文書のenvelope>64KiB読取、read無publish/無初期化。unreadableの固定分岐はcurrent store/読解の範囲で、同uidの実OSアクセス不能を全hostで強制していない。
- AC2: pass。実Rust/NodeをHTTPで追加・置換・削除、他Entry/順とrun保持、通常server restart後の再利用を確認。最後空文書とpureモデル境界は01-storeの契約も結合。
- AC3: pass。source version古値、manual変更、同ID重複・target変更・scope/ID違反、不正現在schema/symlink/permissionを拒否。01-store/純model/実storeでidentity/同token競合/新規file出現を確認済み。
- AC4: pass。2project rootの未承認→承認→new digest pending→削除と実run回収、別root/run/承認fileの保持。file保存失敗でも対象runが一時停止/再起動し得ることをcore実file/processで確認。
- AC5: pass。native raw JSONのnested duplicate/UTF8/不正Unicode/nonfinite/depth/node、current Entry/Docのscope/field/ID/byte制限。編集本文>8KiB成功、128KiB超拒否、他入口8KiB維持。
- AC6: pass。実Cookie/native WS/same-session grantと未認証/偽/foreign/closed/duplicate header/Host/Origin/query/任意root/pathを拒否。本文未送信の131072byte Content-Lengthで2秒以内の拒否を確認し、5秒のbody待機前に認証することを観測。workspace UUIDは現在の小文字完全nonnil表記だけで、短縮/URN/大文字を正規化しない。
- AC7: pass。実cooperative lock保留中にHTTP応答を読まず実WSを閉じてもaccepted同IDが完了、別intent busy、timeout/effect none/foreign lock保持、停止のhonest ShutdownIncomplete→worker settlement後lease再利用、再起動404を未実行と推測しない。Host queue8/結果32/TTL/session/domain/Starting未知はactor/unitでも確認。
- AC8: 子scopeのpass。既存management/runtime回帰、静的検証と負対照を通過。committed外部scope smokeとfresh子reviewは以下へ追記し、全18smoke/既存Vue40/親全8ACの最終結合は親へ残す。

## 失敗の証跡
coding中の失敗と負対照の生出力。正式test差し戻しとは区別する。

### t1-clippy.txt

```text
$ cargo clippy -p sodashitsu-extension-host -p sodashitsu-server --all-targets --all-features -- -D warnings
    Checking sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
error: this `if` statement can be collapsed
  --> crates/extension-host/src/controller/registration.rs:29:9
   |
29 | /         if let Self::Project { workspace_id } = self {
30 | |             if !is_uuid(workspace_id) {
31 | |                 return Err(Error::Scope);
32 | |             }
33 | |         }
   | |_________^
   |
   = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#collapsible_if
   = note: `-D clippy::collapsible-if` implied by `-D warnings`
   = help: to override `-D warnings` add `#[allow(clippy::collapsible_if)]`
help: collapse nested if block
   |
29 ~         if let Self::Project { workspace_id } = self
30 ~             && !is_uuid(workspace_id) {
31 |                 return Err(Error::Scope);
32 ~             }
   |

error: could not compile `sodashitsu-extension-host` (lib) due to 1 previous error
warning: build failed, waiting for other jobs to finish...
error: could not compile `sodashitsu-extension-host` (lib test) due to 1 previous error
```

### t2-first.txt

```text
$ cargo check -p sodashitsu-extension-host --all-features
    Checking sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
error[E0425]: cannot find value `prune_root` in this scope
   --> crates/extension-host/src/controller/actions.rs:238:13
    |
238 |             prune_root.map_or(WriteCondition::Control, WriteCondition::PruneRoot),
    |             ^^^^^^^^^^ not found in this scope

For more information about this error, try `rustc --explain E0425`.
error: could not compile `sodashitsu-extension-host` (lib) due to 1 previous error
```

### t2-registration.txt

```text
$ cargo test -p sodashitsu-extension-host --all-features --test controller_registration
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
error: The runtime flavor `multi_thread` requires the `rt-multi-thread` feature.
   --> crates/extension-host/tests/controller_registration.rs:204:1
    |
204 | #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    |
    = note: this error originates in the attribute macro `tokio::test` (in Nightly builds, run with -Z macro-backtrace for more info)

error: The runtime flavor `multi_thread` requires the `rt-multi-thread` feature.
   --> crates/extension-host/tests/controller_registration.rs:266:1
    |
266 | #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    |
    = note: this error originates in the attribute macro `tokio::test` (in Nightly builds, run with -Z macro-backtrace for more info)

error: The runtime flavor `multi_thread` requires the `rt-multi-thread` feature.
   --> crates/extension-host/tests/controller_registration.rs:302:1
    |
302 | #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    |
    = note: this error originates in the attribute macro `tokio::test` (in Nightly builds, run with -Z macro-backtrace for more info)

error: The runtime flavor `multi_thread` requires the `rt-multi-thread` feature.
   --> crates/extension-host/tests/controller_registration.rs:383:1
    |
383 | #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    |
    = note: this error originates in the attribute macro `tokio::test` (in Nightly builds, run with -Z macro-backtrace for more info)

error: could not compile `sodashitsu-extension-host` (test "controller_registration") due to 4 previous errors
warning: build failed, waiting for other jobs to finish...
```

### t3-owner.txt

```text
$ cargo test -p sodashitsu-server --lib runtime::extensions::
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
error[E0599]: no associated function or constant named `new_v4` found for struct `uuid::Uuid` in the current scope
   --> crates/server/src/runtime/extensions/tests/registration.rs:192:20
    |
192 |     let id = Uuid::new_v4();
    |                    ^^^^^^ associated function or constant not found in `uuid::Uuid`
    |
note: if you're trying to build a new `uuid::Uuid` consider using one of the following associated functions:
      uuid::builder::<impl uuid::Uuid>::nil
      uuid::builder::<impl uuid::Uuid>::max
      uuid::builder::<impl uuid::Uuid>::from_fields
      uuid::builder::<impl uuid::Uuid>::from_fields_le
      and 10 others
   --> /home/asaomaro/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/uuid-1.29.2/src/builder.rs:72:5
    |
 72 |     pub const fn nil() -> Self {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^
...
 98 |     pub const fn max() -> Self {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^
...
122 |     pub const fn from_fields(d1: u32, d2: u16, d3: u16, d4: &[u8; 8]) -> Uuid {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
...
168 |     pub const fn from_fields_le(d1: u32, d2: u16, d3: u16, d4: &[u8; 8]) -> Uuid {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

error[E0599]: no associated function or constant named `new_v4` found for struct `uuid::Uuid` in the current scope
   --> crates/server/src/runtime/extensions/tests/registration.rs:223:25
    |
223 |     let foreign = Uuid::new_v4();
    |                         ^^^^^^ associated function or constant not found in `uuid::Uuid`
    |
note: if you're trying to build a new `uuid::Uuid` consider using one of the following associated functions:
      uuid::builder::<impl uuid::Uuid>::nil
      uuid::builder::<impl uuid::Uuid>::max
      uuid::builder::<impl uuid::Uuid>::from_fields
      uuid::builder::<impl uuid::Uuid>::from_fields_le
      and 10 others
   --> /home/asaomaro/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/uuid-1.29.2/src/builder.rs:72:5
    |
 72 |     pub const fn nil() -> Self {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^
...
 98 |     pub const fn max() -> Self {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^
...
122 |     pub const fn from_fields(d1: u32, d2: u16, d3: u16, d4: &[u8; 8]) -> Uuid {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
...
168 |     pub const fn from_fields_le(d1: u32, d2: u16, d3: u16, d4: &[u8; 8]) -> Uuid {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

error[E0599]: no associated function or constant named `new_v4` found for struct `uuid::Uuid` in the current scope
   --> crates/server/src/runtime/extensions/tests/registration.rs:241:25
    |
241 |     let invalid = Uuid::new_v4();
    |                         ^^^^^^ associated function or constant not found in `uuid::Uuid`
    |
note: if you're trying to build a new `uuid::Uuid` consider using one of the following associated functions:
      uuid::builder::<impl uuid::Uuid>::nil
      uuid::builder::<impl uuid::Uuid>::max
      uuid::builder::<impl uuid::Uuid>::from_fields
      uuid::builder::<impl uuid::Uuid>::from_fields_le
      and 10 others
   --> /home/asaomaro/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/uuid-1.29.2/src/builder.rs:72:5
    |
 72 |     pub const fn nil() -> Self {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^
...
 98 |     pub const fn max() -> Self {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^
...
122 |     pub const fn from_fields(d1: u32, d2: u16, d3: u16, d4: &[u8; 8]) -> Uuid {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
...
168 |     pub const fn from_fields_le(d1: u32, d2: u16, d3: u16, d4: &[u8; 8]) -> Uuid {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

error[E0599]: no associated function or constant named `new_v4` found for struct `uuid::Uuid` in the current scope
   --> crates/server/src/runtime/extensions/tests/registration.rs:258:27
    |
258 |     let closed_id = Uuid::new_v4();
    |                           ^^^^^^ associated function or constant not found in `uuid::Uuid`
    |
note: if you're trying to build a new `uuid::Uuid` consider using one of the following associated functions:
      uuid::builder::<impl uuid::Uuid>::nil
      uuid::builder::<impl uuid::Uuid>::max
      uuid::builder::<impl uuid::Uuid>::from_fields
      uuid::builder::<impl uuid::Uuid>::from_fields_le
      and 10 others
   --> /home/asaomaro/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/uuid-1.29.2/src/builder.rs:72:5
    |
 72 |     pub const fn nil() -> Self {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^
...
 98 |     pub const fn max() -> Self {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^
...
122 |     pub const fn from_fields(d1: u32, d2: u16, d3: u16, d4: &[u8; 8]) -> Uuid {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
...
168 |     pub const fn from_fields_le(d1: u32, d2: u16, d3: u16, d4: &[u8; 8]) -> Uuid {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

error[E0599]: no method named `disconnect` found for struct `ClientLease` in the current scope
   --> crates/server/src/runtime/extensions/tests/registration.rs:265:17
    |
265 |     h.leases[0].disconnect();
    |                 ^^^^^^^^^^ method not found in `ClientLease`
    |
   ::: crates/server/src/runtime/lifecycle.rs:188:1
    |
188 | pub(super) struct ClientLease {
    | ----------------------------- method `disconnect` not found for this struct

error[E0599]: no associated function or constant named `new_v4` found for struct `uuid::Uuid` in the current scope
   --> crates/server/src/runtime/extensions/tests/registration.rs:337:20
    |
337 |     let id = Uuid::new_v4();
    |                    ^^^^^^ associated function or constant not found in `uuid::Uuid`
    |
note: if you're trying to build a new `uuid::Uuid` consider using one of the following associated functions:
      uuid::builder::<impl uuid::Uuid>::nil
      uuid::builder::<impl uuid::Uuid>::max
      uuid::builder::<impl uuid::Uuid>::from_fields
      uuid::builder::<impl uuid::Uuid>::from_fields_le
      and 10 others
   --> /home/asaomaro/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/uuid-1.29.2/src/builder.rs:72:5
    |
 72 |     pub const fn nil() -> Self {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^
...
 98 |     pub const fn max() -> Self {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^
...
122 |     pub const fn from_fields(d1: u32, d2: u16, d3: u16, d4: &[u8; 8]) -> Uuid {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
...
168 |     pub const fn from_fields_le(d1: u32, d2: u16, d3: u16, d4: &[u8; 8]) -> Uuid {
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

For more information about this error, try `rustc --explain E0599`.
error: could not compile `sodashitsu-server` (lib test) due to 6 previous errors
```

### t3-owner-positive.txt

```text
$ cargo test -p sodashitsu-server --lib runtime::extensions::
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 8.04s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/82b7ef18a5207898/out/sodashitsu_server-82b7ef18a5207898)

running 17 tests
test runtime::extensions::journal::tests::persistence_errors_keep_replaced_unknown_and_cleanup_information ... ok
test runtime::extensions::journal::tests::registration_condition_errors_keep_effect_and_cleanup_information ... ok
test runtime::extensions::journal::tests::queued_intents_are_session_bound_and_duplicate_ids_never_retarget ... ok
test runtime::extensions::journal::tests::capacity_preserves_in_progress_and_evicts_only_old_terminal_results ... ok
test runtime::extensions::journal::tests::registration_metadata_is_bounded_and_results_are_separate_domains_with_shared_capacity ... ok
test runtime::extensions::journal::tests::retention_expires_terminal_results_but_never_turns_an_interrupted_start_into_rejection ... ok
test runtime::extensions::tests::domain_snapshot_preserves_ids_and_native_fields ... ok
test runtime::extensions::tests::stop_notification_keeps_polled_management_future_until_actual_completion ... ok
test runtime::extensions::tests::extension_owner_failure_still_finishes_auth_and_releases_server_lease ... ok
test runtime::extensions::tests::registration::registered_owner_edits_keep_known_results_and_hide_them_from_other_sessions_and_domains ... FAILED
test runtime::extensions::tests::registration::registration_read_never_publishes_a_new_unnotified_domain_snapshot ... FAILED
test runtime::extensions::tests::aborted_owner_transfers_lease_until_actual_blocking_io_finishes ... ok
test runtime::extensions::tests::empty_registry_starts_no_children_and_releases_lease_after_shutdown ... ok
test runtime::extensions::tests::controls::queued_changes_keep_session_binding_and_a_full_queue_does_not_create_a_record ... ok
test runtime::extensions::tests::management_queue_is_bounded_and_rechecks_revoked_credentials_at_dequeue ... ok
test runtime::extensions::tests::registration::full_owner_queue_never_reserves_an_unaccepted_registration_intent ... ok
test runtime::extensions::tests::shutdown_deadline_does_not_abandon_late_io_and_auth_lease_cleanup ... ok

failures:

---- runtime::extensions::tests::registration::registered_owner_edits_keep_known_results_and_hide_them_from_other_sessions_and_domains stdout ----

thread 'runtime::extensions::tests::registration::registered_owner_edits_keep_known_results_and_hide_them_from_other_sessions_and_domains' (3754225) panicked at crates/server/src/runtime/extensions/tests/registration.rs:132:14:
called `Result::unwrap()` on an `Err` value: Busy

---- runtime::extensions::tests::registration::registration_read_never_publishes_a_new_unnotified_domain_snapshot stdout ----

thread 'runtime::extensions::tests::registration::registration_read_never_publishes_a_new_unnotified_domain_snapshot' (3754231) panicked at crates/server/src/runtime/extensions/tests/registration.rs:132:14:
called `Result::unwrap()` on an `Err` value: Busy
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::extensions::tests::registration::registered_owner_edits_keep_known_results_and_hide_them_from_other_sessions_and_domains
    runtime::extensions::tests::registration::registration_read_never_publishes_a_new_unnotified_domain_snapshot

test result: FAILED. 15 passed; 2 failed; 0 ignored; 0 measured; 25 filtered out; finished in 10.04s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### t3-owner-retry.txt

```text
$ cargo test -p sodashitsu-server --lib runtime::extensions::tests::registration::
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.34s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/82b7ef18a5207898/out/sodashitsu_server-82b7ef18a5207898)

running 3 tests
test runtime::extensions::tests::registration::registration_read_never_publishes_a_new_unnotified_domain_snapshot ... FAILED
test runtime::extensions::tests::registration::registered_owner_edits_keep_known_results_and_hide_them_from_other_sessions_and_domains ... ok
test runtime::extensions::tests::registration::full_owner_queue_never_reserves_an_unaccepted_registration_intent ... ok

failures:

---- runtime::extensions::tests::registration::registration_read_never_publishes_a_new_unnotified_domain_snapshot stdout ----

thread 'runtime::extensions::tests::registration::registration_read_never_publishes_a_new_unnotified_domain_snapshot' (3756538) panicked at crates/server/src/runtime/extensions/tests/registration.rs:314:67:
called `Result::unwrap()` on an `Err` value: TargetUnavailable
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::extensions::tests::registration::registration_read_never_publishes_a_new_unnotified_domain_snapshot

test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 39 filtered out; finished in 2.02s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### registration-read-negative.txt

```text
$ python3 negative-registration-read.py (fix-only reverted actual build/test)
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.17s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/82b7ef18a5207898/out/sodashitsu_server-82b7ef18a5207898)

running 1 test

thread 'runtime::extensions::tests::registration::registration_read_never_publishes_a_new_unnotified_domain_snapshot' (3763269) panicked at crates/server/src/runtime/extensions/tests/registration.rs:338:5:
registration read published the unnotified workspace
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::extensions::tests::registration::registration_read_never_publishes_a_new_unnotified_domain_snapshot ... FAILED

failures:

failures:
    runtime::extensions::tests::registration::registration_read_never_publishes_a_new_unnotified_domain_snapshot

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 41 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### t4-peers.txt

```text
$ SODA_TEST_EXTENSION_BIN=... cargo test -p sodashitsu-server --features test-support --test extension_registrations
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.64s
     Running tests/extension_registrations.rs (target/debug/build/sodashitsu-server/38883dcc99dd8bcd/out/extension_registrations-38883dcc99dd8bcd)

running 7 tests
test known_project_targets_need_approval_after_content_changes_and_keep_other_roots_running ... FAILED
test only_explicit_edit_accepts_large_input_and_read_response_has_its_own_budget ... ok
test current_file_diagnostics_never_infer_a_repair_or_overwrite_invalid_sources ... ok
test large_body_authentication_and_live_same_session_grant_are_checked_before_collection ... ok
test authenticated_current_read_edit_conflicts_and_restart_preserve_other_entries ... ok
test raw_current_json_and_target_shapes_are_rejected_without_saving ... ok
test real_rust_and_node_registrations_can_be_saved_replaced_restarted_and_removed ... ok

failures:

---- known_project_targets_need_approval_after_content_changes_and_keep_other_roots_running stdout ----

thread 'known_project_targets_need_approval_after_content_changes_and_keep_other_roots_running' (3810230) panicked at crates/server/tests/extension_registrations.rs:948:9:
{"pane_id":"743b668e-be08-4051-9078-5714c20ea908","tab_id":"f46a881d-ac85-4419-82b2-ea013b02d462","workspace_id":"bea576d5-3b65-476f-b740-73791b39cf9f"}
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    known_project_targets_need_approval_after_content_changes_and_keep_other_roots_running

test result: FAILED. 6 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.58s

error: test failed, to rerun pass `-p sodashitsu-server --test extension_registrations`
```

### t4-clippy.txt

```text
$ cargo clippy -p sodashitsu-server -p sodactl --all-targets --all-features -- -D warnings
    Checking sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
error: this looks like an `else if` but the `else` is missing
   --> crates/server/tests/extension_registrations.rs:921:339
    |
921 | ...){tokio::time::sleep(Duration::from_millis(5)).await;continue;}if value["status"]=="rejected"&&value["error"]=="busy"{break;}ret...
    |                                                                   ^
    |
    = note: to remove this lint, add the missing `else` or add a new line before the second `if`
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#possible_missing_else
    = note: `-D clippy::possible-missing-else` implied by `-D warnings`
    = help: to override `-D warnings` add `#[allow(clippy::possible_missing_else)]`

error: could not compile `sodashitsu-server` (test "extension_registrations") due to 1 previous error
warning: build failed, waiting for other jobs to finish...
```

### http-preauth-negative.txt

```text
$ python3 negative-registration-http.py (only pre-body auth reverted actual build/test)
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.17s
     Running tests/extension_registrations.rs (target/debug/build/sodashitsu-server/38883dcc99dd8bcd/out/extension_registrations-38883dcc99dd8bcd)

running 1 test

thread 'large_body_authentication_and_live_same_session_grant_are_checked_before_collection' (3814526) panicked at crates/server/tests/extension_registrations.rs:516:6:
rejection must precede reading the missing body (5s deadline): Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test large_body_authentication_and_live_same_session_grant_are_checked_before_collection ... FAILED

failures:

failures:
    large_body_authentication_and_live_same_session_grant_are_checked_before_collection

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 2.05s

error: test failed, to rerun pass `-p sodashitsu-server --test extension_registrations`
```

### http-raw-json-negative.txt

```text
$ python3 negative-registration-http.py (only raw JSON guard reverted actual build/test)
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
warning: unused imports: `Limits` and `self as native`
  --> crates/server/src/runtime/http/registrations.rs:13:33
   |
13 | use sodashitsu_protocol::json::{self as native, Limits};
   |                                 ^^^^^^^^^^^^^^  ^^^^^^
   |
   = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib) generated 1 warning (run `cargo fix --lib -p sodashitsu-server` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.93s
     Running tests/extension_registrations.rs (target/debug/build/sodashitsu-server/38883dcc99dd8bcd/out/extension_registrations-38883dcc99dd8bcd)

running 1 test

thread 'raw_current_json_and_target_shapes_are_rejected_without_saving' (3816339) panicked at crates/server/tests/extension_registrations.rs:346:9:
assertion `left == right` failed
  left: 200
 right: 400
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test raw_current_json_and_target_shapes_are_rejected_without_saving ... FAILED

failures:

failures:
    raw_current_json_and_target_shapes_are_rejected_without_saving

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.38s

error: test failed, to rerun pass `-p sodashitsu-server --test extension_registrations`
```

### t5-uuid-first.txt

```text
$ cargo test --locked -p sodashitsu-server --features test-support --test extension_registrations raw_current_json_and_target_shapes
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.60s
     Running tests/extension_registrations.rs (target/debug/build/sodashitsu-server/38883dcc99dd8bcd/out/extension_registrations-38883dcc99dd8bcd)

running 1 test
test raw_current_json_and_target_shapes_are_rejected_without_saving ... FAILED

failures:

---- raw_current_json_and_target_shapes_are_rejected_without_saving stdout ----

thread 'raw_current_json_and_target_shapes_are_rejected_without_saving' (3844923) panicked at crates/server/tests/extension_registrations.rs:268:9:
assertion `left == right` failed
  left: 404
 right: 400
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    raw_current_json_and_target_shapes_are_rejected_without_saving

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.11s

error: test failed, to rerun pass `-p sodashitsu-server --test extension_registrations`
```

### registration-uuid-negative.txt

```text
$ python3 negative-registration-uuid.py (only UUID field guard reverted actual build/test)
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
warning: function `canonical_workspace_id` is never used
  --> crates/server/src/runtime/extensions/registration.rs:27:4
   |
27 | fn canonical_workspace_id<'de, D: serde::Deserializer<'de>>(
   |    ^^^^^^^^^^^^^^^^^^^^^^
   |
   = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.62s
     Running tests/extension_registrations.rs (target/debug/build/sodashitsu-server/38883dcc99dd8bcd/out/extension_registrations-38883dcc99dd8bcd)

running 1 test

thread 'raw_current_json_and_target_shapes_are_rejected_without_saving' (3851129) panicked at crates/server/tests/extension_registrations.rs:268:9:
assertion `left == right` failed
  left: 404
 right: 400
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test raw_current_json_and_target_shapes_are_rejected_without_saving ... FAILED

failures:

failures:
    raw_current_json_and_target_shapes_are_rejected_without_saving

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.11s

error: test failed, to rerun pass `-p sodashitsu-server --test extension_registrations`
```

## 起動確認（smoke）
新しい表面は既存 `./scripts/smoke --extensions` に恒久suiteとして追加した。正式testではcommitted外部worktree・独立Cargo targetでこの子scopeのaidev smokeを実行し、生出力・head/config SHA/bytes厳密復元・clean状態をここへ追記する。全18本を子で重複実行しない。

## 未検証の穴（skip / 環境不足）
- 親で全18smokeと既存Vue40browser、01/02契約・親8AC・fresh全体reviewを結合する。新UI editorは本parentの対象外で後続leaf。package/SDK/業務service/残サービス/desktop/mediaはnative親の未完了scope。
- 新規file/childの公開はGNU Linux backendだけ。現在host以外のOS/backendと正式PSS/CPU/latencyはnative親T11へ残す。current integrationはGNU Linuxでskipなし。
- 同uidでのread不可をroot hostでも強制するOS permission試験は行っていない。unreadable分類はstore固定分岐の読解に依拠する。実invalid/unsafe/競合/lock期限は実fileで検証。
- 開始済み非中断syscall自体を止められるという保証はしない。configのCOMMITTING中の所有/cleanup/settlementは01-storeの実file gate、product owner/drainは既存blocked IO/停止試験と同じshared pool/worker/WriteTicketの接続を親で照合する。新HTTP固有の保留IOは実協調lock待機で確認。
- OS sandbox、既存fileに対する無協調same-OS-userの完全CAS、fsync durabilityは保証外。404/切断/record消失を未実行の証拠にせず自動replayしない。

## 正式test R1: 外部release smoke失敗

同commit `ee892d3766d0758f4efe834b15fc4fefcbb4cfdc`、clean外部worktree/独立targetの--extensionsで、64KiB文書read後のshutdownがShutdownIncompleteになった。失敗を合格にせずcodingへ差し戻す。configのbytes/SHA92347911751e323885a7b0bab2dc8e9c46150cd0847d51108dddf620907059e2はfinallyで厳密復元済み。

```text
$ python3 external-smoke-driver.py ee892d3766d0758f4efe834b15fc4fefcbb4cfdc
smoke: 20261115-native-extension-registration-edit/02-api
note: 起動確認は work 全体の性質なので、記録は親 20261115-native-extension-registration-edit に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --extensions

running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.10s


running 10 tests
only_explicit_edit_accepts_large_input_and_read_response_has_its_own_budget --- FAILED
.........
failures:

---- only_explicit_edit_accepts_large_input_and_read_response_has_its_own_budget stdout ----

thread 'only_explicit_edit_accepts_large_input_and_read_response_has_its_own_budget' (3902615) panicked at crates/server/tests/extension_registrations.rs:480:29:
called `Result::unwrap()` on an `Err` value: ShutdownIncomplete
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    only_explicit_edit_accepts_large_input_and_read_response_has_its_own_budget

test result: FAILED. 9 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.31s

error: test failed, to rerun pass `-p sodashitsu-server --test extension_registrations`
smoke: fail (exit 101)
```

### 診断と修正の根拠

単体release再実行は成功したが、並行する登録suiteで診断を付けて再実行すると、clientはdrainedでもTCP枠が63/64のまま停止を即断していた。diagnostic sourceはfinallyでbytes/SHA厳密復元し、外部worktree cleanを確認した。

```text
$ python3 diagnose-release-stop.py
   Compiling sodashitsu-server v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/server)
    Finished `release` profile [optimized] target(s) in 27.13s
     Running tests/extension_registrations.rs (target/release/build/sodashitsu-server/af28caf808695b61/out/extension_registrations-af28caf808695b61)

running 10 tests
STOP-DIAG extension report complete=true write=true
STOP-DIAG extensions ShutdownIncomplete
test stop_cancels_a_pending_registration_before_lease_reuse_and_restart_never_replays_it ... ok
test only_explicit_edit_accepts_large_input_and_read_response_has_its_own_budget ... ok
test current_file_diagnostics_never_infer_a_repair_or_overwrite_invalid_sources ... ok
test large_body_authentication_and_live_same_session_grant_are_checked_before_collection ... ok
test accepted_registration_survives_an_unread_reply_and_closed_screen_until_io_finishes ... ok
STOP-DIAG resource slots=63 handshakes=8

thread 'authenticated_current_read_edit_conflicts_and_restart_preserve_other_entries' (3915050) panicked at crates/server/tests/extension_registrations.rs:228:37:
called `Result::unwrap()` on an `Err` value: ShutdownIncomplete
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test authenticated_current_read_edit_conflicts_and_restart_preserve_other_entries ... FAILED
test raw_current_json_and_target_shapes_are_rejected_without_saving ... ok
test registration_lock_deadline_settles_without_deleting_the_foreign_lock_or_replaying ... ok
test known_project_targets_need_approval_after_content_changes_and_keep_other_roots_running ... ok
test real_rust_and_node_registrations_can_be_saved_replaced_restarted_and_removed ... ok

failures:

failures:
    authenticated_current_read_edit_conflicts_and_restart_preserve_other_entries

test result: FAILED. 9 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.23s

error: test failed, to rerun pass `-p sodashitsu-server --test extension_registrations`
```

修正はTCP/TLS枠の返却を実際に待ち、他cleanup結果のerror伝播前にも資源待ちを行う。実TCP socketとhandshake permitを保持する回帰で、単なる観測値チェックへ戻すと失敗した。

```text
$ python3 negative-stop-resource-wait.py (fix-only rebuilt negative)
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.67s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/a0091c6006182c0d/out/sodashitsu_server-a0091c6006182c0d)

running 1 test

thread 'runtime::transport::tests::shutdown_waits_for_actual_tcp_and_handshake_permits_after_clients_are_drained' (3923374) panicked at crates/server/src/runtime/transport.rs:218:9:
shutdown returned before the actual TCP resource dropped
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test runtime::transport::tests::shutdown_waits_for_actual_tcp_and_handshake_permits_after_clients_are_drained ... FAILED

failures:

failures:
    runtime::transport::tests::shutdown_waits_for_actual_tcp_and_handshake_permits_after_clients_are_drained

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 42 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

```text
$ rebuilt restored positive
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.68s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/a0091c6006182c0d/out/sodashitsu_server-a0091c6006182c0d)

running 1 test
test runtime::transport::tests::shutdown_waits_for_actual_tcp_and_handshake_permits_after_clients_are_drained ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 42 filtered out; finished in 0.04s

```

### 正式test R1の修正後検証

共通transportへ手を入れたためサーバー全体を実行し、120 passed / 0 failed / 0 skipped。新private unit43、auth/HTTP/TLS/PTY/stream/topology・拡張の実試験を含む。旧codeの無変更全体再実行ではなく、この停止修正の影響確認。生出力はstop-server-tests.txt、clippy/fmtも成功。TaskT5/cross修正R2は指摘0。正式外部smokeを修正commitで再実行する。

## 正式test R2: 修正commitの外部release smoke成功

product commit `8beff229e93f090dcbe72626e74e62b3876cb585` のclean外部worktree/独立Cargo targetで、拡張current APIの23件（control7/registration10/runtime6）が成功。親metricsに刻まれる子scope1本であり、親の全18smokeを通したという主張ではない。configは元bytesとSHA92347911751e323885a7b0bab2dc8e9c46150cd0847d51108dddf620907059e2へfinallyで厳密復元。external-env.jsonのhead/cleanを確認。

```text
$ python3 external-smoke-driver.py 8beff229e93f090dcbe72626e74e62b3876cb585
smoke: 20261115-native-extension-registration-edit/02-api
note: 起動確認は work 全体の性質なので、記録は親 20261115-native-extension-registration-edit に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --extensions

running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.10s


running 10 tests
..........
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.22s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.56s

smoke: pass (exit 0)
02-api extensions smoke passed in committed external worktree; config bytes/SHA restored; worktree clean
```

現在codeの独立suite数はcore78 + server全120 = 198件成功（同じ試験の途中再実行を重複加算しない）。R1の失敗は上へ残し、失敗をskip/許容へ変えていない。
