# テスト結果: B private bridge

## 正式検証 R1
committed 8df73c42b0c73de41dbd983cccb4c63ae19c937a、外部worktree/独立target/private HOMEで恒久 --machine-bridge を実行。persist cleanup3/Core46は成功。server libは460 passed / 2 failed / 0 ignoredで停止し、integration/actual processは未実行。config32本はexact SHA復元、external tracked clean。

## 失敗の証跡
```text
$ ./scripts/aidev smoke
smoke: 20261118-native-machine-connections/02-bridge
note: 起動確認は work 全体の性質なので、記録は親 20261118-native-machine-connections に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --machine-bridge

running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 26 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 8 tests
........
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 9 tests
.........
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 20 tests
....................
test result: ok. 20 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s


running 9 tests
.........
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 462 tests
.................................................................................. 82/462
runtime::apps::journal::tests::config_deadline_keeps_owned_io_pending_until_actual_late_settlement_and_retention --- FAILED
....................................................................................... 170/462
.......................................... 212/462
runtime::displays::api_tests::body_chunks_reject_lease_drop_source_change_and_unsubscribe_before_more_author_bytes --- FAILED
....................................................................................... 300/462
....................................................................................... 387/462
...........................................................................
failures:

---- runtime::apps::journal::tests::config_deadline_keeps_owned_io_pending_until_actual_late_settlement_and_retention stdout ----

thread 'runtime::apps::journal::tests::config_deadline_keeps_owned_io_pending_until_actual_late_settlement_and_retention' (1959510) panicked at crates/server/src/runtime/apps/tests.rs:215:9:
assertion failed: report.complete

---- runtime::displays::api_tests::body_chunks_reject_lease_drop_source_change_and_unsubscribe_before_more_author_bytes stdout ----

thread 'runtime::displays::api_tests::body_chunks_reject_lease_drop_source_change_and_unsubscribe_before_more_author_bytes' (1962795) panicked at crates/server/src/runtime/displays/settings/tests.rs:114:46:
called `Result::unwrap()` on an `Err` value: Closed


failures:
    runtime::apps::journal::tests::config_deadline_keeps_owned_io_pending_until_actual_late_settlement_and_retention
    runtime::displays::api_tests::body_chunks_reject_lease_drop_source_change_and_unsubscribe_before_more_author_bytes

test result: FAILED. 460 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 96.54s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
smoke: fail (exit 101)
```

## 未検証の穴
- R1 failedのため正式受入していない。display shutdownのClosedと、serverを使わない既存apps Controller fixtureのincompleteをscoped再現・切り分けする。
- A SSH/proxy/管理Vueと二server共同受入は03〜05/親、実第二UID/他OS/正式PSSは後続。

## 正式検証 R2 — GO

- committed product: `5610a54932eaa7528775d29dd1d3952a51a2f100`。外部worktree `/tmp/soda-native-live-external-omw5fkrr/worktree`、独立target、private HOME/cwd/PATH、locked/offline release。
- Rust535 passed / 0 failed / 0 ignored = persist identity cleanup3 + machines46 + server全lib463 + binary args1 + panes6 + runtime7 + terminal stream9。task別/scopedの49等はここへ重複加算しない。
- actual process12 outcomes: server2 + bridge3 + expected reject7。正常server/CLI/Unix kernel peer/current auth/HTTP/PTYを確認。binary stdout、stdinを開いたままremote EOF終了、bridgeは試験中2threads以下、長いUTF8 inert state directory、bridge切断後B PTY run継続、normal restartでentity UUID維持/newboot旧realm拒否。
- smoke exit0、external tracked clean。config32本はexact bytes/SHA `d115df30a19feec4452bada05bf039175567cc515493a6f1f11da3126aa675ff`へ復元。環境/件数/log SHAはexternal-bridge-env.json。
- successful guard: 子65logical/66variants。T1 10/T2 14/T3 5/T4 23/T5 7/cross5logical6variants/T7 1。actual compile→指定named FAILED→exact bytes/SHA復元。Core/APIの低位確認は各negative/*results.jsonへ残し、実行したcaseと失敗理由をraw logで追える。
- T7は正常owner完了をClosedへ変える同一pollを修正し、独立点検0/旧branch陰性/関連回帰成功。R1 apps fixtureはserver/bridgeを起動せずsource差分無し、committed release指定scoped2回とR2全体で成功。product変更は行わず、初回失敗の生証跡を保持した。

## 子担当AC判定

- AC2（B側）: pass。actual private endpoint/UID/Attach/Hello/EOF/malformed/失効/restart。SSHとA側接続状態は03/親の受入へ残す。
- AC3（B側）: pass。actual kernel/root proof factory/Bridge別domain/一般Cookie非昇格/role outer guard/actual Clients失効。CLI/general HTTPから自由なactor overrideを作らない。実第二UID processは未検証。
- AC4（B側）: pass。actual WS connection/run/input fence、realm/peer/instance/absolute/grace/取消・late ack/actual settlement。Aのowner/profile epoch/切替は04〜05/親へ残す。
- AC6: pass（子scope）。physical8/realm64-perlink16/共有transport64/channel16/credit64KiB/有限queue/control/期限、Source変更だけのbounded metadata、backpressure/actual read-write/join/受付済みIO保持。
- AC7（B側）: pass。bridge断だけではB PTYを止めず、B full stop/restartはnormal UUIDと新instanceを扱う。A disable/remove/stopは03/親へ残す。
- AC8（B側producer）: pass。実サービスだけの5capability、readonly tools、unsupported app/extension/artifact/credential/recursive route拒否。A契約のconsumerは未受入。
- AC9（test担当）: pass。taskcheck/cross修正再点検/guard/関連回帰/committed external production smoke。独立fresh finalはreview工程で実施する。

## 起動確認 R2（生出力）

```text
$ ./scripts/aidev smoke
smoke: 20261118-native-machine-connections/02-bridge
note: 起動確認は work 全体の性質なので、記録は親 20261118-native-machine-connections に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --machine-bridge

running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 26 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 8 tests
........
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 9 tests
.........
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 20 tests
....................
test result: ok. 20 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 9 tests
.........
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 463 tests
....................................................................................... 87/463
....................................................................................... 174/463
....................................................................................... 261/463
....................................................................................... 348/463
....................................................................................... 435/463
............................
test result: ok. 463 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 97.01s


running 1 test
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.86s


running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s


running 9 tests
.........
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.62s

{"scope": "actual native server/stdio CLI/Unix kernel peer/current auth/HTTP/PTY; SSH and A proxy pending", "server_processes": 2, "positive_bridge_processes": 3, "rejection_processes": 7, "binary_stdout_only": true, "private_home_cwd_path": true, "long_unicode_inert_state_path": true, "remote_eof_with_stdin_open": true, "bridge_at_most_two_threads": true, "bridge_disconnect_preserves_pty_run": true, "restart_preserves_entity_uuids": true, "new_boot_rejects_old_realm": true}
smoke: pass (exit 0)
```

## 未検証の穴（子scope外）

- A actual SSH owner/registry/operation、current proxy/scopes、Vue/CLIのmachine管理、二server pair→served VueとA stop/disable/removeの共同受入は兄弟03〜05/親統合。B確認だけでmachine family全体や上位Rust移行完了とはしない。
- actual第二OS UID process/他OS実機/正式PSS・CPU/desktop/Python・残work/operator/TUI等は上位計画へ残す。同UID実socket/期待owner mismatch fixtureを実第二UID試験と呼ばない。
- 正式R2のランナー報告ignored/failedは0。T2のtest-support専用auth lifecycle17/values6はsource未変更の既検証を継承し、R2は通常production featureの全libとnormal Cookie/HTTP/PTY/WS/restartを新規結線の受入に使う。

## T8 修正と回帰の陰性確認

summary Closeと方向別HalfClose、保存namespace失効、caller取消後とFS完了後の通知所有を5個別guardで検証。全guardはcompile成功後に指定試験がFAILEDとなり、元のbytes/SHAへ復元済み。累計70logical/71variants。外部正式R3は修正commit後に行う。

### summary-idle-close

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.11s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test
test runtime::bridge::service_tests::idle_summary_close_joins_its_job_and_allows_a_new_summary_on_the_same_live_link ... FAILED

failures:

---- runtime::bridge::service_tests::idle_summary_close_joins_its_job_and_allows_a_new_summary_on_the_same_live_link stdout ----

thread 'runtime::bridge::service_tests::idle_summary_close_joins_its_job_and_allows_a_new_summary_on_the_same_live_link' (2140175) panicked at crates/server/src/runtime/bridge/service_tests.rs:154:51:
called `Result::unwrap()` on an `Err` value: Busy
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::bridge::service_tests::idle_summary_close_joins_its_job_and_allows_a_new_summary_on_the_same_live_link

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 467 filtered out; finished in 0.75s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### directional-eof

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.18s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test
test runtime::bridge::service_tests::summary_peer_half_close_keeps_metadata_direction_live_until_actual_channel_close ... FAILED

failures:

---- runtime::bridge::service_tests::summary_peer_half_close_keeps_metadata_direction_live_until_actual_channel_close stdout ----

thread 'runtime::bridge::service_tests::summary_peer_half_close_keeps_metadata_direction_live_until_actual_channel_close' (2140810) panicked at crates/server/src/runtime/bridge/service_tests.rs:546:39:
called `Result::unwrap()` on an `Err` value: Custom { kind: ConnectionReset, error: "machine stream closed" }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::bridge::service_tests::summary_peer_half_close_keeps_metadata_direction_live_until_actual_channel_close

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 467 filtered out; finished in 0.04s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### namespace-current-authority

```text
warning: method `invalidate_namespace` is never used
   --> crates/server/src/runtime/storage.rs:178:31
    |
175 | impl StateFiles {
    | --------------- method in this implementation
...
178 |     pub(in crate::runtime) fn invalidate_namespace(&self) {
    |                               ^^^^^^^^^^^^^^^^^^^^
    |
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-server` (lib test) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test
test runtime::bridge::service_tests::detected_root_mode_identity_and_lock_damage_revoke_existing_ws_grants_not_only_new_link ... FAILED

failures:

---- runtime::bridge::service_tests::detected_root_mode_identity_and_lock_damage_revoke_existing_ws_grants_not_only_new_link stdout ----

thread 'runtime::bridge::service_tests::detected_root_mode_identity_and_lock_damage_revoke_existing_ws_grants_not_only_new_link' (2141424) panicked at crates/server/src/runtime/bridge/service_tests.rs:649:9:
namespace damage 0 did not seal actual current authority
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::bridge::service_tests::detected_root_mode_identity_and_lock_damage_revoke_existing_ws_grants_not_only_new_link

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 467 filtered out; finished in 1.24s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### namespace-cancel-owner

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.11s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test
test runtime::bridge::endpoint::tests::cancelled_root_validation_waiter_keeps_failure_notification_and_actual_monitor_owned ... FAILED

failures:

---- runtime::bridge::endpoint::tests::cancelled_root_validation_waiter_keeps_failure_notification_and_actual_monitor_owned stdout ----

thread 'runtime::bridge::endpoint::tests::cancelled_root_validation_waiter_keeps_failure_notification_and_actual_monitor_owned' (2142121) panicked at crates/server/src/runtime/bridge/endpoint/tests.rs:296:5:
caller cancellation lost accepted namespace invalidation
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::bridge::endpoint::tests::cancelled_root_validation_waiter_keeps_failure_notification_and_actual_monitor_owned

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 467 filtered out; finished in 2.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### namespace-notification-monitor

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 1 test
test runtime::bridge::endpoint::tests::namespace_monitor_stays_owned_after_fs_settlement_until_actual_fault_notification_finishes ... FAILED

failures:

---- runtime::bridge::endpoint::tests::namespace_monitor_stays_owned_after_fs_settlement_until_actual_fault_notification_finishes stdout ----

thread 'runtime::bridge::endpoint::tests::namespace_monitor_stays_owned_after_fs_settlement_until_actual_fault_notification_finishes' (2142789) panicked at crates/server/src/runtime/bridge/endpoint/tests.rs:333:5:
FS completion must not release pending namespace invalidation
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::bridge::endpoint::tests::namespace_monitor_stays_owned_after_fs_settlement_until_actual_fault_notification_finishes

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 467 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### 復元後の関連検証

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 6.70s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 54 tests
test runtime::bridge::endpoint::tests::endpoint_schema_rejects_aliases_unknown_version_duplicates_and_forged_address ... ok
test runtime::bridge::mux::driver::tests::graceful_close_waits_for_actual_peer_consumption ... ok
test runtime::bridge::mux::driver::tests::pending_windows_are_fair_even_when_a_lower_id_keeps_becoming_ready ... ok
test runtime::bridge::mux::tests::malformed_current_stream_id_and_wrong_link_nonce_are_rejected ... ok
test runtime::bridge::mux::tests::actual_half_close_completion_can_follow_peer_close_without_faulting_link ... ok
test runtime::bridge::mux::tests::control_outbox_is_bounded_and_phase_controls_are_not_host_forged ... ok
test runtime::bridge::mux::tests::dropping_host_control_completion_closes_only_that_physical_link ... ok
test runtime::bridge::mux::tests::normal_peer_close_preserves_consumed_eof_and_already_written_shutdown ... ok
test runtime::bridge::mux::tests::peer_close_wakes_actual_pending_read_and_waits_for_stream_drop ... ok
test runtime::bridge::mux::tests::rejected_open_acknowledges_actual_crossing_close_without_allocating_or_faulting_live_channel ... ok
test runtime::bridge::io::tests::actual_unix_fragmentation_coalescence_and_bootstrap_sequence_continuity ... ok
test runtime::bridge::mux::tests::queued_opened_survives_peer_close_and_host_abort_without_faulting_another_live_channel ... ok
test runtime::bridge::mux::tests::cancelling_owner_wait_does_not_remove_actual_join_handles ... ok
test runtime::bridge::mux::tests::opened_host_adoption_barrier_precedes_coalesced_following_data ... ok
test runtime::bridge::mux::tests::partial_three_byte_credit_progresses_a_real_async_write ... ok
test runtime::bridge::mux::tests::actual_duplex_streams_cross_credit_windows_and_close_without_losing_binary_bytes ... ok
test runtime::bridge::io::tests::malformed_header_and_truncated_payload_end_only_owned_transport ... ok
test runtime::bridge::mux::driver::tests::cold_reader_observes_closed_state_on_its_first_poll ... ok
test runtime::bridge::mux::driver::tests::idle_live_link_only_schedules_heartbeat_and_silence_deadline ... ok
test runtime::bridge::mux::driver::tests::open_and_close_deadlines_are_exact_one_shots ... ok
test runtime::bridge::endpoint::tests::cancelled_root_validation_waiter_keeps_failure_notification_and_actual_monitor_owned ... ok
test runtime::bridge::endpoint::tests::kernel_uid_mismatch_and_wrong_attach_instance_do_not_create_proof ... ok
test runtime::bridge::endpoint::tests::private_endpoint_actual_abstract_socket_kernel_peer_and_lifetime ... ok
test runtime::bridge::endpoint::tests::namespace_monitor_stays_owned_after_fs_settlement_until_actual_fault_notification_finishes ... ok
test runtime::bridge::endpoint::tests::long_state_path_does_not_expand_abstract_socket_name ... ok
test runtime::bridge::endpoint::tests::unknown_endpoint_is_not_repaired_and_stale_native_requires_actual_lock ... ok
test runtime::bridge::endpoint::tests::cancelled_io_waiter_retains_actual_statefiles_until_worker_settles ... ok
test runtime::bridge::endpoint::tests::root_replacement_invalidates_endpoint_current_and_cleanup ... ok
test runtime::bridge::endpoint::tests::cleanup_preserves_a_replaced_endpoint_and_an_inplace_other_instance ... ok
test runtime::bridge::stdio::tests::private_owned_pollable_fd_cancellation_and_drop_restore_original_flags ... ok
test runtime::bridge::endpoint::tests::endpoint_and_root_links_permissions_and_hardlinks_are_rejected ... ok
test runtime::bridge::stdio::tests::unproven_hello_nonce_or_instance_never_reaches_binary_stdout ... ok
test runtime::bridge::summary::tests::summary_utf8_and_json_escaping_stay_inside_actual_32k_wire_bound ... ok
test runtime::bridge::service::tests::actual_server_keeps_endpoint_and_file_ownership_until_accepted_io_really_settles ... ok
test runtime::bridge::realm::tests::stopping_bridge_seals_new_realms_and_resume_even_while_normal_server_is_running ... ok
test runtime::bridge::realm::tests::grace_owner_timer_revokes_without_polling_or_waiting_for_an_http_request ... ok
test runtime::bridge::realm::tests::resume_keeps_secret_and_capability_but_never_reanimates_old_actor_or_ws_lease ... ok
test runtime::bridge::realm::tests::resume_waits_for_actual_old_ws_revocation_before_publishing_detached ... ok
test runtime::bridge::realm::tests::absolute_deadline_and_actual_auth_reset_close_actor_and_clients ... ok
test runtime::bridge::realm::tests::actual_table_lock_wait_cannot_admit_a_resume_after_its_grace_deadline ... ok
test runtime::bridge::service::tests::bad_attach_is_link_local_and_cancelled_owner_wait_keeps_bootstrap_cleanup_owned ... ok
test runtime::bridge::service::tests::normal_shutdown_in_the_same_poll_as_realm_owner_completion_is_not_closed_failure ... ok
test runtime::bridge::realm::tests::actual_peer_factory_and_global_per_link_limits_are_independent_of_normal_sessions ... ok
test runtime::bridge::stdio::tests::actual_connect_attach_hello_relay_preserves_sequences_and_remote_eof_exits_with_stdin_open ... ok
test runtime::bridge::service_tests::idle_summary_close_joins_its_job_and_allows_a_new_summary_on_the_same_live_link ... ok
test runtime::bridge::service_tests::virtual_http_shares_actual_normal_transport_budget_and_busy_reject_keeps_other_channels_alive ... ok
test runtime::bridge::service_tests::actual_private_service_uses_current_bridge_actor_and_never_general_cookie ... ok
test runtime::bridge::service_tests::summary_peer_half_close_keeps_metadata_direction_live_until_actual_channel_close ... ok
test runtime::bridge::service_tests::summary_is_metadata_only_and_changes_only_on_actual_source_publication ... ok
test runtime::bridge::service_tests::actual_remote_ws_lease_fences_resize_and_returns_upgraded_io_permits_on_realm_close ... ok
test runtime::bridge::service_tests::unsupported_private_providers_and_role_crossing_are_closed_before_service ... ok
test runtime::bridge::service::tests::actual_eight_physical_links_gate_ninth_until_real_previous_link_join ... ok
test runtime::bridge::realm::tests::a_different_actual_server_instance_is_not_a_realm_factory ... ok
test runtime::bridge::service_tests::detected_root_mode_identity_and_lock_damage_revoke_existing_ws_grants_not_only_new_link ... ok

test result: ok. 54 passed; 0 failed; 0 ignored; 0 measured; 414 filtered out; finished in 0.86s

```

## 正式外部R3: NO-GO

commit45a3207、外部tracked clean/独立target/privateHOME。persist3/Core46/server467 passed、server1 failed、0 ignored。binary/integration/processは未到達。apps journal fixture finishのactual extension StopReport.complete失敗がR1から再発した。R2成功を根拠に偶発として放置せず、仮想clockを動かすjournal試験と実OS childの寿命を分離して再検証する。product apps/controllerの変更は現差分に無い。config32本のexact bytes復元済み。

```text
smoke: 20261118-native-machine-connections/02-bridge
note: 起動確認は work 全体の性質なので、記録は親 20261118-native-machine-connections に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --machine-bridge

running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 26 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 8 tests
........
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 9 tests
.........
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 20 tests
....................
test result: ok. 20 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 9 tests
.........
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 468 tests
.................................................................................. 82/468
runtime::apps::journal::tests::config_deadline_keeps_owned_io_pending_until_actual_late_settlement_and_retention --- FAILED
....................................................................................... 170/468
....................................................................................... 257/468
....................................................................................... 344/468
....................................................................................... 431/468
.....................................
failures:

---- runtime::apps::journal::tests::config_deadline_keeps_owned_io_pending_until_actual_late_settlement_and_retention stdout ----

thread 'runtime::apps::journal::tests::config_deadline_keeps_owned_io_pending_until_actual_late_settlement_and_retention' (2162587) panicked at crates/server/src/runtime/apps/tests.rs:215:9:
assertion failed: report.complete


failures:
    runtime::apps::journal::tests::config_deadline_keeps_owned_io_pending_until_actual_late_settlement_and_retention

test result: FAILED. 467 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 96.79s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
smoke: fail (exit 101)
```

## T9 journal試験の寿命分離

仮想clock前のactual拡張stop/joinを3試験に限定。journalの記録/deadline/retention/caller assertは維持、product差分なし。関連8件が成功、正式判定は次のcommitted外部R4で行う。

```text
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 8.62s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/63c617e2ffd68058/out/sodashitsu_server-63c617e2ffd68058)

running 8 tests
test runtime::apps::journal::tests::idle_worker_has_no_timer_and_does_not_keep_its_owner_alive ... ok
test runtime::apps::journal::tests::run_pending_limit_is_checked_before_acceptance_and_terminal_releases_only_its_run_slot ... ok
test runtime::apps::journal::tests::shutdown_joins_deadline_owner_rejects_queued_and_preserves_unsettled_io_as_incomplete ... ok
test runtime::apps::journal::tests::config_deadline_keeps_owned_io_pending_until_actual_late_settlement_and_retention ... ok
test runtime::apps::journal::tests::known_intent_is_read_only_conflicting_intent_and_foreign_domain_or_session_are_rejected ... ok
test runtime::apps::journal::tests::all_record_capacity_includes_config_calls_and_unsettled_config_without_early_eviction ... ok
test runtime::apps::journal::tests::owned_deadline_worker_settles_unobserved_queued_and_sent_calls_with_actual_delivery ... ok
test runtime::apps::journal::tests::session_rate_is_shared_across_runs_and_recovers_without_replaying_known_calls ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 460 filtered out; finished in 2.07s

```

## 正式外部R4: GO（B側slice）

product commit `9c63fe7e05b22bdd5b99c28b28d597ef0287cfe1`、独立worktree/target/privateHOME。Rust540/0failed/0ignored（persist3/Core46/serverlib468/args1/panes6/runtime7/terminal9）＋実process12（server2/positive bridge3/reject7）=552 outcomes。全32恒久smoke設定exact bytes復元、外部tracked clean。生log SHA256 `6b1639056304dfad8d378f3b6fec592732c35aaf438e93794436e6c1af181d1a`。T8の2mustをactual回帰5件/陰性5guardで確認し、T9の3clock試験も含む全current libを実行済み。過去R1/R3の失敗は履歴のまま保持する。A SSH/proxy/Vue、実第二UID process、他OS/正式性能はこの子では未検証であり親/後続へ残す。

```text
smoke: 20261118-native-machine-connections/02-bridge
note: 起動確認は work 全体の性質なので、記録は親 20261118-native-machine-connections に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --machine-bridge

running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 26 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 8 tests
........
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 9 tests
.........
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 20 tests
....................
test result: ok. 20 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s


running 9 tests
.........
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 468 tests
....................................................................................... 87/468
....................................................................................... 174/468
....................................................................................... 261/468
....................................................................................... 348/468
....................................................................................... 435/468
.................................
test result: ok. 468 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 97.32s


running 1 test
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.86s


running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s


running 9 tests
.........
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.70s

{"scope": "actual native server/stdio CLI/Unix kernel peer/current auth/HTTP/PTY; SSH and A proxy pending", "server_processes": 2, "positive_bridge_processes": 3, "rejection_processes": 7, "binary_stdout_only": true, "private_home_cwd_path": true, "long_unicode_inert_state_path": true, "remote_eof_with_stdin_open": true, "bridge_at_most_two_threads": true, "bridge_disconnect_preserves_pty_run": true, "restart_preserves_entity_uuids": true, "new_boot_rejects_old_realm": true}
smoke: pass (exit 0)
```
