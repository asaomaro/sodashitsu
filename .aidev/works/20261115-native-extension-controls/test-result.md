# テスト結果: 画面からの拡張管理

## 実行したもの
- core controller 19件成功: `t1-core-19.txt`。all-workspace/all-target/all-feature check/clippyも実施。
- server `cargo test -p sodashitsu-server --features test-support` 104件成功: `t2-server-final.txt`。以後のWritePending→Busy分類修正は該当実HTTPのfix-only負対照/正対照とclippy/fmtで再検証（`pending-write-*.txt`、`t2-clippy-recheck.txt`）。不必要な104件の二重実行はしていない。
- frontend `pnpm --dir web test` 108件成功: `t5-unit.txt`。Vue build/型検査成功: `t5-build-final.txt`。
- root browserは既存27+初期追加4の31件一括成功（2.5分）、修正後は影響13件のみ成功（50.3秒）。前者` t4-browser-all-before-review-fixes.txt`、後者` t5-browser-final.txt`。最終全40件もcommitted外部smokeの`--web`で成功（2.9分、skip/failなし）。19+104+108+40=271 unique testsを確認した。
- タスク独立点検: T1 R1=0、T2 R1 should1/R2=0、T3 R1 must1/should1/R2=0、T4 R1 must1/should2/R2=0、T5 R1=0。cross R1=0。過去に修正した6件を最終review件数へ混入しない。

## 受け入れ基準ごとの判定
- AC1: pass — 実Rust/Node登録の一覧・全JSON・root・run/終了をHTTPとbrowser DOMで確認。
- AC2: pass — Logはpublishしない。read-only観測でrun不変、close/read abort、定期監視でfull JSONを再取得しない。
- AC3: pass — 実screen grantで有効/無効を保存し、通常restart後も復元。projectの有効化だけでは承認しない。
- AC4: pass — same-lock expected digest、別root/key/stale拒否、UIでdigest変更時に確認破棄。
- AC5: pass — project承認取消でscope/run失効と回収、通常restart後もpending。別projectの判断は不変。
- AC6: pass — 明示reload/restartと実peer run置換、busy分類、同一accepted操作の非再送。
- AC7: pass — 実WS同session/別session/偽ID/closed、Host/Origin/body/UUID/strict shape、NDJSON ext.approve unsupported。
- AC8: pass — callerのHTTP応答喪失/WS close/保留IO/shutdown/corrupt truth、journalのdup/cap/TTL/owner/effect、既知IDの再接続read。
- AC-I1: pass — showModal/close/Escape、未送信確認破棄、accepted UUID保持。
- AC-I2: pass — 全登録/ルート/許可/digestの確認と取消・確定、進行中/結果不明の区別。
- AC-I3: pass — 実browser keyboardのみでTab/Shift+Tab/Enter/Space/Escape→選択/log/確認/取消/確定。
- AC-I4: pass — 一覧の同keybutton/取消の元action/全closeのApp入口、対象消滅fallback、late replyのfocus非奪取。
- AC-I5: pass — 390px geometry・root screenshot目視、キー/ホイールの背面PTY非漏洩、既存workspace27browser維持。
- AC9: pass — committed外部18smoke・browser40件成功、config exact復元・外部clean確認。新規contextのfresh final R1指摘0件、全14AC成立。

## 失敗の証跡
開発中のcompile/fixture/実試験の失敗とfix-only負対照を、修正前に原ログへ保存した。以下は要約へ置換しない原出力。負対照は他のedit/build/test/reviewerと重ねず、source bytes/SHAを厳密復元し、Vue/Rust成果物を使う試験は両方再buildして正対照を確認した。

### t2-http-first-compile.txt

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
error[E0425]: cannot find type `ServerHandle` in this scope
  --> crates/server/tests/extension_runtime/peers.rs:31:24
   |
31 | async fn logs(server: &ServerHandle, cookie: &str, key: &str) -> Value {
   |                        ^^^^^^^^^^^^ not found in this scope

error[E0425]: cannot find type `ServerHandle` in this scope
  --> crates/server/tests/extension_runtime/peers.rs:44:28
   |
44 | async fn verified(server: &ServerHandle, cookie: &str, key: &str) -> Vec<Value> {
   |                            ^^^^^^^^^^^^ not found in this scope

error[E0425]: cannot find type `ServerHandle` in this scope
  --> crates/server/tests/extension_runtime/peers.rs:66:31
   |
66 | async fn changed_run(server: &ServerHandle, cookie: &str, key: &str, old: &str) -> String {
   |                               ^^^^^^^^^^^^ not found in this scope

error[E0425]: cannot find type `ServerHandle` in this scope
  --> crates/server/tests/extension_runtime/peers.rs:80:26
   |
80 | async fn reload(server: &ServerHandle, cookie: &str) {
   |                          ^^^^^^^^^^^^ not found in this scope

For more information about this error, try `rustc --explain E0425`.
error: could not compile `sodashitsu-server` (test "extension_runtime") due to 4 previous errors
warning: build failed, waiting for other jobs to finish...
```

### t2-journal-first-compile.txt

```text
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
error[E0425]: cannot find type `ChangeRequest` in this scope
   --> crates/server/src/runtime/extensions/journal.rs:139:54
    |
139 |     pub fn reserve(&self, secret: &Secret, request: &ChangeRequest) -> Result<()> {
    |                                                      ^^^^^^^^^^^^^ not found in this scope
    |
help: consider importing this struct through its public re-export
    |
  3 + use crate::runtime::extensions::ChangeRequest;
    |

error[E0425]: cannot find value `id` in this scope
   --> crates/server/src/runtime/extensions/journal.rs:142:34
    |
142 |         if records.contains_key(&id) {
    |                                  ^^ not found in this scope
    |
note: function `crate::runtime::extensions::journal::tests::id` exists but is inaccessible
   --> crates/server/src/runtime/extensions/journal.rs:240:5
    |
240 |     fn id(n: u128) -> Uuid {
    |     ^^^^^^^^^^^^^^^^^^^^^^ not accessible
help: consider importing this function
    |
  3 + use std::process::id;
    |

error[E0425]: cannot find value `id` in this scope
   --> crates/server/src/runtime/extensions/journal.rs:158:13
    |
158 |             id,
    |             ^^ not found in this scope
    |
note: function `crate::runtime::extensions::journal::tests::id` exists but is inaccessible
   --> crates/server/src/runtime/extensions/journal.rs:240:5
    |
240 |     fn id(n: u128) -> Uuid {
    |     ^^^^^^^^^^^^^^^^^^^^^^ not accessible
help: consider importing this function
    |
  3 + use std::process::id;
    |

error[E0425]: cannot find value `key` in this scope
   --> crates/server/src/runtime/extensions/journal.rs:161:22
    |
161 |                 key: key.to_owned(),
    |                      ^^^ not found in this scope

error[E0425]: cannot find value `digest` in this scope
   --> crates/server/src/runtime/extensions/journal.rs:162:25
    |
162 |                 digest: digest.to_hex(),
    |                         ^^^^^^ not found in this scope
    |
note: function `crate::runtime::extensions::journal::tests::digest` exists but is inaccessible
   --> crates/server/src/runtime/extensions/journal.rs:243:5
    |
243 |     fn digest() -> Digest {
    |     ^^^^^^^^^^^^^^^^^^^^^ not accessible

error[E0425]: cannot find value `change` in this scope
   --> crates/server/src/runtime/extensions/journal.rs:163:25
    |
163 |                 change: change,
    |                         ^^^^^^ not found in this scope

For more information about this error, try `rustc --explain E0425`.
error: could not compile `sodashitsu-server` (lib test) due to 6 previous errors
```

### t2-ws-subprotocol-failure.txt

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.61s
     Running tests/extension_controls.rs (target/debug/build/sodashitsu-server/0ba0de7e967c07d2/out/extension_controls-0ba0de7e967c07d2)

running 3 tests
test live_screen_changes_are_session_bound_digest_checked_recorded_and_persistent ... FAILED
test closed_foreign_and_forged_screens_cannot_write_or_read_other_sessions_results ... FAILED
test project_approval_deny_revoke_and_enable_never_grant_another_root ... FAILED

failures:

---- live_screen_changes_are_session_bound_digest_checked_recorded_and_persistent stdout ----

thread 'live_screen_changes_are_session_bound_digest_checked_recorded_and_persistent' (3249792) panicked at crates/server/tests/extension_controls.rs:29:75:
called `Result::unwrap()` on an `Err` value: Http(Response { status: 400, version: HTTP/1.1, headers: {"content-type": "application/json", "cache-control": "no-store", "connection": "close", "content-length": "36", "date": "Sun, 15 Nov 2026 18:52:51 GMT"}, body: Some([123, 34, 101, 114, 114, 111, 114, 34, 58, 123, 34, 99, 111, 100, 101, 34, 58, 34, 105, 110, 118, 97, 108, 105, 100, 95, 114, 101, 113, 117, 101, 115, 116, 34, 125, 125]) })
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- closed_foreign_and_forged_screens_cannot_write_or_read_other_sessions_results stdout ----

thread 'closed_foreign_and_forged_screens_cannot_write_or_read_other_sessions_results' (3249791) panicked at crates/server/tests/extension_controls.rs:29:75:
called `Result::unwrap()` on an `Err` value: Http(Response { status: 400, version: HTTP/1.1, headers: {"content-type": "application/json", "cache-control": "no-store", "connection": "close", "content-length": "36", "date": "Sun, 15 Nov 2026 18:52:51 GMT"}, body: Some([123, 34, 101, 114, 114, 111, 114, 34, 58, 123, 34, 99, 111, 100, 101, 34, 58, 34, 105, 110, 118, 97, 108, 105, 100, 95, 114, 101, 113, 117, 101, 115, 116, 34, 125, 125]) })

---- project_approval_deny_revoke_and_enable_never_grant_another_root stdout ----

thread 'project_approval_deny_revoke_and_enable_never_grant_another_root' (3249793) panicked at crates/server/tests/extension_controls.rs:29:75:
called `Result::unwrap()` on an `Err` value: Http(Response { status: 400, version: HTTP/1.1, headers: {"content-type": "application/json", "cache-control": "no-store", "connection": "close", "content-length": "36", "date": "Sun, 15 Nov 2026 18:52:51 GMT"}, body: Some([123, 34, 101, 114, 114, 111, 114, 34, 58, 123, 34, 99, 111, 100, 101, 34, 58, 34, 105, 110, 118, 97, 108, 105, 100, 95, 114, 101, 113, 117, 101, 115, 116, 34, 125, 125]) })


failures:
    closed_foreign_and_forged_screens_cannot_write_or_read_other_sessions_results
    live_screen_changes_are_session_bound_digest_checked_recorded_and_persistent
    project_approval_deny_revoke_and_enable_never_grant_another_root

test result: FAILED. 0 passed; 3 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s

error: test failed, to rerun pass `-p sodashitsu-server --test extension_controls`
```

### t2-unknown-change-field-failure.txt

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.96s
     Running tests/extension_controls.rs (target/debug/build/sodashitsu-server/0ba0de7e967c07d2/out/extension_controls-0ba0de7e967c07d2)

running 6 tests
test administrative_change_rejects_invalid_shape_origin_and_missing_live_capability_before_admission ... FAILED
test invalid_approval_truth_is_a_retained_failure_and_is_never_repaired ... ok
test closed_foreign_and_forged_screens_cannot_write_or_read_other_sessions_results ... ok
test a_known_operation_survives_an_unread_http_reply_and_a_closed_screen_until_real_io_finishes ... ok
test project_approval_deny_revoke_and_enable_never_grant_another_root ... ok
test live_screen_changes_are_session_bound_digest_checked_recorded_and_persistent ... ok

failures:

---- administrative_change_rejects_invalid_shape_origin_and_missing_live_capability_before_admission stdout ----

thread 'administrative_change_rejects_invalid_shape_origin_and_missing_live_capability_before_admission' (3258105) panicked at crates/server/tests/extension_controls.rs:585:9:
assertion `left == right` failed
  left: 200
 right: 400
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    administrative_change_rejects_invalid_shape_origin_and_missing_live_capability_before_admission

test result: FAILED. 5 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.26s

error: test failed, to rerun pass `-p sodashitsu-server --test extension_controls`
```

### t2-clippy-first.txt

```text
    Checking sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
    Checking sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Checking sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
error: this `if` has identical blocks
   --> crates/server/src/runtime/extensions.rs:297:65
    |
297 |                 else if !auth.verify_session(Some(&job.secret)) { Err(Error::Unauthorized) }
    |                                                                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    |
note: same as this
   --> crates/server/src/runtime/extensions.rs:298:131
    |
298 | ...equest.grant.check_session(&job.secret).is_err()) { Err(Error::Unauthorized) }
    |                                                      ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#if_same_then_else
    = note: `-D clippy::if-same-then-else` implied by `-D warnings`
    = help: to override `-D warnings` add `#[allow(clippy::if_same_then_else)]`

error: could not compile `sodashitsu-server` (lib) due to 1 previous error
warning: build failed, waiting for other jobs to finish...
error: could not compile `sodashitsu-server` (lib test) due to 1 previous error
```

### t2-server-first-stream-failure.txt

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 9.49s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/a1230e474c4a9e32/out/sodashitsu_server-a1230e474c4a9e32)

running 37 tests
test runtime::assets::tests::fixed_build_and_public_asset_whitelist ... ok
test auth::worker::tests::dropping_unpolled_worker_invalidates_owned_authority ... ok
test runtime::extensions::journal::tests::persistence_errors_keep_replaced_unknown_and_cleanup_information ... ok
test auth::state::worker_join_tests::aborted_cold_worker_is_not_reported_successful_by_later_joiners ... ok
test runtime::extensions::journal::tests::queued_intents_are_session_bound_and_duplicate_ids_never_retarget ... ok
test runtime::extensions::journal::tests::capacity_preserves_in_progress_and_evicts_only_old_terminal_results ... ok
test runtime::extensions::journal::tests::retention_expires_terminal_results_but_never_turns_an_interrupted_start_into_rejection ... ok
test runtime::extensions::tests::domain_snapshot_preserves_ids_and_native_fields ... ok
test runtime::extensions::tests::stop_notification_keeps_polled_management_future_until_actual_completion ... ok
test runtime::lifecycle::tests::login_window_and_fault_remain_bounded_and_sticky ... ok
test runtime::panes::render::tests::unchanged_ticks_have_no_sequence_increment_and_resume_never_rewinds_a_run ... ok
test runtime::tls::tests::public_names_are_canonical_and_default_https_port_is_allowed ... ok
test runtime::ws::input_tests::native_input_is_bounded_canonical_base64url_and_opaque_bytes ... ok
test runtime::ws::tests::json_writer_rejects_expansion_before_retaining_an_oversized_frame ... ok
test auth::state::worker_join_tests::cancelled_join_waiter_preserves_worker_and_joins_storage_drop ... ok
test runtime::panes::render::tests::observation_budget_failure_closes_only_observers_and_parser_keeps_query_ownership ... ok
test runtime::panes::render::tests::observers_share_latest_rows_and_last_unsubscribe_releases_cache_without_pty_activity ... ok
test runtime::extensions::tests::extension_owner_failure_still_finishes_auth_and_releases_server_lease ... ok
test runtime::ws::tests::one_unacknowledged_pane_blocks_display_only_and_ready_watches_rotate ... ok
test runtime::panes::owner::tests::unknown_child_outcome_keeps_namespace_closed_until_runtime_ownership_ends ... ok
test runtime::storage::tests::cancelled_io_keeps_process_lease_until_worker_settles ... ok
test runtime::extensions::tests::aborted_owner_transfers_lease_until_actual_blocking_io_finishes ... ok
test runtime::tests::failed_manager_join_is_consumed_before_another_wait ... ok
test runtime::extensions::tests::empty_registry_starts_no_children_and_releases_lease_after_shutdown ... ok
test runtime::storage::tests::parallel_writers_wait_and_started_writer_cancellation_keeps_exclusion ... ok
test runtime::tests::disconnected_http_login_and_shutdown_keep_accepted_save_and_lease ... ok
test runtime::panes::owner::tests::aborted_pane_owner_stops_child_and_joins_independent_lease_owner ... ok
test runtime::panes::owner::tests::cold_result_drop_keeps_new_process_lease_until_independent_observer_settles ... ok
test runtime::panes::hub::topology::tests::queued_close_checks_latest_pane_set_before_any_process_cleanup ... ok
test runtime::tests::disconnected_workspace_create_and_shutdown_settle_child_domain_save_and_lease ... ok
test runtime::panes::hub::topology::tests::failed_close_save_does_not_publish_deleted_structure ... ok
test runtime::panes::hub::topology::tests::failed_add_save_reaps_spawn_without_publishing_candidate ... ok
test runtime::panes::hub::topology::tests::accepted_add_and_close_survive_callers_cancelled_while_saving ... ok
test runtime::extensions::tests::controls::queued_changes_keep_session_binding_and_a_full_queue_does_not_create_a_record ... ok
test runtime::extensions::tests::management_queue_is_bounded_and_rechecks_revoked_credentials_at_dequeue ... ok
test runtime::tests::ws_input_wait_timeout_is_unknown_and_accepted_job_still_settles_once ... ok
test runtime::extensions::tests::shutdown_deadline_does_not_abandon_late_io_and_auth_lease_cleanup ... ok

test result: ok. 37 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 10.05s

     Running unittests src/bin/soda.rs (target/debug/build/sodashitsu-server/6be59f31d525586c/out/soda-6be59f31d525586c)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/auth_lifecycle.rs (target/debug/build/sodashitsu-server/7390e7035b4c1e66/out/auth_lifecycle-7390e7035b4c1e66)

running 17 tests
test invalid_storage_never_creates_fresh_auth ... ok
test failed_logout_still_notifies_invalidated_session ... ok
test native_restart_touch_expiry_and_secret_non_disclosure ... ok
test reply_consumption_and_input_rejection_are_explicit ... ok
test failed_rotation_stays_closed_until_a_successful_rotation ... ok
test queue_bound_rejects_without_revoking_and_shutdown_drains ... ok
test reset_accepted_before_load_cannot_restore_old_authority ... ok
test queued_rotations_never_reactivate_between_saves ... ok
test runtime_abort_active_reset_notifies ... ok
test runtime_shutdown_invalidates_loaded_authority ... ok
test runtime_abort_active_logout_notifies ... ok
test accepted_work_drains_after_all_callers_drop ... ok
test runtime_abort_queued_reset_notifies ... ok
test dropped_reset_ticket_still_saves_and_revokes ... ok
test sink_panic_fails_service_closed ... ok
test reset_admission_revokes_during_older_save_and_keeps_write_order ... ok
test native_session_limit_and_generation_fence ... ok

test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s

     Running tests/auth_values.rs (target/debug/build/sodashitsu-server/a2eceef948d6b89b/out/auth_values-a2eceef948d6b89b)

running 6 tests
test cookies_use_only_canonical_current_credentials ... ok
test canonical_secret_verifier_and_redaction ... ok
test uninitialized_credential_rejects_record_even_null_in_either_key_order ... ok
test invalid_schema_version_unknown_fields_and_records_are_rejected ... ok
test native_schema_roundtrip_and_required_fields ... ok
test storage_limits_and_exact_verifier_width ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s

     Running tests/binary_args.rs (target/debug/build/sodashitsu-server/c515f14be5224bac/out/binary_args-c515f14be5224bac)

running 1 test
test invalid_flags_and_nonloopback_listeners_fail_before_creating_state ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s

     Running tests/extension_controls.rs (target/debug/build/sodashitsu-server/0ba0de7e967c07d2/out/extension_controls-0ba0de7e967c07d2)

running 7 tests
test invalid_approval_truth_is_a_retained_failure_and_is_never_repaired ... ok
test shutdown_reports_a_pending_write_without_releasing_its_lease_early_or_replaying_it ... ok
test closed_foreign_and_forged_screens_cannot_write_or_read_other_sessions_results ... ok
test a_known_operation_survives_an_unread_http_reply_and_a_closed_screen_until_real_io_finishes ... ok
test administrative_change_rejects_invalid_shape_origin_and_missing_live_capability_before_admission ... ok
test project_approval_deny_revoke_and_enable_never_grant_another_root ... ok
test live_screen_changes_are_session_bound_digest_checked_recorded_and_persistent ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.30s

     Running tests/extension_runtime.rs (target/debug/build/sodashitsu-server/ce08b4f86a853d94/out/extension_runtime-ce08b4f86a853d94)

running 6 tests
test non_utf8_state_directory_reports_configuration_problem_without_panicking ... ok
test extension_http_auth_origin_input_and_current_registry_diagnostics ... ok
test peers::logs_are_bounded_and_spawn_failure_does_not_stop_other_extensions ... ok
test peers::project_extensions_require_current_approval_and_only_observe_their_root ... ok
test peers::log_observation_does_not_reload_changed_registration_or_replace_its_run ... ok
test peers::rust_and_node_peers_follow_panes_reloads_restart_cancellation_and_shutdown ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.80s

     Running tests/panes.rs (target/debug/build/sodashitsu-server/ff7de31b9e5e82b6/out/panes-ff7de31b9e5e82b6)

running 6 tests
test configured_slot_capacity_and_overcapacity_preflight_are_non_overwriting ... ok
test immediate_child_eof_flushes_pending_synchronized_output_into_final_screen ... ok
test native_domain_restart_preserves_uuid_and_explicit_start_without_importing_processes ... ok
test operation_auth_schema_geometry_and_spawn_failures_do_not_mutate_current_domain ... ok
test oversized_text_observation_is_bounded_without_faulting_the_pane_or_runtime ... ok
test real_workspace_pty_queries_resize_input_exit_start_remove_and_dynamic_state ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.00s

     Running tests/runtime.rs (target/debug/build/sodashitsu-server/e18c3a0c2244a86e/out/runtime-e18c3a0c2244a86e)

running 7 tests
test invalid_current_files_permissions_and_symlinks_are_never_repaired ... ok
test duplicate_owner_and_drop_keep_normal_process_ownership ... ok
test host_origin_method_body_and_schema_are_rejected ... ok
test pending_and_active_websockets_share_the_finite_client_limit ... ok
test real_http_ws_logout_and_private_native_state ... ok
test native_uuid_restart_and_offline_credential_rotation ... ok
test embedded_web_assets_are_public_fixed_paths_with_browser_boundaries ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.21s

     Running tests/terminal_stream.rs (target/debug/build/sodashitsu-server/951839bf278ca542/out/terminal_stream-951839bf278ca542)

running 9 tests
test current_ws_controls_keep_their_small_limit_when_raw_input_has_a_larger_frame_budget ... ok
test client_close_handshake_is_completed_before_connection_capability_is_released ... ok
test a_valid_session_cannot_use_another_sessions_live_connection_capability ... ok
test continuous_native_snapshots_two_observers_partial_utf8_idle_sync_alt_resize_and_eof ... ok
test current_ws_input_uses_the_live_connection_and_native_run_and_rejects_bad_payloads ... ok
test reconnect_run_fences_missing_headers_and_revocation_do_not_restart_or_cross_runs ... ok
test unacknowledged_display_is_bounded_and_closed_while_another_client_and_pty_continue ... ok
test native_restart_keeps_uuid_but_rejects_old_connection_and_run_without_adopting_a_child ... FAILED
test subscription_capacity_unsubscribe_and_future_ack_are_explicit_and_do_not_stop_children ... ok

failures:

---- native_restart_keeps_uuid_but_rejects_old_connection_and_run_without_adopting_a_child stdout ----

thread 'native_restart_keeps_uuid_but_rejects_old_connection_and_run_without_adopting_a_child' (3304647) panicked at crates/server/tests/terminal_stream.rs:211:14:
stream event timeout: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    native_restart_keeps_uuid_but_rejects_old_connection_and_run_without_adopting_a_child

test result: FAILED. 8 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.45s

error: test failed, to rerun pass `-p sodashitsu-server --test terminal_stream`
```

### t2-stream-retry.txt

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.63s
     Running tests/terminal_stream.rs (target/debug/build/sodashitsu-server/951839bf278ca542/out/terminal_stream-951839bf278ca542)

running 1 test

thread 'native_restart_keeps_uuid_but_rejects_old_connection_and_run_without_adopting_a_child' (3313301) panicked at crates/server/tests/terminal_stream.rs:211:14:
stream event timeout: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test native_restart_keeps_uuid_but_rejects_old_connection_and_run_without_adopting_a_child ... FAILED

failures:

failures:
    native_restart_keeps_uuid_but_rejects_old_connection_and_run_without_adopting_a_child

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 8 filtered out; finished in 6.36s

error: test failed, to rerun pass `-p sodashitsu-server --test terminal_stream`
```

### change-shape-negative.txt

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 5.87s
     Running tests/extension_controls.rs (target/debug/build/sodashitsu-server/0ba0de7e967c07d2/out/extension_controls-0ba0de7e967c07d2)

running 1 test

thread 'administrative_change_rejects_invalid_shape_origin_and_missing_live_capability_before_admission' (3295742) panicked at crates/server/tests/extension_controls.rs:597:9:
assertion `left == right` failed
  left: 200
 right: 400
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test administrative_change_rejects_invalid_shape_origin_and_missing_live_capability_before_admission ... FAILED

failures:

failures:
    administrative_change_rejects_invalid_shape_origin_and_missing_live_capability_before_admission

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.16s

error: test failed, to rerun pass `-p sodashitsu-server --test extension_controls`
```

### pending-write-negative.txt

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.70s
     Running tests/extension_controls.rs (target/debug/build/sodashitsu-server/0ba0de7e967c07d2/out/extension_controls-0ba0de7e967c07d2)

running 1 test

thread 'a_known_operation_survives_an_unread_http_reply_and_a_closed_screen_until_real_io_finishes' (3339208) panicked at crates/server/tests/extension_controls.rs:511:9:
assertion `left == right` failed
  left: String("internal")
 right: "busy"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test a_known_operation_survives_an_unread_http_reply_and_a_closed_screen_until_real_io_finishes ... FAILED

failures:

failures:
    a_known_operation_survives_an_unread_http_reply_and_a_closed_screen_until_real_io_finishes

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.09s

error: test failed, to rerun pass `-p sodashitsu-server --test extension_controls`
```

### stream-readiness-negative.txt

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.68s
     Running tests/terminal_stream.rs (target/debug/build/sodashitsu-server/951839bf278ca542/out/terminal_stream-951839bf278ca542)

running 1 test

thread 'native_restart_keeps_uuid_but_rejects_old_connection_and_run_without_adopting_a_child' (3330176) panicked at crates/server/tests/terminal_stream.rs:211:14:
stream event timeout: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test native_restart_keeps_uuid_but_rejects_old_connection_and_run_without_adopting_a_child ... FAILED

failures:

failures:
    native_restart_keeps_uuid_but_rejects_old_connection_and_run_without_adopting_a_child

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 8 filtered out; finished in 6.82s

error: test failed, to rerun pass `-p sodashitsu-server --test terminal_stream`
```

### candidate-validation-negative.txt

```text
$ vue-tsc --noEmit && vite build
vite v8.3.0 building client environment for production...
transforming...
✓ 31 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html        0.38 kB │ gzip:   0.27 kB
dist/assets/app.css   13.02 kB │ gzip:   3.50 kB
dist/assets/app.js   473.27 kB │ gzip: 134.38 kB

✓ built in 495ms

 RUN  v5.0.1 /workspaces/sodashiitsu-rust/web

 ❯ tests/extensions.test.ts (8 tests | 3 failed) 26ms
   ❯ current extension responses (8)
     × accepts current Unicode scalar description/title limits including astral characters 5ms
     × rejects duplicate permissions and empty or repeated view placements/targets 1ms
     × bounds total argument bytes separately from each argument 3ms

⎯⎯⎯⎯⎯⎯⎯ Failed Tests 3 ⎯⎯⎯⎯⎯⎯⎯

 FAIL  tests/extensions.test.ts > current extension responses > accepts current Unicode scalar description/title limits including astral characters
Error: invalid current protocol
 ❯ fail src/protocol.ts:3:35
      1| /** One current native contract. No old wire/state readers or coercion…
      2| export class ProtocolError extends Error { constructor() { super('inva…
      3| const fail = (): never => { throw new ProtocolError(); };
       |                                   ^
      4| const encoder = new TextEncoder();
      5| const FRAME = 1024 * 1024;
 ❯ text src/protocol.ts:69:48
 ❯ src/extensions.ts:61:45
 ❯ nullable src/extensions.ts:30:84
 ❯ registration src/extensions.ts:61:19
 ❯ candidate src/extensions.ts:91:15
 ❯ tests/extensions.test.ts:22:12

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[1/3]⎯

 FAIL  tests/extensions.test.ts > current extension responses > rejects duplicate permissions and empty or repeated view placements/targets
AssertionError: expected function to throw an error, but it didn't
 ❯ tests/extensions.test.ts:30:108
     28|     for(const entry of [{...c.entry,allow:['script-html','script-html'…
     29|       {...view,placements:[]},{...view,targets:[]},{...view,placements…
     30|     ].map(v=>({...c.entry,views:[v]})),{...c.entry,views:[view,view]}]…
       |                                                                                                            ^
     31|   });
     32|   it('bounds total argument bytes separately from each argument',()=>{

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[2/3]⎯

 FAIL  tests/extensions.test.ts > current extension responses > bounds total argument bytes separately from each argument
AssertionError: expected function to throw an error, but it didn't
 ❯ tests/extensions.test.ts:36:124
     34|     const value={...c,entry:{...c.entry,execution:{...c.entry.executio…
     35|     expect(candidate(value)).toEqual(value);
     36|     expect(()=>candidate({...c,entry:{...c.entry,execution:{...c.entry…
       |                                                                                                                            ^
     37|   });
     38|   it('bounds aggregate rows, rejects duplicate keys and validates last…

⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯[3/3]⎯


 Test Files  1 failed (1)
      Tests  3 failed | 5 passed (8)
   Start at  04:27:59
   Duration  184ms (transform 57%, tests 27%, import 13%, worker 3%)
```

### t4-build-first.txt

```text
$ vue-tsc --noEmit && vite build
src/components/ExtensionManager.vue(80,64): error TS2322: Type '(string | boolean)[]' is not assignable to type 'MaybeUndefined<T, Immediate>'.
[ELIFECYCLE] Command failed with exit code 2.
```

### t4-build-refactor-first.txt

```text
$ vue-tsc --noEmit && vite build
tests/browser.spec.ts(104,45): error TS2304: Cannot find name 'readFile'.
tests/browser.spec.ts(104,90): error TS7006: Parameter 'line' implicitly has an 'any' type.
tests/browser.spec.ts(104,168): error TS7006: Parameter 'a' implicitly has an 'any' type.
tests/browser.spec.ts(104,170): error TS7006: Parameter 'b' implicitly has an 'any' type.
[ELIFECYCLE] Command failed with exit code 2.
```

### t4-browser-first.txt

```text

Running 4 tests using 1 worker

(node:3381484) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/4] tests/extensions-browser.spec.ts:15:1 › actual Rust and Node peers expose full current registration, logs and explicit saved controls
[2/4] tests/extensions-browser.spec.ts:31:1 › project decisions confirm the actual root and complete JSON, and enabling does not approve it
[3/4] tests/extensions-browser.spec.ts:43:1 › modal traps keyboard, stops observations on close and stays within a 390px viewport
  1) tests/extensions-browser.spec.ts:43:1 › modal traps keyboard, stops observations on close and stays within a 390px viewport 

    Error: expect(received).toBe(expected) // Object.is equality

    Expected: true
    Received: false

      45 |  await page.setViewportSize({width:390,height:780});await open(page);await select(page,'rust');
      46 |  const before=wire.bytes().length;await page.keyboard.type('NO_PTY_INPUT');await page.keyboard.press('ArrowUp');await page.keyboard.press('PageDown');
    > 47 |  for(let i=0;i<20;i++){await page.keyboard.press('Tab');expect(await manager(page).evaluate(d=>d.contains(document.activeElement))).toBe(true);}
         |                                                                                                                                     ^
      48 |  expect(wire.bytes().length).toBe(before);
      49 |  expect(await manager(page).evaluate(d=>d.getBoundingClientRect().left>=0&&d.getBoundingClientRect().right<=innerWidth)).toBe(true);
      50 |  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth)).toBe(true);
        at /workspaces/sodashiitsu-rust/web/tests/extensions-browser.spec.ts:47:133

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/extensions-browser-modal-t-d27dd-ays-within-a-390px-viewport/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/extensions-browser-modal-t-d27dd-ays-within-a-390px-viewport/error-context.md


(node:3382006) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[4/4] tests/extensions-browser.spec.ts:58:1 › an accepted change survives close and reopen without replay or a late focus steal
  1 failed
    tests/extensions-browser.spec.ts:43:1 › modal traps keyboard, stops observations on close and stays within a 390px viewport 
  3 passed (16.6s)
```

### dialog-focus-negative.txt

```text
$ vue-tsc --noEmit && vite build
vite v8.3.0 building client environment for production...
transforming...
✓ 33 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html        0.38 kB │ gzip:   0.27 kB
dist/assets/app.css   14.37 kB │ gzip:   3.84 kB
dist/assets/app.js   486.86 kB │ gzip: 138.41 kB

✓ built in 504ms
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.89s

Running 1 test using 1 worker

(node:3386676) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/extensions-browser.spec.ts:43:1 › modal traps keyboard, stops observations on close and stays within a 390px viewport
  1) tests/extensions-browser.spec.ts:43:1 › modal traps keyboard, stops observations on close and stays within a 390px viewport 

    Error: expect(received).toBe(expected) // Object.is equality

    Expected: true
    Received: false

      45 |  await page.setViewportSize({width:390,height:780});await open(page);await select(page,'rust');
      46 |  const before=wire.bytes().length;await page.keyboard.type('NO_PTY_INPUT');await page.keyboard.press('ArrowUp');await page.keyboard.press('PageDown');
    > 47 |  for(let i=0;i<20;i++){await page.keyboard.press('Tab');expect(await manager(page).evaluate(d=>d.contains(document.activeElement))).toBe(true);}
         |                                                                                                                                     ^
      48 |  for(let i=0;i<20;i++){await page.keyboard.press('Shift+Tab');expect(await manager(page).evaluate(d=>d.contains(document.activeElement))).toBe(true);}
      49 |  expect(wire.bytes().length).toBe(before);
      50 |  expect(await manager(page).evaluate(d=>d.getBoundingClientRect().left>=0&&d.getBoundingClientRect().right<=innerWidth)).toBe(true);
        at /workspaces/sodashiitsu-rust/web/tests/extensions-browser.spec.ts:47:133

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/extensions-browser-modal-t-d27dd-ays-within-a-390px-viewport/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/extensions-browser-modal-t-d27dd-ays-within-a-390px-viewport/error-context.md


  1 failed
    tests/extensions-browser.spec.ts:43:1 › modal traps keyboard, stops observations on close and stays within a 390px viewport
```

### dialog-lifecycle-negative-first-compile.txt

```text
$ vue-tsc --noEmit && vite build
src/components/ExtensionManager.vue(49,6): error TS2322: Type '{ decision: Decision; disabled_by_user: boolean; group_writable: boolean; key?: string | undefined; digest?: string | undefined; scope?: Scope | undefined; root?: string | null | undefined; entry?: Record<...> | undefined; }' is not assignable to type 'Candidate'.
  Types of property 'key' are incompatible.
    Type 'string | undefined' is not assignable to type 'string'.
      Type 'undefined' is not assignable to type 'string'.
[ELIFECYCLE] Command failed with exit code 2.
```

### dialog-lifecycle-negative.txt

```text
$ vue-tsc --noEmit && vite build
vite v8.3.0 building client environment for production...
transforming...
✓ 33 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html        0.38 kB │ gzip:   0.27 kB
dist/assets/app.css   14.37 kB │ gzip:   3.84 kB
dist/assets/app.js   487.92 kB │ gzip: 138.70 kB

✓ built in 503ms
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.50s

Running 3 tests using 1 worker

(node:3397751) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/3] tests/extensions-browser.spec.ts:69:1 › closing an unsubmitted confirmation discards it while retaining no change request
  1) tests/extensions-browser.spec.ts:69:1 › closing an unsubmitted confirmation discards it while retaining no change request 

    Error: expect(locator).not.toBeVisible() failed

    Locator:  getByRole('dialog', { name: '拡張機能', exact: true }).getByRole('button', { name: '確認した内容で確定' })
    Expected: not visible
    Received: visible
    Timeout:  8000ms

    Call log:
      - Expect "not toBeVisible" getByRole('dialog', { name: '拡張機能', exact: true }).getByRole('button', { name: '確認した内容で確定' }) with timeout 8000ms
      - waiting for getByRole('dialog', { name: '拡張機能', exact: true }).getByRole('button', { name: '確認した内容で確定' })
        20 × locator resolved to <button>確認した内容で確定</button>
           - unexpected value "visible"


      72 |  await open(page);await select(page,'rust');await manager(page).getByRole('button',{name:'無効にする',exact:true}).click();await expect(manager(page).getByRole('button',{name:'確認した内容で確定'})).toBeVisible();
      73 |  await page.keyboard.press('Escape');await expect(manager(page)).not.toBeVisible();await open(page);
    > 74 |  await expect(manager(page).getByRole('button',{name:'確認した内容で確定'})).not.toBeVisible();await expect(manager(page).locator('.extension-list')).toBeVisible();expect(changes).toBe(0);
         |                                                                         ^
      75 | });
      76 |
      77 | test('returning from details restores the same registration button',async({page,soda})=>{
        at /workspaces/sodashiitsu-rust/web/tests/extensions-browser.spec.ts:74:73

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/extensions-browser-closing-b4ae7-retaining-no-change-request/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/extensions-browser-closing-b4ae7-retaining-no-change-request/error-context.md


(node:3398133) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[2/3] tests/extensions-browser.spec.ts:77:1 › returning from details restores the same registration button
  2) tests/extensions-browser.spec.ts:77:1 › returning from details restores the same registration button 

    Error: expect(locator).toBeFocused() failed

    Locator:  getByRole('dialog', { name: '拡張機能', exact: true }).locator('[data-extension-key="user:rust"]')
    Expected: focused
    Received: inactive
    Timeout:  8000ms

    Call log:
      - Expect "toBeFocused" getByRole('dialog', { name: '拡張機能', exact: true }).locator('[data-extension-key="user:rust"]') with timeout 8000ms
      - waiting for getByRole('dialog', { name: '拡張機能', exact: true }).locator('[data-extension-key="user:rust"]')
        20 × locator resolved to <button class="quiet" data-extension-key="user:rust">…</button>
           - unexpected value "inactive"


      77 | test('returning from details restores the same registration button',async({page,soda})=>{
      78 |  await configure(soda,[native()]);await login(page,soda);await reload(page,soda);await open(page);await select(page,'rust');
    > 79 |  await manager(page).getByRole('button',{name:'一覧へ戻る'}).click();await expect(manager(page).locator('[data-extension-key="user:rust"]')).toBeFocused();
         |                                                                                                                                         ^
      80 | });
      81 |
      82 | test('periodic observation does not repeatedly fetch full registration JSON',async({page,soda})=>{
        at /workspaces/sodashiitsu-rust/web/tests/extensions-browser.spec.ts:79:137

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/extensions-browser-returni-a2715-he-same-registration-button/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/extensions-browser-returni-a2715-he-same-registration-button/error-context.md


(node:3398513) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[3/3] tests/extensions-browser.spec.ts:82:1 › periodic observation does not repeatedly fetch full registration JSON
  3) tests/extensions-browser.spec.ts:82:1 › periodic observation does not repeatedly fetch full registration JSON 

    Error: expect(received).toBe(expected) // Object.is equality

    Expected: 1
    Received: 3

      83 |  await configure(soda,[native()]);await login(page,soda);await reload(page,soda);let reads=0,full=0;
      84 |  page.on('request',r=>{if(r.url().endsWith('/api/v1/extensions'))reads++;if(r.url().endsWith('/api/v1/extensions/candidate'))full++;});
    > 85 |  await open(page);await select(page,'rust');await expect.poll(()=>reads).toBeGreaterThanOrEqual(4);expect(full).toBe(1);
         |                                                                                                                 ^
      86 |  await manager(page).getByRole('button',{name:'登録内容を更新',exact:true}).click();await expect.poll(()=>full).toBe(2);await expect(manager(page).locator('.extension-registration')).toContainText('"execution"');
      87 | });
      88 |
        at /workspaces/sodashiitsu-rust/web/tests/extensions-browser.spec.ts:85:113

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/extensions-browser-periodi-8fec0-etch-full-registration-JSON/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/extensions-browser-periodi-8fec0-etch-full-registration-JSON/error-context.md


  3 failed
    tests/extensions-browser.spec.ts:69:1 › closing an unsubmitted confirmation discards it while retaining no change request 
    tests/extensions-browser.spec.ts:77:1 › returning from details restores the same registration button 
    tests/extensions-browser.spec.ts:82:1 › periodic observation does not repeatedly fetch full registration JSON
```

### t5-browser-first.txt

```text

Running 4 tests using 1 worker

(node:3404023) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/4] tests/extensions-browser.spec.ts:89:1 › a changed digest invalidates confirmation and removal falls back to the manager heading
  1) tests/extensions-browser.spec.ts:89:1 › a changed digest invalidates confirmation and removal falls back to the manager heading 

    Error: expect(locator).toBeFocused() failed

    Locator:  getByRole('dialog', { name: '拡張機能', exact: true }).getByRole('heading', { name: '拡張機能', exact: true })
    Expected: focused
    Received: inactive
    Timeout:  8000ms

    Call log:
      - Expect "toBeFocused" getByRole('dialog', { name: '拡張機能', exact: true }).getByRole('heading', { name: '拡張機能', exact: true }) with timeout 8000ms
      - waiting for getByRole('dialog', { name: '拡張機能', exact: true }).getByRole('heading', { name: '拡張機能', exact: true })
        20 × locator resolved to <h2 tabindex="-1" id="extensions-title">拡張機能</h2>
           - unexpected value "inactive"


       95 |  await manager(page).getByRole('button',{name:'登録内容を更新'}).click();await expect(manager(page).locator('.extension-registration')).toContainText('更新された登録です');
       96 |  await manager(page).getByRole('button',{name:'登録内容を更新'}).focus();await configure(soda,[]);await reload(page,soda);
    >  97 |  await expect(manager(page)).toContainText('対象の登録がなくなりました');await expect(manager(page).getByRole('heading',{name:'拡張機能',exact:true})).toBeFocused();await expect(manager(page)).toContainText('拡張機能は登録されていません');expect(changes).toBe(0);
          |                                                                                                                                       ^
       98 | });
       99 |
      100 | test('a renewed real connection reads a known accepted result after a lost HTTP reply without replay',async({page,soda})=>{
        at /workspaces/sodashiitsu-rust/web/tests/extensions-browser.spec.ts:97:135

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/extensions-browser-a-chang-81039-back-to-the-manager-heading/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/extensions-browser-a-chang-81039-back-to-the-manager-heading/error-context.md


(node:3404605) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[2/4] tests/extensions-browser.spec.ts:100:1 › a renewed real connection reads a known accepted result after a lost HTTP reply without replay
[3/4] tests/extensions-browser.spec.ts:115:1 › closing a pending registration read aborts it and ignores the late reply after reopen
[4/4] tests/extensions-browser.spec.ts:123:1 › session revocation clears private candidates and operation results from the UI
  1 failed
    tests/extensions-browser.spec.ts:89:1 › a changed digest invalidates confirmation and removal falls back to the manager heading 
  3 passed (22.2s)
```

### t5-browser-submit-focus-failure.txt

```text

Running 4 tests using 1 worker

(node:3407405) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/4] tests/extensions-browser.spec.ts:89:1 › a changed digest invalidates confirmation and removal falls back to the manager heading
[2/4] tests/extensions-browser.spec.ts:100:1 › a renewed real connection reads a known accepted result after a lost HTTP reply without replay
  1) tests/extensions-browser.spec.ts:100:1 › a renewed real connection reads a known accepted result after a lost HTTP reply without replay 

    Error: expect(received).toBe(expected) // Object.is equality

    Expected: true
    Received: false

      105 |  page.on('request',r=>{if(r.url().endsWith('/api/v1/extensions/operation'))reads++;});
      106 |  await page.route('**/api/v1/extensions/change',async route=>{changes++;await route.fetch();held=true;await new Promise<void>(resolve=>{release=resolve;});await route.fulfill({status:503,contentType:'application/json',body:'{}'});});
    > 107 |  await confirm(page,'無効にする');await expect.poll(()=>held).toBe(true);expect(await manager(page).evaluate(d=>d.contains(document.activeElement))).toBe(true);const id=await manager(page).getByRole('region',{name:'変更結果'}).locator('dd').last().innerText();
          |                                                                                                                                                 ^
      108 |  await manager(page).getByRole('button',{name:'拡張機能を閉じる'}).click();
      109 |  (current as import('@playwright/test').WebSocketRoute|null)?.close({code:1012,reason:'isolated connection renewal'});
      110 |  await expect.poll(()=>wire.received.filter(f=>f.event==='welcome').length).toBeGreaterThanOrEqual(2);await expect(page.locator('.connection')).toHaveText('接続済み');await open(page);
        at /workspaces/sodashiitsu-rust/web/tests/extensions-browser.spec.ts:107:145

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/extensions-browser-a-renew-3400b-t-HTTP-reply-without-replay/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/extensions-browser-a-renew-3400b-t-HTTP-reply-without-replay/error-context.md


(node:3407732) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[3/4] tests/extensions-browser.spec.ts:115:1 › closing a pending registration read aborts it and ignores the late reply after reopen
[4/4] tests/extensions-browser.spec.ts:123:1 › session revocation clears private candidates and operation results from the UI
  1 failed
    tests/extensions-browser.spec.ts:100:1 › a renewed real connection reads a known accepted result after a lost HTTP reply without replay 
  3 passed (14.3s)
```

### focus-ownership-negative.txt

```text
$ vue-tsc --noEmit && vite build
vite v8.3.0 building client environment for production...
transforming...
✓ 33 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html        0.38 kB │ gzip:   0.27 kB
dist/assets/app.css   14.37 kB │ gzip:   3.84 kB
dist/assets/app.js   488.09 kB │ gzip: 138.75 kB

✓ built in 502ms
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.63s

Running 3 tests using 1 worker

(node:3413607) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/3] tests/extensions-browser.spec.ts:89:1 › a changed digest invalidates confirmation and removal falls back to the manager heading
  1) tests/extensions-browser.spec.ts:89:1 › a changed digest invalidates confirmation and removal falls back to the manager heading 

    Error: expect(locator).toBeFocused() failed

    Locator:  getByRole('dialog', { name: '拡張機能', exact: true }).getByRole('heading', { name: '拡張機能', exact: true })
    Expected: focused
    Received: inactive
    Timeout:  8000ms

    Call log:
      - Expect "toBeFocused" getByRole('dialog', { name: '拡張機能', exact: true }).getByRole('heading', { name: '拡張機能', exact: true }) with timeout 8000ms
      - waiting for getByRole('dialog', { name: '拡張機能', exact: true }).getByRole('heading', { name: '拡張機能', exact: true })
        20 × locator resolved to <h2 tabindex="-1" id="extensions-title">拡張機能</h2>
           - unexpected value "inactive"


       95 |  await manager(page).getByRole('button',{name:'登録内容を更新'}).click();await expect(manager(page).locator('.extension-registration')).toContainText('更新された登録です');
       96 |  await manager(page).getByRole('button',{name:'登録内容を更新'}).focus();await configure(soda,[]);await reload(page,soda);
    >  97 |  await expect(manager(page)).toContainText('対象の登録がなくなりました');await expect(manager(page).getByRole('heading',{name:'拡張機能',exact:true})).toBeFocused();await expect(manager(page)).toContainText('拡張機能は登録されていません');expect(changes).toBe(0);
          |                                                                                                                                       ^
       98 | });
       99 |
      100 | test('a renewed real connection reads a known accepted result after a lost HTTP reply without replay',async({page,soda})=>{
        at /workspaces/sodashiitsu-rust/web/tests/extensions-browser.spec.ts:97:135

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/extensions-browser-a-chang-81039-back-to-the-manager-heading/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/extensions-browser-a-chang-81039-back-to-the-manager-heading/error-context.md


(node:3414024) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[2/3] tests/extensions-browser.spec.ts:100:1 › a renewed real connection reads a known accepted result after a lost HTTP reply without replay
  2) tests/extensions-browser.spec.ts:100:1 › a renewed real connection reads a known accepted result after a lost HTTP reply without replay 

    Error: expect(received).toBe(expected) // Object.is equality

    Expected: true
    Received: false

      105 |  page.on('request',r=>{if(r.url().endsWith('/api/v1/extensions/operation'))reads++;});
      106 |  await page.route('**/api/v1/extensions/change',async route=>{changes++;await route.fetch();held=true;await new Promise<void>(resolve=>{release=resolve;});await route.fulfill({status:503,contentType:'application/json',body:'{}'});});
    > 107 |  await confirm(page,'無効にする');await expect.poll(()=>held).toBe(true);expect(await manager(page).evaluate(d=>d.contains(document.activeElement))).toBe(true);const id=await manager(page).getByRole('region',{name:'変更結果'}).locator('dd').last().innerText();
          |                                                                                                                                                 ^
      108 |  await manager(page).getByRole('button',{name:'拡張機能を閉じる'}).click();
      109 |  (current as import('@playwright/test').WebSocketRoute|null)?.close({code:1012,reason:'isolated connection renewal'});
      110 |  await expect.poll(()=>wire.received.filter(f=>f.event==='welcome').length).toBeGreaterThanOrEqual(2);await expect(page.locator('.connection')).toHaveText('接続済み');await open(page);
        at /workspaces/sodashiitsu-rust/web/tests/extensions-browser.spec.ts:107:145

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/extensions-browser-a-renew-3400b-t-HTTP-reply-without-replay/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/extensions-browser-a-renew-3400b-t-HTTP-reply-without-replay/error-context.md


(node:3414208) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[3/3] tests/extensions-browser.spec.ts:132:1 › dismissing a completed result retains a keyboard focus inside the modal
  3) tests/extensions-browser.spec.ts:132:1 › dismissing a completed result retains a keyboard focus inside the modal 

    Error: expect(locator).toBeFocused() failed

    Locator:  getByRole('dialog', { name: '拡張機能', exact: true }).getByRole('heading', { name: '拡張機能', exact: true })
    Expected: focused
    Received: inactive
    Timeout:  8000ms

    Call log:
      - Expect "toBeFocused" getByRole('dialog', { name: '拡張機能', exact: true }).getByRole('heading', { name: '拡張機能', exact: true }) with timeout 8000ms
      - waiting for getByRole('dialog', { name: '拡張機能', exact: true }).getByRole('heading', { name: '拡張機能', exact: true })
        20 × locator resolved to <h2 tabindex="-1" id="extensions-title">拡張機能</h2>
           - unexpected value "inactive"


      133 |  await configure(soda,[native()]);await login(page,soda);await reload(page,soda);await open(page);await select(page,'rust');await confirm(page,'無効にする');await succeeded(page);
      134 |  await manager(page).getByRole('button',{name:'結果表示を閉じる'}).click();await expect(manager(page).getByRole('region',{name:'変更結果'})).not.toBeVisible();
    > 135 |  await expect(manager(page).getByRole('heading',{name:'拡張機能',exact:true})).toBeFocused();await page.keyboard.press('Tab');expect(await manager(page).evaluate(d=>d.contains(document.activeElement))).toBe(true);
          |                                                                            ^
      136 | });
      137 |
        at /workspaces/sodashiitsu-rust/web/tests/extensions-browser.spec.ts:135:76

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/extensions-browser-dismiss-10e27-oard-focus-inside-the-modal/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/extensions-browser-dismiss-10e27-oard-focus-inside-the-modal/error-context.md


  3 failed
    tests/extensions-browser.spec.ts:89:1 › a changed digest invalidates confirmation and removal falls back to the manager heading 
    tests/extensions-browser.spec.ts:100:1 › a renewed real connection reads a known accepted result after a lost HTTP reply without replay 
    tests/extensions-browser.spec.ts:132:1 › dismissing a completed result retains a keyboard focus inside the modal
```

### t5-keyboard-first.txt

```text

Running 1 test using 1 worker

(node:3416362) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/extensions-browser.spec.ts:138:1 › keyboard alone selects, reads logs, cancels, confirms and returns without leaking PTY input
  1) tests/extensions-browser.spec.ts:138:1 › keyboard alone selects, reads logs, cancels, confirms and returns without leaking PTY input 

    Error: expect(locator).toBeFocused() failed

    Locator:  getByRole('dialog', { name: '拡張機能', exact: true }).getByRole('button', { name: '無効にする', exact: true })
    Expected: focused
    Received: inactive
    Timeout:  8000ms

    Call log:
      - Expect "toBeFocused" getByRole('dialog', { name: '拡張機能', exact: true }).getByRole('button', { name: '無効にする', exact: true }) with timeout 8000ms
      - waiting for getByRole('dialog', { name: '拡張機能', exact: true }).getByRole('button', { name: '無効にする', exact: true })
        20 × locator resolved to <button>無効にする</button>
           - unexpected value "inactive"


      141 |  await tabTo(page,manager(page).locator('[data-extension-key="user:rust"]'));await page.keyboard.press('Space');await expect(manager(page).locator('.extension-registration')).toBeVisible();
      142 |  await tabTo(page,manager(page).getByRole('button',{name:'ログを見る',exact:true}));await page.keyboard.press('Enter');await expect(manager(page).getByRole('region',{name:'拡張のログ'})).toContainText('verified');
    > 143 |  const disable=manager(page).getByRole('button',{name:'無効にする',exact:true});await tabTo(page,disable);await page.keyboard.press('Space');await expect(manager(page).getByRole('button',{name:'取消',exact:true})).toBeFocused();await page.keyboard.press('Enter');await expect(disable).toBeFocused();
          |                                                                                                                                                                                                                                                                                       ^
      144 |  await page.keyboard.press('Enter');await expect(manager(page).getByRole('button',{name:'取消',exact:true})).toBeFocused();await page.keyboard.press('Tab');await expect(manager(page).getByRole('button',{name:'確認した内容で確定'})).toBeFocused();await page.keyboard.press('Space');await succeeded(page);
      145 |  expect(wire.bytes().length).toBe(before);await page.keyboard.press('Escape');await expect(entry).toBeFocused();
      146 | });
        at /workspaces/sodashiitsu-rust/web/tests/extensions-browser.spec.ts:143:279

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/extensions-browser-keyboar-4c0d4-s-without-leaking-PTY-input/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/extensions-browser-keyboar-4c0d4-s-without-leaking-PTY-input/error-context.md


  1 failed
    tests/extensions-browser.spec.ts:138:1 › keyboard alone selects, reads logs, cancels, confirms and returns without leaking PTY input
```

### confirmation-return-negative.txt

```text
$ vue-tsc --noEmit && vite build
vite v8.3.0 building client environment for production...
transforming...
✓ 33 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html        0.38 kB │ gzip:   0.27 kB
dist/assets/app.css   14.37 kB │ gzip:   3.84 kB
dist/assets/app.js   488.26 kB │ gzip: 138.79 kB

✓ built in 481ms
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.66s

Running 1 test using 1 worker

(node:3418370) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/extensions-browser.spec.ts:138:1 › keyboard alone selects, reads logs, cancels, confirms and returns without leaking PTY input
  1) tests/extensions-browser.spec.ts:138:1 › keyboard alone selects, reads logs, cancels, confirms and returns without leaking PTY input 

    Error: expect(locator).toBeFocused() failed

    Locator:  getByRole('dialog', { name: '拡張機能', exact: true }).getByRole('button', { name: '無効にする', exact: true })
    Expected: focused
    Received: inactive
    Timeout:  8000ms

    Call log:
      - Expect "toBeFocused" getByRole('dialog', { name: '拡張機能', exact: true }).getByRole('button', { name: '無効にする', exact: true }) with timeout 8000ms
      - waiting for getByRole('dialog', { name: '拡張機能', exact: true }).getByRole('button', { name: '無効にする', exact: true })
        20 × locator resolved to <button>無効にする</button>
           - unexpected value "inactive"


      141 |  await tabTo(page,manager(page).locator('[data-extension-key="user:rust"]'));await page.keyboard.press('Space');await expect(manager(page).locator('.extension-registration')).toBeVisible();
      142 |  await tabTo(page,manager(page).getByRole('button',{name:'ログを見る',exact:true}));await page.keyboard.press('Enter');await expect(manager(page).getByRole('region',{name:'拡張のログ'})).toContainText('verified');
    > 143 |  const disable=manager(page).getByRole('button',{name:'無効にする',exact:true});await tabTo(page,disable);await page.keyboard.press('Space');await expect(manager(page).getByRole('button',{name:'取消',exact:true})).toBeFocused();await page.keyboard.press('Enter');await expect(disable).toBeFocused();
          |                                                                                                                                                                                                                                                                                       ^
      144 |  await page.keyboard.press('Enter');await expect(manager(page).getByRole('button',{name:'取消',exact:true})).toBeFocused();await page.keyboard.press('Tab');await expect(manager(page).getByRole('button',{name:'確認した内容で確定'})).toBeFocused();await page.keyboard.press('Space');await succeeded(page);
      145 |  expect(wire.bytes().length).toBe(before);await page.keyboard.press('Escape');await expect(entry).toBeFocused();
      146 | });
        at /workspaces/sodashiitsu-rust/web/tests/extensions-browser.spec.ts:143:279

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/extensions-browser-keyboar-4c0d4-s-without-leaking-PTY-input/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/extensions-browser-keyboar-4c0d4-s-without-leaking-PTY-input/error-context.md


  1 failed
    tests/extensions-browser.spec.ts:138:1 › keyboard alone selects, reads logs, cancels, confirms and returns without leaking PTY input
```

## 起動確認（smoke）
committed product `bd373d15b9d07ba43792d82110af0497f48360f8`を外部worktree `/tmp/soda-native-live-external-omw5fkrr/worktree` の独立targetで全18smoke成功。外部Vue buildと埋込app.jsの実bytes照合を行う。恒久smokeは18本を維持し、既存`--extensions`へ管理HTTP統合、`--web`へ実peer/browser試験を追加して新表面を検証するため、新しい別smoke commandを増やさない。

全31browserだけで150秒だったため、9件の追加とbuildを含む全体command deadlineは240秒とした。個別browser timeout30秒/期待8秒は変更していない。設定の元SHA256は`92347911751e323885a7b0bab2dc8e9c46150cd0847d51108dddf620907059e2`、一時command prefixの厳密復元と外部worktree cleanをdriverが確認する。

```text
smoke: 20261115-native-extension-controls
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --session
native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --frames
native frame smoke: pass (file/hex, raw bytes, UUID/Unicode/BOM/errors; 15 invocations)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --lines
native line smoke: pass (CRLF/BOM/invalid/partial/overflow/recovery; 7 invocations)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --streams
native streams smoke: pass (UTF8/CRLF/BOM/chunk/overflow/recovery/logs/sanitize/EOF)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --json
native JSON smoke: pass (standard Value/UTF8/integer/f64/roundtrip/duplicate/node/output limits)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --rpc
native RPC smoke: pass (owned values/integer/Unicode/reply/notification/queue/limits/reset/stop)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --state
native extension state smoke: pass (current schema/keys/roundtrip/enable/retention/strict reject)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --registration
native registration smoke: pass (Node/native argv/main-view/views/permissions/defaults/roundtrip/strict reject)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --trust
native trust smoke: pass (fingerprint/scope/key/approve/deny/previous/roundtrip/revoke/current schema)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation passed; no extension executed
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --terminal
native terminal smoke: Unicode, buffers/history, checkpoint/reset, owner/replica, complete strings, typed hints, real metrics/status and erase; finite session only
native live PTY smoke passed: Unicode/raw bytes, unique query owner, resize, backpressure/resume, idle synchronized deadline, exit/paused stop and all FD cleanup
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --server
native process smoke: serve/ready, CLI+HTTP+WebSocket login/session/state/logout/revocation, no-proxy, private current state, normal restart, offline rotation, duplicate ownership, SIGTERM, crash/restart, invalid nonoverwrite and LAN rejection: pass
native TLS process smoke passed: HTTPS/WSS, trust/hostname, Secure, CLI, revocation, bounded files, restart, stop, non-overwrite, authenticated native workspace/PTY lifecycle
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --extensions

running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.12s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.57s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --web

Running 40 tests using 1 worker

(node:3442641) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/40] tests/browser.spec.ts:8:1 › login, cancel, shell, native Unicode/IME/clipboard, focus and narrow geometry
[2/40] tests/browser.spec.ts:34:1 › stop/cancel/new run/delete and normal restart keep UUIDs without adopting a process
[3/40] tests/browser.spec.ts:46:1 › network reconnect gets a new connection and never replays an old input batch
[4/40] tests/browser.spec.ts:55:1 › malformed current frames stop input until explicit reconnect; logout revokes the other tab
[5/40] tests/browser.spec.ts:64:1 › failed start and oversized paste are visible failures without an implicit fallback
[6/40] tests/browser.spec.ts:71:1 › actual VT history, attributes, alternate screen and enhanced input reach the same raw process
[7/40] tests/browser.spec.ts:110:1 › repeated subscription failures stop automatic reconnect after six attempts
[8/40] tests/browser.spec.ts:117:1 › keyboard alone reaches dialogs, pane selection, history and copy after process exit
[9/40] tests/browser.spec.ts:127:1 › a pending first commit keeps select-all disabled and never focuses an unpainted terminal
[10/40] tests/browser.spec.ts:136:1 › malformed native wide-cell layout closes without rendering or ACK
[11/40] tests/browser.spec.ts:145:1 › workspace tabs add, split, name, reorder and close real panes
[12/40] tests/browser.spec.ts:167:1 › a delayed created pane deleted by another client never leaves the browser on a missing selection
[13/40] tests/browser.spec.ts:180:1 › a delayed add result preserves a manually focused inactive tab after closing the pending dialog
[14/40] tests/browser.spec.ts:191:1 › keyboard alone manages tabs and panes in a narrow viewport without leaking UI keys
[15/40] tests/browser.spec.ts:205:1 › stale dialog targets and malformed topology replies stay visible without retargeting a pane
[16/40] tests/browser.spec.ts:218:1 › a failed late reply keeps a different tab focus and never resends an accepted add
[17/40] tests/browser.spec.ts:227:1 › closing a tab rechecks a changed confirmation set before sending any close
[18/40] tests/browser.spec.ts:238:1 › the server rejects an unseen changed close set before any pane exits and the UI asks again
[19/40] tests/browser.spec.ts:252:1 › a delayed native close event cannot clear a newly reopened confirmation
[20/40] tests/browser.spec.ts:260:1 › nested panes retain their own output, splitter preview cancels, and zoom restores running panes
[21/40] tests/browser.spec.ts:302:1 › real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions
[22/40] tests/browser.spec.ts:351:1 › a delayed pane status and first paint preserve a newer keyboard focus on an inactive tab
[23/40] tests/browser.spec.ts:364:1 › a hidden status HTTP read aborts before it can block another panes in-flight unsubscribe
[24/40] tests/browser.spec.ts:386:1 › pane mouse and paste ownership survives remote focus, remote zoom and narrow keyboard selection
[25/40] tests/browser.spec.ts:410:1 › a delayed zoom reply keeps a later keyboard focus on an inactive tab
[26/40] tests/browser.spec.ts:422:1 › closing the selected pane retains the surviving terminal widget and its input ownership
[27/40] tests/browser.spec.ts:434:1 › an accepted resize reports its original pane and run after switching tabs
[28/40] tests/extensions-browser.spec.ts:15:1 › actual Rust and Node peers expose full current registration, logs and explicit saved controls
[29/40] tests/extensions-browser.spec.ts:31:1 › project decisions confirm the actual root and complete JSON, and enabling does not approve it
[30/40] tests/extensions-browser.spec.ts:43:1 › modal traps keyboard, stops observations on close and stays within a 390px viewport
[31/40] tests/extensions-browser.spec.ts:59:1 › an accepted change survives close and reopen without replay or a late focus steal
[32/40] tests/extensions-browser.spec.ts:69:1 › closing an unsubmitted confirmation discards it while retaining no change request
[33/40] tests/extensions-browser.spec.ts:77:1 › returning from details restores the same registration button
[34/40] tests/extensions-browser.spec.ts:82:1 › periodic observation does not repeatedly fetch full registration JSON
[35/40] tests/extensions-browser.spec.ts:89:1 › a changed digest invalidates confirmation and removal falls back to the manager heading
[36/40] tests/extensions-browser.spec.ts:100:1 › a renewed real connection reads a known accepted result after a lost HTTP reply without replay
[37/40] tests/extensions-browser.spec.ts:115:1 › closing a pending registration read aborts it and ignores the late reply after reopen
[38/40] tests/extensions-browser.spec.ts:124:1 › session revocation clears private candidates and operation results from the UI
[39/40] tests/extensions-browser.spec.ts:133:1 › dismissing a completed result retains a keyboard focus inside the modal
[40/40] tests/extensions-browser.spec.ts:139:1 › keyboard alone selects, reads logs, cancels, confirms and returns without leaking PTY input
  40 passed (2.9m)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --topology

running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.99s

smoke: pass (exit 0, 18 本)
```

外部env記録:
```json
{
  "worktree": "/tmp/soda-native-live-external-omw5fkrr/worktree",
  "product_head": "bd373d15b9d07ba43792d82110af0497f48360f8",
  "config_original_sha256": "92347911751e323885a7b0bab2dc8e9c46150cd0847d51108dddf620907059e2",
  "isolated_target": "/tmp/soda-native-live-external-omw5fkrr/worktree/target",
  "root_target": "/workspaces/sodashiitsu-rust/target",
  "entrypoints": 18,
  "status": "pass",
  "exit": 0,
  "config_exact_bytes_restored": true,
  "config_restored_sha256": "92347911751e323885a7b0bab2dc8e9c46150cd0847d51108dddf620907059e2",
  "external_status": "",
  "external_head": "bd373d15b9d07ba43792d82110af0497f48360f8"
}
```

## 未検証の穴 / 残scope
本leafの受入にskipはない。正式PSS/CPU/遅延比較・他OS/実機・配布/通常更新、拡張の設定ファイル編集/current package・業務service routing、親T8/T9/T10/T13全機能/UIは後続。T7全体/T13を本leafだけで完了扱いにしない。Node版初回引継ぎ・互換reader/本体converterは追加していない。元repo/固定参照/稼働server/実state/実資格情報は変更していない。途中push/PRは行っていない。
