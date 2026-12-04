# 検証記録: 通常CLI/TUIの会話固定とメモ

## 実装前の基線（新機能の受入ではない）

製品base bb43022aと同じRust実装の固定normal pair（前work正式受入済みsoda f9b47d6a...、sodactl ef8054e8...）で既存work-memory入口を直接実行。private user/mount/net/pid・HOME/state/portのみ、buildなし。通常PTY/CLIフック→HTTPの固定/メモ/版付き更新/別pane分離/通常再起動/再固定/実体差替え拒否が通過。この環境でstable directory handleを含む既存基盤が使えることを確認した。新しいnormal binding/memo CLI/TUIはまだ実装していない。[receipt](evidence/baseline-work-binding-v1.json)

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc python3 .git/aidev-notification-fixtures/local-work-binding-primary/run-private-command-v1.py python3 scripts/smoke_pane_invocation.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t4-normal-v2/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t4-normal-v2/sodactl --work-memory
native pane invocation smoke passed: actual PTYs and CLI, scoped authentication, 16 local slots, normal HTTP/PTY, restart and cleanup
native agent report smoke passed: two real panes, official Claude and Codex input, local HTTP, cross-pane denial and normal restart
native work binding smoke passed: real PTY and CLI, configured project, local authentication, durable revision and clear, physical replacement denial, normal restarts
native work memory smoke passed: actual PTYs and hooks, create, versioned update, independent panes, restart, rebind and physical replacement denial

```

## 失敗の証跡

この実装前基線では失敗していない。

## 未検証の穴

新しい通常CLI/TUIと確認意図の前段保護、関連回帰/負対照/正式smoke/最終レビューは後工程で行う。

## 実装前sourceの固定

- rootが全製品source1878件のSHA-256とmodeを取得。`source-freeze-before-t1-v1.json`のSHA-256は`0192ca4a0cc65c215a8df8d5d1c7d0b73871dc6474ff7e68b6612a94f6530943`で、前work正式配布のt4-v4と完全一致。上流文書だけが変更されており、新機能の受入件数には加算しない。

## T1途中のコンパイル確認（受入ではない）

- 全製品author STOP後にprotocol/serverだけ整形し、source1878件SHA/modeを固定。`t1-scaffold-v1` SHA `5cd5308a39f2dfc099c616451ccd6a4968b28f8f422417702abd175e766ee4b5`。release/locked/no-runを実行し、5.282秒・終了101。実行前後source一致。まだHTTP未結線の骨格段階で、受入・負対照・回帰の失敗件数には加算しない。
- protocol本文hashのhex書式でE0277。sha2 0.11の返すArrayにはLowerHex実装がなく、既存Version::ofのbyte毎の書式を再利用して修正する。新しいTerra medium contextへ未完了T1を引継ぎ、以後の編集を再開した。

```text
   Compiling sodashitsu-protocol v0.1.0 (/workspaces/sodashiitsu-rust/crates/protocol)
warning: unused import: `STANDARD`
 --> third_party/alacritty_terminal/src/term/kitty_graphics.rs:5:69
  |
5 |     engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
  |                                                                     ^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `alacritty_terminal` (lib) generated 1 warning (run `cargo fix --lib -p alacritty_terminal` to apply 1 suggestion)
error[E0277]: the trait bound `Array<u8, UInt<UInt<UInt<UInt<_, B0>, B0>, B0>, B0>>: LowerHex` is not satisfied
   --> crates/protocol/src/work_memory.rs:319:25
    |
319 |             if format!("{digest:x}") != version.as_str() {
    |                         ^^^^^^^^^^ the trait `LowerHex` is not implemented for `Array<u8, UInt<UInt<UInt<UInt<UInt<_, B0>, B0>, B0>, B0>, B0>>`
    |
    = help: the following other types implement trait `LowerHex`:
              &T
              &mut T
              Braced
              Hyphenated
              Saturating<T>
              Simple
              Urn
              Wrapping<T>
            and 17 others
    = note: the full name for the type has been written to '/workspaces/sodashiitsu-rust/target/release/build/sodashitsu-protocol/e5888a921b52cef2/out/sodashitsu_protocol-e5888a921b52cef2.long-type-3646117965939505688.txt'
    = note: consider using `--verbose` to print the full type name to the console

For more information about this error, try `rustc --explain E0277`.
error: could not compile `sodashitsu-protocol` (lib) due to 1 previous error
```

## T1 v2の最初の正例（T1は検証継続中）

- 全製品author STOP、整形後source1878件のfreeze SHA `7e3c0a0b3fc1660e4611ddf1acc1249b0a9b28bfcb30890ab540aaa319ba102a`。release/locked server libtest compile PASS519.640秒、既存targetを再利用。保存済みcandidate server-testsは118343760 bytes・0755・SHA `6ffbfa1824bd1e9c8e64c8e6ac0d5593a42852e57742d1c7dee5865fd6a6e476`。
- private HOME/XDG/agent設定とuser/mount/net/pid/実PTYの隔離で、対象4moduleとcallerの37件を選び実行、37 PASS/0 FAIL・7.939秒（本体7.80秒）。全1524件を走らせたと誤記せず、新規ABA/実公開前失効のcaseを選択に含めたことをmanifestで検査した。
- Protocolは170 unit +5 frames +9 native JSON =184件 PASS/0 FAIL、30.387秒（compile込み）。doc-test0は加算しない。共有の相関・digestと旧shape拒否の試験を含む。fixture Python構文PASS。全実行後に同じfull source freezeのSHA/mode一致を確認した。重複再実行を件数へ足し上げない。
- 残っていた実WS/別owner/ended/unreported/global128の6 HTTP試験をTerraがprivate sidecarに準備してSTOPし、rootが統合。接続失効後のreplyはcheck_triggerがNotFoundを返す既存分岐を原文照合し、実byte未変更を先にassertした上で404 work_not_foundを期待する。v3とのsource比較はHTTP試験2ファイルだけで、製品codeは不変。v3 freeze SHA `15484d07154a6f3b10ba2277fa06c2ca7cc3df6f2fb3051eed47a326801b8a59`、新compile中。

```text
selected scoped server cases: 37

running 37 tests
test runtime::caller::tests::stopped_clients_reject_a_previously_valid_actual_session ... ok
test runtime::caller::tests::actual_login_creates_session_caller_and_bootstrap_token_is_not_a_session ... ok
test runtime::caller::tests::actual_logout_and_rotation_revoke_existing_caller_clones ... ok
test runtime::panes::hub::topology::tests::reports::binding_http::expired_preparation_is_pruned_before_lookup ... ok
test runtime::panes::hub::topology::tests::reports::binding_http::actual_http_disconnect_cancels_before_work_binding_publishes ... ok
test runtime::panes::hub::topology::tests::reports::binding_http::actual_http_work_binding_accepts_current_cookie_scope_and_expected_revision ... ok
test runtime::panes::hub::topology::tests::reports::binding_http::prepared_set_rejects_same_run_report_aba_without_writing ... ok
test runtime::panes::hub::topology::tests::reports::binding_http::prepared_target_rejects_project_configuration_aba ... ok
test runtime::panes::hub::topology::tests::reports::binding_http::prepared_context_session_capacity_and_single_consumption ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::completed_work_binding_does_not_report_bound_after_physical_project_changes ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::local_work_memory_requires_current_parent_revision_and_physical_project ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_does_not_prepare_in_a_symlinked_stage_and_keeps_reads_available ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_and_binding_clear_share_the_writer_and_cancel_unpublished_data ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_has_count_size_mode_and_link_boundaries ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_reads_without_creation_and_competes_by_content_version ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_rechecks_count_with_owned_preparation_present ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_rechecks_directory_and_allows_pty_while_write_waits ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_file_lease_orders_independent_owners_before_version_check ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_recovers_when_preparation_has_abandoned_owned_shape ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_refuses_a_link_installed_after_write_authorization ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::recreated_project_loses_binding_even_when_the_filesystem_reuses_the_inode ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::work_binding_actual_rename_failure_preserves_the_competing_entry ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::work_binding_rechecks_authority_and_physical_project_at_actual_commit ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::work_binding_rejects_a_filesystem_without_durable_directory_handles ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::work_binding_serializes_cas_and_refuses_tampered_state_without_repair ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::work_binding_shutdown_keeps_the_actual_state_lease_until_accepted_io_finishes ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::work_binding_store_pins_project_and_allows_explicit_revision_checked_rebinding ... ok
test runtime::panes::hub::topology::tests::reports::memory_http::actual_http_memory_report_change_before_publication_preserves_bytes ... ok
test runtime::panes::hub::topology::tests::reports::memory_http::actual_http_work_memory_binds_body_slots_before_read_and_recovers_on_disconnect ... ok
test runtime::panes::hub::topology::tests::reports::memory_http::actual_http_work_memory_checks_authority_and_round_trips_maximum_escaping ... ok
test runtime::panes::hub::topology::tests::reports::memory_http::actual_http_work_memory_revoked_after_rename_reveals_no_effect_until_new_login ... ok
test runtime::panes::hub::topology::tests::reports::work_binding_scope::current_report_proof_tracks_parent_transitions_independently_of_the_run ... ok
test runtime::panes::hub::topology::tests::reports::binding_http::actual_http_work_binding_preserves_unknown_effect_code_for_owned_commit ... ok
test runtime::panes::hub::topology::tests::reports::work_binding_scope::natural_exit_retires_run_proof_without_a_hub_status_refresh ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_after_deadline_reports_unknown_and_preserves_actual_bytes ... ok
test runtime::panes::hub::topology::tests::reports::work_binding_scope::report_proof_is_not_transferable_and_is_revoked_at_logout ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::work_binding_cancellation_and_unknown_publication_hold_permits_until_settled ... ok

test result: ok. 37 passed; 0 failed; 0 ignored; 0 measured; 1487 filtered out; finished in 7.80s

```

## T1 v3中断とv4再検証

- v3は既知のtaskcheck R1 should1（残り時間表示）の修正を取り込むためroot所有cargoを親argvとPIDで照合してSIGINT。285.616秒・子return -2 / wrapper254。型エラー/試験失敗/負対照とは数えない。子cargo/rustc終了とsource SHA/mode一致を確認してからTerraが最小修正。
- T1 taskcheck R2指摘0。整形後のv4 full source1878件SHA `63c58255a4fa4a8e48fdcee4fc45bac696c9369d6bc3bf4ab4c19aaaf0996c9d`を固定してrelease/locked compileを開始。現時点でv4の試験PASSとは扱わない。

## T1 v4の正例と独立再点検

- release/locked server libtest compile PASS422.004秒。source freeze1878件SHA `63c58255a4fa4a8e48fdcee4fc45bac696c9369d6bc3bf4ab4c19aaaf0996c9d`の実行前後一致。独立taskcheck R2指摘0。
- 追加の別owner・実WS切断・未報告/ended解除・global128上限・実残存時間の7ケースと、独立operatorメモ/bridge拒否4ケースを含む48 server件 PASS/0 FAIL・10.956秒。全1531のうち選択した48件であり、無関係な1483件は未実行。前の37件を再加算しない。Protocol184件は変更なしのまま、現時点の重複を除くRust正例は232件。
- 正例server-testsをprivate immutable hardlinkで保存。118667608 bytes・0755・SHA `1536e0bfd02771e8714e6cd88c17846625965babda26415f076c3210ad71eda1`、後続NCの同じ正例再実行に使う。

```text
selected scoped server cases: 48

running 48 tests
test runtime::bridge::service_tests::verified_bridge_session_cannot_submit_a_local_work_binding ... ok
test runtime::caller::tests::actual_login_creates_session_caller_and_bootstrap_token_is_not_a_session ... ok
test runtime::caller::tests::actual_logout_and_rotation_revoke_existing_caller_clones ... ok
test runtime::caller::tests::stopped_clients_reject_a_previously_valid_actual_session ... ok
test runtime::panes::hub::topology::tests::reports::binding_http::actual_http_disconnect_cancels_before_work_binding_publishes ... ok
test runtime::panes::hub::topology::tests::reports::binding_http::actual_http_work_binding_accepts_current_cookie_scope_and_expected_revision ... ok
test runtime::bridge::service_tests::operator_memory::operator_project_memory_holds_its_physical_slot_after_the_observer_is_cancelled ... ok
test runtime::bridge::service_tests::operator_memory::operator_project_memory_bridge_holds_shared_slots_and_refuses_replaced_areas ... ok
test runtime::panes::hub::topology::tests::reports::binding_http::binding_confirmation_closed_actual_websocket_prunes_preparation ... ok
test runtime::panes::hub::topology::tests::reports::binding_http::binding_confirmation_ended_clear_and_report_change_fence ... ok
test runtime::bridge::service_tests::operator_memory::operator_project_memory_bridge_uses_the_original_b_pane_and_serializes_commits ... ok
test runtime::panes::hub::topology::tests::reports::binding_http::binding_confirmation_other_owner_cannot_consume_preparation ... ok
test runtime::panes::hub::topology::tests::reports::binding_http::expired_preparation_is_pruned_before_lookup ... ok
test runtime::panes::hub::topology::tests::reports::binding_http::binding_confirmation_unreported_clear_uses_current_run_and_report ... ok
test runtime::panes::hub::topology::tests::reports::binding_http::prepare_reply_reports_remaining_registered_lifetime_after_delay ... ok
test runtime::panes::hub::topology::tests::reports::binding_http::prepared_context_session_capacity_and_single_consumption ... ok
test runtime::panes::hub::topology::tests::reports::binding_http::prepared_set_rejects_same_run_report_aba_without_writing ... ok
test runtime::panes::hub::topology::tests::reports::binding_http::prepared_target_rejects_project_configuration_aba ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::completed_work_binding_does_not_report_bound_after_physical_project_changes ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::local_work_memory_requires_current_parent_revision_and_physical_project ... ok
test runtime::panes::hub::topology::tests::reports::binding_http::binding_confirmation_global_capacity_prunes_logged_out_owner ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_and_binding_clear_share_the_writer_and_cancel_unpublished_data ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_does_not_prepare_in_a_symlinked_stage_and_keeps_reads_available ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_has_count_size_mode_and_link_boundaries ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_reads_without_creation_and_competes_by_content_version ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_rechecks_count_with_owned_preparation_present ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_rechecks_directory_and_allows_pty_while_write_waits ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_file_lease_orders_independent_owners_before_version_check ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_recovers_when_preparation_has_abandoned_owned_shape ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_refuses_a_link_installed_after_write_authorization ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::recreated_project_loses_binding_even_when_the_filesystem_reuses_the_inode ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::work_binding_actual_rename_failure_preserves_the_competing_entry ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::work_binding_rechecks_authority_and_physical_project_at_actual_commit ... ok
test runtime::panes::hub::topology::tests::reports::binding_http::actual_http_work_binding_preserves_unknown_effect_code_for_owned_commit ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::work_binding_rejects_a_filesystem_without_durable_directory_handles ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::work_binding_serializes_cas_and_refuses_tampered_state_without_repair ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::work_binding_shutdown_keeps_the_actual_state_lease_until_accepted_io_finishes ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::work_binding_store_pins_project_and_allows_explicit_revision_checked_rebinding ... ok
test runtime::panes::hub::topology::tests::reports::memory_http::actual_http_memory_report_change_before_publication_preserves_bytes ... ok
test runtime::panes::hub::topology::tests::reports::memory_http::actual_http_work_memory_binds_body_slots_before_read_and_recovers_on_disconnect ... ok
test runtime::panes::hub::topology::tests::reports::memory_http::actual_http_work_memory_checks_authority_and_round_trips_maximum_escaping ... ok
test runtime::panes::hub::topology::tests::reports::memory_http::actual_http_work_memory_revoked_after_rename_reveals_no_effect_until_new_login ... ok
test runtime::panes::hub::topology::tests::reports::memory_http::memory_confirmation_actual_websocket_closes_before_publication_preserves_bytes ... ok
test runtime::panes::hub::topology::tests::reports::work_binding_scope::natural_exit_retires_run_proof_without_a_hub_status_refresh ... ok
test runtime::panes::hub::topology::tests::reports::work_binding_scope::current_report_proof_tracks_parent_transitions_independently_of_the_run ... ok
test runtime::panes::hub::topology::tests::reports::work_binding_scope::report_proof_is_not_transferable_and_is_revoked_at_logout ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::memory::work_memory_after_deadline_reports_unknown_and_preserves_actual_bytes ... ok
test runtime::panes::hub::topology::tests::reports::binding_storage::work_binding_cancellation_and_unknown_publication_hold_permits_until_settled ... ok

test result: ok. 48 passed; 0 failed; 0 ignored; 0 measured; 1483 filtered out; finished in 10.83s

```

## T1 N1 — 準備した会話proofを受付時の再捕捉へ戻す負対照

- 変更は `work_binding/mod.rs::submit_prepared` のジョブへ渡すproofの出所だけ。確認IDが保持するproofを使わず、同scopeの現在のHub proofを捕捉した。ほかの期待版、対象PJ、ownerとpublish guardは維持。
- NC source1878件SHA `458b95d8dad8ae4c4fa1ef4b5f92ac5fde03d3cc4139f5a454757d6fe6102f60`、コンパイルを含め416.171秒。実HTTPの旧確認拒否assertで200対409のFAIL101、実行前後mutant freeze一致。単なるコンパイル失敗ではない。
- finallyで元bytes/modeへ復元し、full freeze `63c58255a4fa4a8e48fdcee4fc45bac696c9369d6bc3bf4ab4c19aaaf0996c9d`一致。同じ保存済み正例SHA `1536e0bfd02771e8714e6cd88c17846625965babda26415f076c3210ad71eda1`で同じ試験を別の隔離namespaceへ再実行、PASS0.548秒。ケース数へ再加算しない。

```text

running 1 test
test runtime::panes::hub::topology::tests::reports::binding_http::prepared_set_rejects_same_run_report_aba_without_writing ... FAILED

failures:

---- runtime::panes::hub::topology::tests::reports::binding_http::prepared_set_rejects_same_run_report_aba_without_writing stdout ----

thread 'runtime::panes::hub::topology::tests::reports::binding_http::prepared_set_rejects_same_run_report_aba_without_writing' (961) panicked at crates/server/src/runtime/panes/tests/../../http/work/binding_tests.rs:20:5:
assertion `left == right` failed
  left: 200
 right: 409
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::topology::tests::reports::binding_http::prepared_set_rejects_same_run_report_aba_without_writing

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1530 filtered out; finished in 0.06s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T1 N2 — 実ファイル置換の公開guardを外す負対照

- `memory.rs::perform` のpublisherから `job.publish` だけを外し `rename()` を直接呼ぶ。early authorizationとnamespace検査、直前の試験gate、期待本文版は維持した。
- NC source SHA `3a08676e8a72df08ddc6e7229db42834397ef1f4cba084eceb51de6c4a2dee94`、415.854秒（compile込み）で会話交代と実WS切断の2件とも実bytes未変更assertがFAIL101。HTTP statusより先のassertで、実際の本文がoriginalからreplacementへ変更されたことを観測した。
- 実行前後のmutant freeze一致、元bytes/modeとfull baseline `63c58255a4fa4a8e48fdcee4fc45bac696c9369d6bc3bf4ab4c19aaaf0996c9d`への復元一致。同じ保存済み正例SHA `1536e0bfd02771e8714e6cd88c17846625965babda26415f076c3210ad71eda1`で2件とも再通過、0.719秒。再通過を新規件数へ加算しない。

```text

running 2 tests
test runtime::panes::hub::topology::tests::reports::memory_http::actual_http_memory_report_change_before_publication_preserves_bytes ... FAILED
test runtime::panes::hub::topology::tests::reports::memory_http::memory_confirmation_actual_websocket_closes_before_publication_preserves_bytes ... FAILED

failures:

---- runtime::panes::hub::topology::tests::reports::memory_http::actual_http_memory_report_change_before_publication_preserves_bytes stdout ----

thread 'runtime::panes::hub::topology::tests::reports::memory_http::actual_http_memory_report_change_before_publication_preserves_bytes' (961) panicked at crates/server/src/runtime/panes/tests/../../http/work/memory_tests.rs:311:5:
assertion `left == right` failed
  left: [114, 101, 112, 108, 97, 99, 101, 109, 101, 110, 116]
 right: [111, 114, 105, 103, 105, 110, 97, 108]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- runtime::panes::hub::topology::tests::reports::memory_http::memory_confirmation_actual_websocket_closes_before_publication_preserves_bytes stdout ----

thread 'runtime::panes::hub::topology::tests::reports::memory_http::memory_confirmation_actual_websocket_closes_before_publication_preserves_bytes' (972) panicked at crates/server/src/runtime/panes/tests/../../http/work/memory_tests.rs:391:5:
assertion `left == right` failed
  left: [114, 101, 112, 108, 97, 99, 101, 109, 101, 110, 116]
 right: [111, 114, 105, 103, 105, 110, 97, 108]


failures:
    runtime::panes::hub::topology::tests::reports::memory_http::actual_http_memory_report_change_before_publication_preserves_bytes
    runtime::panes::hub::topology::tests::reports::memory_http::memory_confirmation_actual_websocket_closes_before_publication_preserves_bytes

test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 1529 filtered out; finished in 0.12s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T1 期限表示の回帰の負対照

- `transaction.rs::check_reply` の `Some(remaining as u64)` だけを `Some(300_000)` へ戻す。発行期限、0ms拒否と他の全guardは維持。
- NC source SHA `aad448c8743b86d2d224b4fd0e455255e5d2362c05509e3f77bc1688b224d891`、409.077秒（compile込み）で75ms保留した実HTTP応答の残存時間assertがFAIL101。実行前後のmutant freeze一致。
- 元bytes/mode/full baseline `63c58255a4fa4a8e48fdcee4fc45bac696c9369d6bc3bf4ab4c19aaaf0996c9d`へ復元一致。同じ正例SHA `1536e0bfd02771e8714e6cd88c17846625965babda26415f076c3210ad71eda1`で同じcase再通過、0.685秒。sourceを戻してから正例をbuildし直してすり替える手順は使っていない。
- 正例source全体の `cargo fmt -- --check` PASS14.526秒。配布用soda/sodactlのrelease/locked buildを開始し、実PTY/HTTPの基線を次に確認する。shared targetのserver libtestは最後のNCで負例なので、試験の再使用には保存済み正例を指定する。

```text

running 1 test
test runtime::panes::hub::topology::tests::reports::binding_http::prepare_reply_reports_remaining_registered_lifetime_after_delay ... FAILED

failures:

---- runtime::panes::hub::topology::tests::reports::binding_http::prepare_reply_reports_remaining_registered_lifetime_after_delay stdout ----

thread 'runtime::panes::hub::topology::tests::reports::binding_http::prepare_reply_reports_remaining_registered_lifetime_after_delay' (961) panicked at crates/server/src/runtime/panes/tests/../../http/work/binding_tests.rs:71:5:
assertion failed: (1..300_000).contains(&remaining)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::panes::hub::topology::tests::reports::binding_http::prepare_reply_reports_remaining_registered_lifetime_after_delay

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1530 filtered out; finished in 0.15s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

## T1 実配布pairの基線とタスク完了

- 正例source1878件 SHA `63c58255a4fa4a8e48fdcee4fc45bac696c9369d6bc3bf4ab4c19aaaf0996c9d`から `cargo build --release --locked -p sodashitsu-server -p sodactl --bins` PASS262.048秒。新しいdebug/全量targetは作らず既存releaseを再使用。
- 固定pair: soda78544536 bytes・0755・SHA `e5924e54a129495ad77a0689484c10ac1ef446f9f91205afe44efede6af00d38`、sodactl13413944 bytes・0755・SHA `72a92b7432ccab7961754f72e30223e0ce7fcee8b6b2d9253f07490660dac230`。
- `smoke_pane_invocation.py FIXED_SODA FIXED_CLI --work-memory` をprivate HOME/state/tmpとuser/mount/net/pid namespaceで実行、3.783秒PASS。実内PTY、pane用CLI/正規report-hook、通常cookie HTTP、メモ版付き保存、分離、解除、PJ実体差替え、通常再起動後の再報告・再読取の既存4群を確認。新しい通常binding CLI/TUIはT2/T3であり、本smokeで完成としない。
- 実行前後のfull source SHA/mode一致。T1の独立点検R2指摘0、Rust232件、3変異の狙ったFAIL101、同じ正例再通過、fmt/diff検査と合わせT1のみ完了とする。全11 ACと全体の受入率はここでは増やさず、後続の一般利用入口と正式スモークを待つ。

```text
native pane invocation smoke passed: actual PTYs and CLI, scoped authentication, 16 local slots, normal HTTP/PTY, restart and cleanup
native agent report smoke passed: two real panes, official Claude and Codex input, local HTTP, cross-pane denial and normal restart
native work binding smoke passed: real PTY and CLI, configured project, local authentication, durable revision and clear, physical replacement denial, normal restarts
native work memory smoke passed: actual PTYs and hooks, create, versioned update, independent panes, restart, rebind and physical replacement denial
```

## T2 通常CLI・独立点検・実サーバー検証

- `workspace binding status/prepare set/prepare clear/set/clear` と `workspace memory context/list/read/write` を通常Cookie/TLS/Origin経路へ追加。確認IDは同一sessionの別process間で使い、接続IDはnull。メモ入力はraw UTF-8 256KiB、共有decoderで応答の元・確認ID・固定版・本文hashを照合する。
- 初回全package実行は既存plugin_managedの3件で停止。`--no-fail-fast` の最終実行は **142 PASS / 3 FAIL**。今回のunit3件とCLI integration4件は全PASS。既存の失敗はすべてConfigurationUnsafe。代表のreadonly project list試験を、変更前T1固定CLIをprivate mountで同じ実行パスへ束縛して2条件で再実行し、同じassertでFAILを確認した。root user namespaceで祖先ディレクトリの所有者検査が働く環境問題の仮説であり、未証明の原因を確定せず、既存3件を合格扱いしない。追加の切分けは行わない。
- 実サーバーはT1固定soda、CLIはT2正例のSHA固定実行物。既存の実PTY/hook/restart設備のbinding/memory要求だけを通常CLIの別processへ置換したprivate fixture。CRLF/TAB/日本語、B→A→Bの固定先変更と各revision、メモ初回作成・版付き更新・競合拒否・別pane分離・解除・物理PJ差替え拒否・通常再起動後の同会話再報告/読取りを確認。v3 PASS4.002秒。これはT4の公開smokeや両通常TUI受入の代用にはしない。
- fixture初回はPython `read_text()` がCRLFを変換して比較失敗。実ファイル `read_bytes()` 比較へ直して再実行PASS。製品変更なし。v2 PASS後、未確認の別PJへのretargetを追加したv3が最終入力。
- Terra mediumの独立T2 taskcheck R1は指摘0。full source1880件 SHA `4e91ba56d7bb3659ccf6bc053b05e227437268088f0eacef9e50d997ae5f74c1`。以下の負対照でsource bytes/modeを完全復元し、保存済みの同じ正例unit binaryで再通過。全体進捗/全ACはT3/T4待ち。

### T2 負対照 auth

変更送出後401のphase検査のみを外し、rejectedにするとunknown期待assertでFAIL101。 同じ保存済み正例でPASS。変異/復元を新規合格件数に加えない。

```text
running 1 test
test workspace::work::tests::mutation_auth_and_mismatched_reply_are_unknown ... FAILED

failures:

---- workspace::work::tests::mutation_auth_and_mismatched_reply_are_unknown stdout ----

thread 'workspace::work::tests::mutation_auth_and_mismatched_reply_are_unknown' (875) panicked at crates/sodactl/src/workspace/work.rs:544:9:
assertion `left == right` failed
  left: ("rejected", 3)
 right: ("unknown", 3)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    workspace::work::tests::mutation_auth_and_mismatched_reply_are_unknown

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 94 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```

### T2 負対照 stdin

不正option/URLの検査をstdin読取り後へ戻し、stdin read回数0期待に対し1でFAIL101。 同じ保存済み正例でPASS。変異/復元を新規合格件数に加えない。

```text
running 1 test
test workspace::work::tests::invalid_write_options_and_url_do_not_read_stdin ... FAILED

failures:

---- workspace::work::tests::invalid_write_options_and_url_do_not_read_stdin stdout ----

thread 'workspace::work::tests::invalid_write_options_and_url_do_not_read_stdin' (875) panicked at crates/sodactl/src/workspace/work.rs:519:13:
assertion `left == right` failed
  left: 1
 right: 0
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    workspace::work::tests::invalid_write_options_and_url_do_not_read_stdin

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 94 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```
