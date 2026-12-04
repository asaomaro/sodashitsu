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

## T3 結合実装・単体正例（正式配布経路は継続中）

- 通常TUIのCtrl+B b、実管理接続付きHTTP、固定・確認・メモ編集、Signalsが所有する一回送出ジョブ、4件の本文なし記録、保持下書き・明示再読取り/採用を結線。Editorは既存raw UTF-8/CRLF処理に利用別上限を指定。
- compile-v1は既存machine/ownership_testsのSignals初期化に新field2件がなくE0063。rootが初期化だけを追記してcompile-v2 PASS69.452秒、既存全TUI399件PASS2.683秒。
- T3独立点検R1 must1（非表示draftの無確認破棄）を修正。全draftの対象付き行、破棄前の別入力確認、保持/破棄・pending中の保護の限定試験を追加。R2指摘0。
- compile-v3 PASS69.485秒、TUI全 **401件PASS**2.664秒（v2との重複を加算しない）。全source1883件SHA `28d791aee87c59e9505dcca9afb2b0703898bf2413598820c224a04a3b8be28c` を凍結。正例binaryをコピー保存し、これから採用fenceと破棄確認の実負対照・同一正例再通過、実配布TUI経路を検証する。T3はまだ未完了。

### T3 実負対照 adoption

画面世代の採用照合だけを外すとcase10（別のactive screen）でFAIL101、64.884秒。変異のfull freezeを検査し、bytes/modeと全baseline28d791へ完全復元。同じ保存済み正例e2314f2bでPASS。

```text
running 1 test
test view::tab::local_work::state::tests::altered_identity_or_content_never_adopts ... FAILED

failures:

---- view::tab::local_work::state::tests::altered_identity_or_content_never_adopts stdout ----

thread 'view::tab::local_work::state::tests::altered_identity_or_content_never_adopts' (516) panicked at crates/tui/src/view/tab/local_work/state.rs:294:13:
case 10
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::local_work::state::tests::altered_identity_or_content_never_adopts

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 400 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

### T3 実負対照 discard

下書きの即時削除へ戻すと実draftの存在assertでFAIL101、61.827秒。変異のfull freezeを検査し、bytes/modeと全baseline28d791へ完全復元。同じ保存済み正例e2314f2bでPASS。

```text
running 1 test
test view::tab::local_work::tests::visible_unsaved_draft_requires_fresh_visible_confirmation_before_discard ... FAILED

failures:

---- view::tab::local_work::tests::visible_unsaved_draft_requires_fresh_visible_confirmation_before_discard stdout ----

thread 'view::tab::local_work::tests::visible_unsaved_draft_requires_fresh_visible_confirmation_before_discard' (516) panicked at crates/tui/src/view/tab/local_work.rs:1186:9:
assertion failed: p.draft.is_some()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::local_work::tests::visible_unsaved_draft_requires_fresh_visible_confirmation_before_discard

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 400 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

## T3 明示採用の現在性と最終単体正例

- rootがe/a/新規名/置換確認後の明示採用にも、観測時と同じ確認IDでサーバーのbinding checkを通す読取りジョブを追加。画面離脱でcheck待ちを取消し、応答後の元・観測ID・期限を再検査してから新しいdraftを作る。結果不明の過去記録は成功へ書き換えない。
- 上記の「check前に観測だけで下書きを作らない」「別owner・期限切れを使わない」試験を追加。最終TUI全 **402件PASS**（compileを含む68.377秒、実試験2.44秒）。source1883件SHA `08e0d9d7929348aa146dcfeb6c46e23b59e4580161ac17059173daec82601444`、保存済み正例binary SHA `419beeb0438a2de9725057054a7cc910b06cfa53b53990ca090089a02bd79552`・0700・15709992 bytes。v2/v3の繰返しは件数に足さない。
- この差分はT3 taskcheck上限2巡後の結合補強で、cross/fresh finalに提示する。配布用buildと実TUI確認は継続中。

## T3 実配布pair・通常TTY/PTYの検証

- 正例v4 sourceから通常配布build PASS260.712秒。soda SHA `0e139a9c8d2cc9499dd8d97fced4abc7b17308e90fcd0db663d09413fdb31751`・79101568 bytes・0755、sodactl SHA `3be8b12df2c0e82fae2c8ecbbb46b09c206d122d50c22908fbb0ba1de137f5c6`・13558144 bytes・0755。
- basic-v4/v4bはprivate HOMEによるPython user-site無効化でparamiko import以前に停止し、製品を実行していない。既存のreadonly site-packagesをPYTHONPATHへ明示し、bytecode書込みを止めたv4cが正式入力。実資格情報・実stateは不使用。
- **basic-v4c PASS15.403秒**。引数なし/明示state-dirの両通常入口、実TTY/内PTY、実子プロセスからの正規report-hook、PJ設定→固定準備→単独y。Enter・paste y・同read yyでは確定しない。メモ作成、日本語/CRLF/TAB、保存後同context check、記録再読取り/明示採用、版付き更新、解除、最新描画/ACK後の同PTY実受信、本文・CtrlSの背後非流出を確認。
- **edges-v4 PASS15.806秒**。実HTTPのwrite応答だけを8秒遮断し、実ファイル公開後にUnknownを追跡。同名の一致した本文を再読取りしても過去記録を成功へ変えず、未保存/試行済み下書きの置換は初期Enterで保持し、別の単独yと現在性checkで明示採用。メモPOSTはlist/write/read/writeの正確な4回で、自動再送なし。
- この後、記録のOutcome優先表示・完全ID/hashの詳細画面、保持した下書きの旧owner見出し、対象を取得できない開口で入力を再評価する限定改善をまとめた。v5で再検証し、T4の狭幅/resize・run/接続交代・正式外部worktreeとcross/freshを続ける。T3はまだ未チェック。

## T3 run交代の読取り後検査（実結合で発見、修正継続）

- v5の記録詳細/旧owner見出しの限定改善は全403件PASS70.183秒（実試験2.46秒）。通常pairはv5ではまだ再buildしていない。
- v4固定pairでread応答をproxyに保持し、実paneをstop/startして異なるrunへ交代させた。最初の実行は既存初期resize ACK設備の待機で本操作前に停止。2回目は実ACK/fence後に進み、**遅れて届いた旧本文が読取画面に現れる**ことを確認してFAIL25.414秒。これは今回の製品不具合であり、baseline失敗として除外しない。
- rootがメモlist/readの返信後・表示採用前に、実runの一致と同じ確認IDのbinding checkを検査するbarrierを追加。run/report/PJ/接続の証明が古い場合は本文を採用せず、旧下書きを不可逆に退役して明示再選択の画面へ移す。接続のTransport断は送出ジョブを保持し、新しい物理接続で通常画面へ戻す回復を既存手順から結線。v6の単体/配布pair/実run交代再試験と、検査だけを外す負対照はこれから実行する。

実失敗の生出力:

```text
READY initial pane_ack request {'pane_id': '1b4fc323-0bc0-409c-b4f1-cd5b6074ff15', 'run_id': '90c55931-2022-4a0f-bed6-368e8e7c1120', 'sequence': '1'}
READY raw PTY fence received GIT_READY_42b81609e1fb43569ebe55a93d77cf6d baseline bytes 42
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/t3-actual-run-loss-v1.py", line 69, in <module>
    shown=frame(tty,'Source or physical connection changed',log,'run-invalid',after=offset)
          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: run-invalid: 'Source or physical connection changed' absent from completed screen: ['Local work', 'w:da09066f p:1b4fc323 r:90c55931', '  MEMORY.md / target da09066f-13f3-4639-b001-a3a8093069cd / version e3ab19d6fb92df0037a08bec6ca32c9c7784d8bdd3a378ee9e1c7a483d05e899', '  日本語', '      first', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', 'Saved (same context checked)', 'e edit / a explicitly adopt / Esc back']
```

## T3 v6単体正例と保持対象の負対照

- run交代後の返信検査・接続断の再選択手順を追加したv6は全403件PASS64.098秒（実試験2.47秒）。source1883件SHA `68476f8d31a8fbd18fabdd2979d337d727e8808eff8e22d7f6113c43ed0f9a4c`、保存済み同一正例test binary SHA `a5aeb72ed2020e78e12896195d3d226694a795a11194f67d494f4bd9cbfbb0d8`・0700・15748512 bytes。
- 保持した旧下書きの見出しを現在の画面ownerへ戻す負対照は、旧paneが見出しに残るassertでFAIL101・59.628秒。変異sourceSHA `e28f012b2349b8a81cc8e46693ec3a0d29db09719b33c607c7eb2f8f96a600b0` の実行前後一致、元のbytes/modeと全v6 sourceへ復元、保存済み同じ正例でPASS0.067秒。

```text
running 1 test
test view::tab::local_work::tests::retained_header_and_record_details_keep_the_original_identity ... FAILED

failures:

---- view::tab::local_work::tests::retained_header_and_record_details_keep_the_original_identity stdout ----

thread 'view::tab::local_work::tests::retained_header_and_record_details_keep_the_original_identity' (516) panicked at crates/tui/src/view/tab/local_work.rs:1293:9:
assertion failed: screen.heading(p.draft.as_ref()).contains(&old)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::local_work::tests::retained_header_and_record_details_keep_the_original_identity

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 402 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

## T3 v6 実TTY/PTYの結合結果

- 正例build PASS222.722秒。固定soda SHA `f3d91a522fb8865f439096be829d25043ecbe11dbe5de6cdd3751bd52450310e`・79146752 bytes・0755。CLIはv4の `3be8b12d...` と同じ。異なるprivate HOME/state/net/pid/mountで各群を独立実行。
- basic両入口PASS18.177秒、応答断/unknown/明示採用PASS17.955秒。
- **実run交代PASS7.928秒**。保持した旧read返信は本文に採用されずInvalid表示→Esc→明示のCtrl+B Tab→新runの実ACK/新PTYの受信fenceへ復帰。旧PTY受信は不変、未選択のGHOST入力も新PTYへ送らない。
- **実管理WS切断PASS12.450秒**。別の物理接続・同runへ戻り、旧下書きは読み取り専用、旧記録は保持。旧下書きへのCtrlSはメモPOST/実バイトを変えず、新しい観測と明示置換/同context checkから新しい下書きで保存できた。
- narrow群は、48x5で確定/保存を禁止し実ファイル未作成、132x43へ戻した後に実保存/版更新までは通過。しかし保存拒否時のローカルnoticeが残り、検証済みSaved表示を覆うため最終表示assertでFAIL27.071秒。rootが新しい保存送出で旧noticeを消す修正を追加。既存のCtrlR再入力で戻り先がRecords自身へ変わる静的欠陥も同じv7に修正し、再入力→Escの限定試験を追加した。v7単体/配布/実narrow再検証へ進む。

狭幅群の実失敗:

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/t3-actual-narrow-v1.py", line 75, in <module>
    frame(tty,'Saved (same context checked)',log,'checked-save',predicate=lambda f:f['lines'][0]=='Local work')
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: checked-save: 'Saved (same context checked)' absent from completed screen: ['Local work', 'w:fcf3ead4 p:c9a2a647 r:309f3630 ->fcf3ead4 rev:82837406 MEMORY.md expected:e3ab19d6', '    first', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', 'Save unavailable: inspect records, verify target or resize', 'Ctrl+S: save once / Enter, Tab, paste: text / Ctrl+R records / Esc back']
```

## T3 v7単体と記録画面の戻り先

- 旧noticeの除去と繰返しCtrlRの戻り先保持を加えたv7、全404件PASS66.143秒（実2.46秒）。full source1883件SHA `a2d269cb45a20c4dad81e2b50515da71588ab75695584f7ec4efc4ccf43c93a6`。保存した正例test binary SHA `8b819035b4a2fc8438c82229b1e1a220aefd8c0834c41899a58580b7c6972165`・0700・15735880 bytes。
- open_recordsの戻り先保持条件だけを外す負対照は、2回目に戻り先がEditのままであるassertでFAIL10167.090秒。変異sourceSHA `e30e766d30797e471c514964c1ba7094d9795bd26dfe4e7f5458820bd2f36ae4` 前後一致→元bytes/mode/全v7を復元→同じ保存済み正例PASS0.050秒。通常pairと実narrow/返信後照合の再検証は継続。

```text
running 1 test
test view::tab::local_work::tests::repeated_record_open_keeps_the_original_return_page ... FAILED

failures:

---- view::tab::local_work::tests::repeated_record_open_keeps_the_original_return_page stdout ----

thread 'view::tab::local_work::tests::repeated_record_open_keeps_the_original_return_page' (516) panicked at crates/tui/src/view/tab/local_work.rs:1305:9:
assertion failed: screen.back == Page::Edit
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::local_work::tests::repeated_record_open_keeps_the_original_return_page

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 403 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

## T3 v7の通常TTY/PTY・全5群の正例

- build PASS222.414秒。固定soda SHA `58312cacf8c385f5cfaea3c753d484a49f8e4aa35cde33175670cbcca362350f`・79146992 bytes・0755、CLIは `3be8b12d...`・13558144 bytes・0755。full source実行前後一致。
- basic（引数なし/明示state-dir）PASS17.279秒、応答断・Unknown・観測/明示採用PASS17.420秒、実run交代・旧応答拒否・新PTY復帰PASS7.590秒、実管理接続交代・旧下書き読取り専用・新規採用PASS12.154秒。
- **narrowもPASS11.373秒**。同OS readのOpen末尾/GHOST・paste・mouseを隔離、UTF-8分割貼付、48x5の確定/保存拒否と実ファイル不作成、132x43復帰後の本文保持/一回保存/検証済みSaved表示、最終の元PTYへGHOST/本文/制御キー非流出を確認。旧noticeで新しい保存結果を覆う不具合は正例を通過。5群・6シナリオであり、v4/v6との反復は新規件数に加えない。
- 次に、読取り後照合と旧notice除去をそれぞれ一つだけ外して通常sodaを実buildする独立負対照を実行し、同じ正例pairで復元を確認する。T3の最終チェック・コミットは復元後。

## T3 実配布バイナリーでの読取り後照合の負対照

- Read分岐の返信後verify_observation呼出しだけを除去。List側の検査、受付前のサーバー検査、保存時の照合は維持。full変異source SHA `ada526781d371876045b9137bcdb1cf912ad5c4c721ad1418696ce3781913eaf` から通常sodaのbuild PASS222.568秒。
- 同じ実TTY/PTYの保持返信/実stop-startケースで、旧runの本文が画面に現れ、Source invalidを待つassertがFAIL1（25.104秒）。初期ACK失敗やcompile失敗ではない。
- 全変異sourceの実行前後一致を確認、元bytes/modeと全v7 source `a2d269...` へ完全復元。buildし直した別物ではなく保存済み同じ正例soda `58312cacf...` とCLIで、同じfixtureがPASS6.885秒。古い本文拒否から新runの実ACK/新PTYの受信fenceまで再通過。

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/t3-actual-run-loss-v2.py", line 71, in <module>
    shown=frame(tty,'Source or physical connection changed',log,'run-invalid',after=offset)
          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: run-invalid: 'Source or physical connection changed' absent from completed screen: ['Local work', 'w:2c85f59d p:fdbee4f5 r:715fd3e8', '  MEMORY.md / target 2c85f59d-d07a-4b4b-8dd3-eb4ca125c084 / version e3ab19d6fb92df0037a08bec6ca32c9c7784d8bdd3a378ee9e1c7a483d05e899', '  日本語', '      first', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', 'Saved (same context checked)', 'e edit / a explicitly adopt / Esc back']
```

## T3 実配布バイナリーでの旧noticeの負対照とタスク完了

- 保存送出を受け付けた際のローカルnotice.clearだけを除去し、通常sodaをbuild PASS220.213秒。変異full source SHA `eecaa50c312ff5479ab51f3e679306fe30181f26ce06425b91cbc72b1ff7fe9d`。
- 狭幅で保存を禁止→拡大後の実保存/版更新を確認した後も、旧Save unavailable表示が検証済みSavedを覆うため、狙ったchecked-save assertでFAIL1・26.536秒。ヘッダーの期待版 `e3ab19d6` は実保存済みの版で、保存前の拒否・compile失敗ではない。
- 変異source前後一致→元bytes/mode/全v7 sourceへ完全復元→同じ保存済み正例soda `58312cacf...` とCLIで同じnarrow fixtureがPASS8.133秒。これでT3の404 unit、実5群6シナリオ、各単独変異と同一正例再通過を揃えた。taskcheckR2指摘0、以降の結合修正はT4後のcross/fresh finalで全体を点検する。T3だけを完了とし、T4/全11 AC/進捗率は正式結合とレビュー待ち。

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/t3-actual-narrow-v1.py", line 75, in <module>
    frame(tty,'Saved (same context checked)',log,'checked-save',predicate=lambda f:f['lines'][0]=='Local work')
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: checked-save: 'Saved (same context checked)' absent from completed screen: ['Local work', 'w:e06a9483 p:9516aaf4 r:8c9cae00 ->e06a9483 rev:541e6c74 MEMORY.md expected:e3ab19d6', '    first', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', 'Save unavailable: inspect records, verify target or resize', 'Ctrl+S: save once / Enter, Tab, paste: text / Ctrl+R records / Esc back']
```

T3最終fmt検査PASS5.351秒、差分whitespace検査（生ログを除く）PASS。NCで生成した通常soda/TUI testの共有target出力は、保存済み正例と同じbytes/modeへ原子的に戻し、ハッシュを照合した。Cargofingerprintは将来の通常build時に再評価される。既存server libtestのT1負対照は本taskで直接実行しておらず、必要時は保存済み正例または通常rebuildを使う。

## T4 公開入口の実配布検証

固定pairはsoda `58312cacf8c385f5cfaea3c753d484a49f8e4aa35cde33175670cbcca362350f` / sodactl `0ba3985b4931cb1c51a16f37398f7a753e62a3d5c0bd0ed2989d2f4a5e9c0708`。T4のRust変更はCLIヘルプのみで、sodaのコンパイル入力はT3 positive v7と全件不変と確認し、同じ保存済みpositiveを使用。CLIだけrelease/lockedでビルドした。source t4-v1 1885件のSHA/modeを前後照合し、公開CLI4.056秒、公開TUI7群8シナリオ67.714秒 PASS。別PJは元paneの専用メモ領域への保存と対象pane領域の未作成を確認、dirty draftは既定保持・別入力破棄・実file未変更を確認した。

### t4-public-cli-v1

[receipt](evidence/t4-public-cli-v1.json) exit 0 / 4.056秒。

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc python3 .git/aidev-notification-fixtures/local-work-binding-primary/run-isolated-v3.py t4-public-cli-v1 /usr/bin/python3 scripts/smoke_pane_invocation.py .git/aidev-notification-fixtures/local-work-binding-primary/candidate-t4-normal-v1/soda .git/aidev-notification-fixtures/local-work-binding-primary/candidate-t4-normal-v1/sodactl --work-memory-cli
native pane invocation smoke passed: actual PTYs and CLI, scoped authentication, 16 local slots, normal HTTP/PTY, restart and cleanup
native agent report smoke passed: two real panes, official Claude and Codex input, local HTTP, cross-pane denial and normal restart
native work binding smoke passed: real PTY and CLI, configured project, local authentication, durable revision and clear, physical replacement denial, normal restarts
native work memory smoke passed: actual PTYs and hooks, create, versioned update, independent panes, restart, rebind and physical replacement denial

```

### t4-public-tui-v1

[receipt](evidence/t4-public-tui-v1.json) exit 0 / 67.714秒。

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc python3 .git/aidev-notification-fixtures/local-work-binding-primary/run-isolated-v3.py t4-public-tui-v1 /usr/bin/python3 scripts/smoke_terminal_local_work.py .git/aidev-notification-fixtures/local-work-binding-primary/candidate-t4-normal-v1/soda .git/aidev-notification-fixtures/local-work-binding-primary/candidate-t4-normal-v1/sodactl .git/aidev-notification-fixtures/local-work-binding-primary/t4-public-tui-v1-results
basic explicit: passed
basic default: passed
edges explicit: passed
run-loss explicit: passed
connection explicit: passed
narrow explicit: passed
cross-project explicit: passed
dirty-draft explicit: passed

```

### t4-workspace-regression-v1

[receipt](evidence/t4-workspace-regression-v1.json) exit 0 / 49.135秒。

```text
$ python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/run-owned-git-command-v2.py binding-t4-regression-v1 python3 .git/aidev-notification-fixtures/local-work-binding-primary/run-isolated-v3.py t4-workspace-regression-v1 env SODA_TEST_FIXED_BIN_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/candidate-t4-normal-v1 SODA_TEST_TUI_LOCAL_WORKSPACE_LOGDIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/t4-workspace-regression-v1-artifacts SODA_TEST_GUI_PYTHON=/usr/bin/python3 SODA_TEST_PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages SODA_TEST_NODE=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin/node ./scripts/smoke --tui-local-workspace
READY initial pane_ack request {'pane_id': 'ebde4536-6c2b-4a45-b066-6ce887b594c0', 'run_id': 'aa6e1774-6e2c-457b-951b-9662ee241a69', 'sequence': '1'}
READY raw PTY fence received GIT_READY_b8be035098e84c3a8ac6b3beb60b49b8 baseline bytes 42
READY initial pane_ack request {'pane_id': '43737293-ee44-4440-82bf-ba22ba0e14d1', 'run_id': 'fccb429f-c721-4405-844f-943c1248ef66', 'sequence': '1'}
READY raw PTY fence received GIT_READY_07ffb26b4e1a43499489877485299a84 baseline bytes 42
TUI PJ set/search/discard/clear and same PTY return passed
normal workspace/PJ CLI smoke passed 16 commands
normal CLI files/Git smoke passed 22 commands
READY initial pane_ack request {'pane_id': '74808fa9-1843-4939-9840-aefd1d823760', 'run_id': '0597a2e2-7c50-43be-8878-7599e6fd32a2', 'sequence': '1'}
READY raw PTY fence received GIT_READY_adf0c748fb3f4bfaa6120d2d6c732fcf baseline bytes 42
READY initial pane_ack request {'pane_id': '1e3c9f51-e51e-4c75-9c7d-c73e504a2041', 'run_id': 'f1018256-e3e2-4698-86eb-5e8a4137a65d', 'sequence': '1'}
READY raw PTY fence received GIT_READY_619aac72ddc84802b7ec2080cf11ee4d baseline bytes 42
READY initial pane_ack request {'pane_id': '8825a195-c294-49b5-8372-6db434f69fbf', 'run_id': 'ae4a7786-21ec-429d-bb97-9e9e8faaef00', 'sequence': '1'}
READY raw PTY fence received GIT_READY_0d600dd3edba4a75849e3d54735f24cc baseline bytes 42
READY initial pane_ack request {'pane_id': 'bf0793ee-b442-4695-a8bf-38b3a78f96f4', 'run_id': '95e60564-da9f-446d-9077-15f01431004b', 'sequence': '1'}
READY raw PTY fence received GIT_READY_bf8ad5b875c6412eba17b8c8e9aef2b7 baseline bytes 42
READY initial pane_ack request {'pane_id': '09d90641-d9a6-4f39-84ab-efe381d44c70', 'run_id': 'f9dbaca3-8685-4a74-8cc5-097ee3a4e6d7', 'sequence': '1'}
READY raw PTY fence received GIT_READY_3489e45124174c2b8792654e54eea5b7 baseline bytes 42
READY initial pane_ack request {'pane_id': '354072d9-85b8-4abd-b621-565a517dc1b4', 'run_id': '8f443ce0-14d7-4fc4-a730-d9edbb1cea38', 'sequence': '1'}
READY raw PTY fence received GIT_READY_be845d8be8264b3081a566ceb5b500de baseline bytes 42
Selected local workspace cases completed: basic, project, cli-workspace, cli-files, edges, owner, aba, disconnect, run, editor

```

### t4-public-cli-v2

[receipt](evidence/t4-public-cli-v2.json) exit 0 / 3.973秒。

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc python3 .git/aidev-notification-fixtures/local-work-binding-primary/run-isolated-v3.py t4-public-cli-v2 /usr/bin/python3 scripts/smoke_pane_invocation.py .git/aidev-notification-fixtures/local-work-binding-primary/candidate-t4-normal-v1/soda .git/aidev-notification-fixtures/local-work-binding-primary/candidate-t4-normal-v1/sodactl --work-memory-cli
normal CLI original confirmations rejected after conversation ABA; binding and memo bytes unchanged
normal CLI original confirmations rejected after target-project ABA; binding and memo bytes unchanged
native pane invocation smoke passed: actual PTYs and CLI, scoped authentication, 16 local slots, normal HTTP/PTY, restart and cleanup
native agent report smoke passed: two real panes, official Claude and Codex input, local HTTP, cross-pane denial and normal restart
native work binding smoke passed: real PTY and CLI, configured project, local authentication, durable revision and clear, physical replacement denial, normal restarts
native work memory smoke passed: actual PTYs and hooks, create, versioned update, independent panes, restart, rebind and physical replacement denial

```

既存通常workspace/PJ/files/Gitは10群11シナリオ、通常CLI16+22 commands PASS。trusted Git loaderは同一bytesのprivate bindだけを用い、host metadata/bytes不変を確認した。cross R1で不足していた確認後report/PJ ABAをCLI fixtureへ追加し、元の確認IDによるsetとwriteの409拒否・binding保存とmemoのbytes不変・新たな明示prepareからの読取りを同じ固定pairでPASS。これは新たな製品修正ではなく検証漏れの補完。source t4-v2 `ac82210afe11508e051cb35e1f7c3584d8a06d6a246cbde1455295e8351e9c5f`。正式committed別worktree smokeとfresh finalは引き続き実施する。

## 起動確認（正式committed別worktree）

HEAD `c833033888186bca1fd5bbe68f291dcff0de7d3e` を外部worktree `/workspaces/sodashitsu-local-work-smoke-dec04` に展開。既存固定pairを使い新しいbuildなしで正式 `./scripts/aidev smoke` PASS。root/外部worktreeのsource1885件、runtime470件、pair、両HEADの前後一致を確認。root configは専用入口へ一時変更しfinallyでbytes/modeを復元、正式入口の恒久登録は保持した。[receipt](evidence/t4-formal-v1-receipt.json) [runtime](evidence/t4-formal-v1-runtime-inputs.json)

```text
$ ./scripts/aidev smoke
smoke: 20261204-native-local-work-binding-controls
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --tui-local-work
normal CLI original confirmations rejected after conversation ABA; binding and memo bytes unchanged
normal CLI original confirmations rejected after target-project ABA; binding and memo bytes unchanged
native pane invocation smoke passed: actual PTYs and CLI, scoped authentication, 16 local slots, normal HTTP/PTY, restart and cleanup
native agent report smoke passed: two real panes, official Claude and Codex input, local HTTP, cross-pane denial and normal restart
native work binding smoke passed: real PTY and CLI, configured project, local authentication, durable revision and clear, physical replacement denial, normal restarts
native work memory smoke passed: actual PTYs and hooks, create, versioned update, independent panes, restart, rebind and physical replacement denial
basic explicit: passed
basic default: passed
edges explicit: passed
run-loss explicit: passed
connection explicit: passed
narrow explicit: passed
cross-project explicit: passed
dirty-draft explicit: passed
smoke: pass (exit 0)

```

### 既存質問・送信の同pair回帰

公開six-kindフォームを実CLI/TUI PTYで操作し、ローカルの実2ファイル送信と同run入力を確認。6.658秒PASS。遠隔256MiBの既知失敗を再実行したり、送信の全OS/全経路を合格したとは扱わない。

```text
six-kind identity: {"question_id": "982efb66-09bf-46d5-8f1a-5f2da92a4c3c", "run_id": "a75eab87-0aad-4338-a709-86f884476830"}
ok six-kind shared fixture over real CLI and TUI PTYs
ok ordinary entry, two saved files and same-run input
question six-kind overlay and normal local two-file send regression passed

```

## 受け入れ基準ごとの検証判定

- AC1: pass — 同じnormal pair、通常CLIと両通常TUI入口、状態/prepare/確定/変更/解除。報告なし/ended/staleとclearは選択HTTP試験も併用。
- AC2: pass — 元report/PJ ABA、実公開前の失効、run/管理物理接続交代、相関不一致、古いread不採用。単体・実配布・個別負対照で境界を分けた。
- AC3: pass — list/read/create/versioned update、raw UTF-8/CRLF/TAB、競合・pane分離・物理PJ/権限と上限。
- AC4: pass — 応答断後Unknown、同名読取りは観測、明示adopt、4records/1draft、旧owner本文の保持と確認破棄、CtrlS再送抑止。
- AC5: pass — 固定から実memo保存、normal restart・同じ会話の再報告とreadback、解除、PJ/files/Gitとoperator bridge拒否の回帰。
- AC6: 実行要件pass — source/runtime/binary/HEAD前後一致のcommitted外部正式smoke、全回帰負対照と同一positive再通過、cross R2指摘0。fresh独立最終レビューを次工程で必ず行う。
- AC-I1: pass — 通常入口Ctrl+B b/Esc、階層、dirty既定保持・元対象と破棄別入力。
- AC-I2: pass — separate y、Enter/paste非確定、CtrlS一回保存と取消。
- AC-I3: pass — 実TTY48x5と132x43、本文保持・横方向/複数行、選択/長名と保存実bytes。
- AC-I4: pass — actual run stop/start、physicalWS切断、元対象退役・明示再選択/再接続・描画ACK後の入力fence。
- AC-I5: pass — plain/CSI-u限定Rust試験、実same-read/paste/mouse/splitUTF8、PJ/files/Git、six-kind質問/2ファイル送信を同pairで確認。

## 最終の検証集計と未検証の穴

Rustの重複を除く正例はprotocol184+server48+CLI142+TUI404=778件。CLI packageの既存plugin_managed 3 FAILは除外せず別記し、代表1件は旧T1固定CLIでも2条件同じFAILで退行でないと切り分けた。全packageが全数greenとは報告しない。新しい対象試験の失敗残り0。再実行・負対照/復元・E2Eをこの778件に加算しない。Cargo fmt check PASS。

利用者の実Claude/Codexアカウントの自動hook発火、SSHをまたぐ会話固定/メモの新しい一般入口、非Linux/固定pane・tab/graph内窓/Web/desktop専用管理、メモ削除改名は対象外/未受入。既存SSH256MiBの環境依存失敗とCLI既存3 FAILを本workで直したとは主張しない。途中の未検証記述は各時点の履歴で、最新の判定はこの節とfresh finalに従う。

## 最終review差戻し（R1、現在の未完了）

fresh最終レビューでEdit→Records→Read→List→Statusの寄り道後にdirty確認を迂回できるmust1を発見した。coding/test承認をCLIで取り消し、T3/T4を未完了へ戻した。既存実行のPASSはその時点の証拠として残すが、修正の検証/回帰・負対照・committed別worktree正式smoke・R2が済むまで現workの完了/進捗加算には使わない。

### R1回帰の修正前normal pair（実TTY、狙ったFAIL）

旧固定soda `58312cacf...` で新しいdirty-detourを実行。25.487秒・終了1。メモ保存/編集/記録再照会/Statusまで進んだ後のclose-guardでUnsaved memoがなく通常端末へ戻ったため失敗し、レビューの実利用経路を捕まえた。環境/コンパイルエラーではない。

```text
$ smoke_terminal_local_work.py OLD_SODA FIXED_CLI NEW_LOGDIR dirty-detour
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_local_work.py", line 370, in <module>
    main()
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_local_work.py", line 366, in main
    CASES[name](session)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_local_work.py", line 318, in case_dirty_detour
    key(trigger, 'Unsaved memo', label + '-guard')
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_local_work_helpers.py", line 60, in key
    return frame(tty, text, log, name, after=offset, predicate=lambda f: f['lines'][0] == 'Local work')
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: close-guard: 'Unsaved memo' absent from completed screen: ['Ctrl+B f: files / Local / Ctrl+B m / input 96a66ef9 / Sodashitsu tab 6b8e7f94', '> 96a66ef9 active', 'CHILD_13                                                                                                                           │', 'RESPONSE_Fba213c3d98                                                                                                               █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   █', '                                                                                                                                   │', '                                                                                                                                   │']

```

R1修正候補v1のTUI 405件はPASS74.882秒（実試験2.43秒）。ただしroot自己点検で退役dirty/quitの新しい退行を発見し、現時点の完了には使わない。Terra authorへ同じ2ファイルの限定修正を依頼、製品author STOPまでは実行を停止する。

### R1追加fixture v2の前提不成立（製品不具合とは判定しない）

実run stop/start直後に、停止中のメモ画面へ新runの通知が自動反映されると仮定したprivate fixtureは25.142秒FAIL1。観測は旧メモ編集中のままであり、狙うInvalid/Quitへ到達していない。通常TUIの明示的な記録再照会でサーバーの旧run拒否を観測してInvalidに入る経路へ修正する。既存の公開5群は同じ新pairで全PASS47.530秒。失敗した前提を黙って製品退行や合格へ置換しない。

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/final-fix-invalid-quit-v2.py", line 20, in <module>
    m.frame(s.tty,"Source or physical connection changed",s.log,"invalid",predicate=lambda f:f["lines"][0]=="Local work")
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: invalid: 'Source or physical connection changed' absent from completed screen: ['Local work', 'w:1ed44eab p:408457f3 r:87d56de7 ->1ed44eab rev:578352f4 MEMORY.md expected:e3ab19d6', '日本語', '    first-invalid-held', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', 'Saved (same context checked)', 'Ctrl+S: save once / Enter, Tab, paste: text / Ctrl+R records / Esc back']

```

private run-loss/Quit fixture v3もInvalidへ到達せずFAIL。停止後に新しい照会を送ると `work_changed` の拒否がRecordsに表示される経路であり、遅延中の古いreadの廃棄とは異なる。公開run-lossで使っている実HTTP読取り返信の保留→run交代→返信解放をそのまま再利用して、Invalidを作る前提を正す。

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/final-fix-invalid-quit-v3.py", line 24, in <module>
    s.key(b"r","Source or physical connection changed","invalid")
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_local_work_helpers.py", line 60, in key
    return frame(tty, text, log, name, after=offset, predicate=lambda f: f['lines'][0] == 'Local work')
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: invalid: 'Source or physical connection changed' absent from completed screen: ['Local work', 'w:5ada338c p:4adc6104 r:661e1a32', '  Committed set  p:4adc6104 target:5ada338c rev:', '> Committed write MEMORY.md p:4adc6104 target:5ada338c rev:ab0a96d5', '  Draft MEMORY.md / p:4adc6104 unsaved:true retired:false (v: view; d: discard...)', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', 'Rejected: work_changed; refresh explicitly', 'Enter: details / r: observe current / a: adopt observed / v: retained draft / d: discard record/draft / Esc back']

```

## R1修正の最終positive v2

source1885件SHA/mode `5e3fd79d17c90e2c3fd57f5494e0eb303980078f82ff888d7b424a3d7c1e7227`。同じ画面とownerの未保存メモではStatusから閉じる・固定先変更・解除も確認へ進む。Quitは退役した下書きも確認し、既定操作は現在性に応じてEdit/Retained/Invalidへ戻る。退役した権限を復活させない。TUI **406件PASS**66.941秒（実2.48秒）、重複を除く正例集計はprotocol184+server48+CLI142+TUI406=780件。旧CLI既存3 FAILの扱いは変えない。

配布soda build247.461秒PASS、SHA `87f4758882f9e2d0abef4a5af4739bf9d8e9c1794eef6b7e18e5317da9f7ea0c`・79034616 bytes・0755。CLIは同じT4正例 `0ba3985b...`。下記はすべてこの同じpairで実行した。

### final-fix-runtime-v2

[receipt](evidence/final-fix-runtime-v2.json) exit 0 / 47.53秒。

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc /usr/bin/python3 /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/run-isolated-v3.py final-fix-runtime-v2 /usr/bin/python3 scripts/smoke_terminal_local_work.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/candidate-final-fix-normal-v2/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/candidate-final-fix-normal-v2/sodactl /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/final-fix-runtime-v2-results dirty-detour dirty-retired-quit run-loss connection dirty-draft
dirty-detour explicit: passed
dirty-retired-quit explicit: passed
run-loss explicit: passed
connection explicit: passed
dirty-draft explicit: passed

```
### final-fix-workspace-regression-v2

[receipt](evidence/final-fix-workspace-regression-v2.json) exit 0 / 52.683秒。

```text
$ python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/run-owned-git-command-v2.py binding-final-fix-regression-v2 python3 .git/aidev-notification-fixtures/local-work-binding-primary/run-isolated-v3.py final-fix-workspace-regression-v2 env SODA_TEST_FIXED_BIN_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/candidate-final-fix-normal-v2 SODA_TEST_TUI_LOCAL_WORKSPACE_LOGDIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/final-fix-workspace-regression-v2-artifacts SODA_TEST_GUI_PYTHON=/usr/bin/python3 SODA_TEST_PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages SODA_TEST_NODE=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin/node ./scripts/smoke --tui-local-workspace
READY initial pane_ack request {'pane_id': 'af2b7f55-d36f-46a5-9032-801ad3c99994', 'run_id': '9abfbb3f-d321-4aba-800d-4a4a6990f227', 'sequence': '1'}
READY raw PTY fence received GIT_READY_2fb2ad033def4bc1bfd36235f71ba3b2 baseline bytes 42
READY initial pane_ack request {'pane_id': '7a6ff933-7e5b-4cd0-95ff-69538799d476', 'run_id': '55384d45-7859-4916-9597-6883e0714368', 'sequence': '1'}
READY raw PTY fence received GIT_READY_18e45f3276a14f7fa69b9ea501dc44f4 baseline bytes 42
TUI PJ set/search/discard/clear and same PTY return passed
normal workspace/PJ CLI smoke passed 16 commands
normal CLI files/Git smoke passed 22 commands
READY initial pane_ack request {'pane_id': '990828b6-9264-4733-9a5f-1cd7d267e9bf', 'run_id': 'de9136aa-4f18-471e-84e1-c998eaca9a11', 'sequence': '1'}
READY raw PTY fence received GIT_READY_dffb2019f8cb441fa45cfa612c98b6c6 baseline bytes 42
READY initial pane_ack request {'pane_id': 'b8d2675c-c9dd-46e7-8d5a-419757ca54ef', 'run_id': 'a0882886-c0af-47b3-8b67-e755181ae20a', 'sequence': '1'}
READY raw PTY fence received GIT_READY_8a7decf72f994fa0bd0924cc44a874a6 baseline bytes 42
READY initial pane_ack request {'pane_id': '5822fb87-3c6e-4902-be2e-de1b5bf1822d', 'run_id': '61b94347-e256-40f3-aa13-e0bc72bd0c5b', 'sequence': '1'}
READY raw PTY fence received GIT_READY_a98f34b9130d4258857e88825c557479 baseline bytes 42
READY initial pane_ack request {'pane_id': '025cae0e-9288-4b1b-9cc1-437aee79c5bd', 'run_id': '1c204162-6378-463c-95d0-3fdf84b93351', 'sequence': '1'}
READY raw PTY fence received GIT_READY_d77d8d64d98b4bd4be2bfc3d107af205 baseline bytes 42
READY initial pane_ack request {'pane_id': 'b09cb0fe-f46d-4f40-aeb5-9e88f089472b', 'run_id': 'dc79dddb-9955-4cf9-9c73-d52dd50e87db', 'sequence': '1'}
READY raw PTY fence received GIT_READY_4bbffecc0a3947e596c000ad14513795 baseline bytes 42
READY initial pane_ack request {'pane_id': 'b8f0e88d-a24d-4dee-98ea-07f1c109b59d', 'run_id': '23c45515-1e0b-4f42-a71f-11b58bcb03c5', 'sequence': '1'}
READY raw PTY fence received GIT_READY_070fb1c404c14ecb88b989a8b63efb0f baseline bytes 42
Selected local workspace cases completed: basic, project, cli-workspace, cli-files, edges, owner, aba, disconnect, run, editor

```
### final-fix-input-regression-v2

[receipt](evidence/final-fix-input-regression-v2.json) exit 0 / 6.913秒。

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc python3 .git/aidev-notification-fixtures/local-work-binding-primary/run-isolated-v3.py final-fix-input-regression-v2 /usr/bin/python3 .git/aidev-notification-fixtures/local-work-binding-primary/t4-input-regression-v1.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/candidate-final-fix-normal-v2/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/candidate-final-fix-normal-v2/sodactl
six-kind identity: {"question_id": "d3f08d28-1181-45db-b086-b26aacff1d09", "run_id": "9e39e3d8-da93-4ac3-b038-0d997a9cf8ac"}
ok six-kind shared fixture over real CLI and TUI PTYs
ok ordinary entry, two saved files and same-run input
question six-kind overlay and normal local two-file send regression passed

```
### final-fix-invalid-quit-v4

[receipt](evidence/final-fix-invalid-quit-v4.json) exit 0 / 5.814秒。

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc python3 .git/aidev-notification-fixtures/local-work-binding-primary/run-isolated-v3.py final-fix-invalid-quit-v4 /usr/bin/python3 .git/aidev-notification-fixtures/local-work-binding-primary/final-fix-invalid-quit-v4.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/candidate-final-fix-normal-v2/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/candidate-final-fix-normal-v2/sodactl /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/final-fix-invalid-quit-v4-results
actual run loss, retired draft Quit confirmation, default Invalid return and explicit discard passed

```

private v4は公開run-lossと同じ保留した実read応答→stop/start→返信解放でInvalidを作り、Quit前確認・保持の既定・明示破棄を検証。保持後の実screen JSONは `Read-only retained draft` で、旧本文を確認でき保存権限は復活していない。末尾stdoutの「default Invalid return」はfixtureの表現で、判定はInvalidまたはRetainedで旧権限を戻さないというassertと実screenに基づく。v2/v3の誤った前提の失敗は上に残した。関連PJ/files/Git、質問6種・local2file送信も新pairでPASS。これから2個の限定変異・同一保存positive再通過、committed外部smoke、R2を完了する。

## R1修正の独立した実負対照と復元

通常配布pairと406件の正例unitを先に保存し固定してから、各変異を一つずつ実施。単体のguardを外してrelease/lockedで再compileした試験が意図したassertでFAIL101となり、元source bytes/modeと全1885件 `5e3fd79d...` を復元後、保存済みの同じpositive unit `8abdd635...` で同じケースを再通過した。コンパイルエラーやfixtureエラーは負対照に数えない。実配布のdirty-detourも修正前のnormal pairで狙ったFAILを先に観測済み。

### final-fix-nc-detour-v2

- Status Escのdirty確認だけをEdit限定へ戻す。b/c確認は保持。

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc /usr/bin/python3 /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/run-isolated-v3.py final-fix-nc-detour-v2 /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-tui --lib -- view::tab::local_work::tests::dirty_decision_only_applies_to_the_live_screen_owner --exact
warning: unused import: `STANDARD`
 --> third_party/alacritty_terminal/src/term/kitty_graphics.rs:5:69
  |
5 |     engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
  |                                                                     ^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `alacritty_terminal` (lib) generated 1 warning (run `cargo fix --lib -p alacritty_terminal` to apply 1 suggestion)
   Compiling sodashitsu-tui v0.1.0 (/workspaces/sodashiitsu-rust/crates/tui)
warning: value assigned to `witness` is never read
   --> crates/tui/src/view/tab/graph/window.rs:303:25
    |
303 |                         witness = None; gesture = None;
    |                         ^^^^^^^^^^^^^^ this value is reassigned later and never used
...
335 |                         witness = self.publish_window(scope, target, snapshot, geometry)?;
    |                         ----------------------------------------------------------------- `witness` is overwritten here before the previous value is read
    |
    = note: `#[warn(unused_assignments)]` (part of `#[warn(unused)]`) on by default

warning: value assigned to `decision` is never read
   --> crates/tui/src/view/tab/graph/window.rs:185:28
    |
185 | ...let mut decision = Outcome::Back("Window closed");
    |                       ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ this value is reassigned later and never used
...
278 | ...        _ = sleep_until(frame_deadline), if first_frame || projection.has_pending() => { decision = Outcome::Back("Pane projecti...
    |                                                                                             -------- `decision` is overwritten here before the previous value is read

warning: type `view::tab::local_workspace::project::ProjectRecord` is more private than the item `view::tab::local_workspace::WorkspacePersistent::config`
   --> crates/tui/src/view/tab/local_workspace.rs:127:5
    |
127 |     pub config: Option<project::ProjectRecord>,
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::WorkspacePersistent::config` is reachable at visibility `pub(in crate::view::tab)`
    |
note: but type `view::tab::local_workspace::project::ProjectRecord` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
   --> crates/tui/src/view/tab/local_workspace/project.rs:48:1
    |
 48 | pub(super) struct ProjectRecord {
    | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    = note: `#[warn(private_interfaces)]` on by default

warning: field `revision` is never read
  --> crates/tui/src/connection/machine.rs:61:9
   |
59 | pub(crate) struct MachineCatalog {
   |                   -------------- field in this struct
60 |     pub runtime_id: Uuid,
61 |     pub revision: Uuid,
   |         ^^^^^^^^
   |
   = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: field `0` is never read
  --> crates/tui/src/connection/pane_arrangement.rs:13:14
   |
13 |     Rejected(Rejection),
   |     -------- ^^^^^^^^^
   |     |
   |     field in this variant
   |
help: consider changing the field to be of unit type to suppress this warning while preserving the field numbering, or remove the field
   |
13 -     Rejected(Rejection),
13 +     Rejected(()),
   |

warning: field `0` is never read
  --> crates/tui/src/connection/pane_arrangement.rs:14:23
   |
14 |     AdmissionRejected(StatusCode),
   |     ----------------- ^^^^^^^^^^
   |     |
   |     field in this variant
   |
help: consider changing the field to be of unit type to suppress this warning while preserving the field numbering, or remove the field
   |
14 -     AdmissionRejected(StatusCode),
14 +     AdmissionRejected(()),
   |

warning: field `0` is never read
  --> crates/tui/src/connection/pane_management.rs:13:14
   |
13 |     Rejected(Rejection),
   |     -------- ^^^^^^^^^
   |     |
   |     field in this variant
   |
help: consider changing the field to be of unit type to suppress this warning while preserving the field numbering, or remove the field
   |
13 -     Rejected(Rejection),
13 +     Rejected(()),
   |

warning: field `0` is never read
  --> crates/tui/src/connection/pane_management.rs:14:23
   |
14 |     AdmissionRejected(StatusCode),
   |     ----------------- ^^^^^^^^^^
   |     |
   |     field in this variant
   |
help: consider changing the field to be of unit type to suppress this warning while preserving the field numbering, or remove the field
   |
14 -     AdmissionRejected(StatusCode),
14 +     AdmissionRejected(()),
   |

warning: field `0` is never read
  --> crates/tui/src/connection/pane_transfer.rs:11:23
   |
11 |     AdmissionRejected(StatusCode),
   |     ----------------- ^^^^^^^^^^
   |     |
   |     field in this variant
   |
help: consider changing the field to be of unit type to suppress this warning while preserving the field numbering, or remove the field
   |
11 -     AdmissionRejected(StatusCode),
11 +     AdmissionRejected(()),
   |

warning: method `observes_questions` is never used
   --> crates/tui/src/connection/tab.rs:913:19
    |
877 | impl TabConnection {
    | ------------------ method in this implementation
...
913 |     pub(crate) fn observes_questions(&self) -> bool {
    |                   ^^^^^^^^^^^^^^^^^^

warning: variant `Unchanged` is never constructed
  --> crates/tui/src/scrollback.rs:80:5
   |
79 | pub(crate) enum BrowseEffect {
   |                 ------------ variant in this enum
80 |     Unchanged,
   |     ^^^^^^^^^
   |
   = note: `BrowseEffect` has a derived impl for the trait `Debug`, but this is intentionally ignored during dead code analysis

warning: field `end` is never read
   --> crates/tui/src/scrollback.rs:109:5
    |
106 | struct Selection {
    |        --------- field in this struct
...
109 |     end: CellPos,
    |     ^^^
    |
    = note: `Selection` has derived impls for the traits `Debug` and `Clone`, but these are intentionally ignored during dead code analysis

warning: method `kind` is never used
   --> crates/tui/src/scrollback.rs:133:19
    |
132 | impl SelectionProof {
    | ------------------- method in this implementation
133 |     pub(crate) fn kind(&self) -> SelectionKind {
    |                   ^^^^

warning: method `project` is never used
   --> crates/tui/src/view/tab/local_workspace/ui.rs:120:12
    |
 90 | impl Ui {
    | ------- method in this implementation
...
120 |     pub fn project(&self) -> Option<&str> {
    |            ^^^^^^^

warning: `sodashitsu-tui` (lib test) generated 14 warnings
    Finished `release` profile [optimized] target(s) in 1m 07s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/19f64c1d6df13376/out/sodashitsu_tui-19f64c1d6df13376)

running 1 test
test view::tab::local_work::tests::dirty_decision_only_applies_to_the_live_screen_owner ... FAILED

failures:

---- view::tab::local_work::tests::dirty_decision_only_applies_to_the_live_screen_owner stdout ----

thread 'view::tab::local_work::tests::dirty_decision_only_applies_to_the_live_screen_owner' (516) panicked at crates/tui/src/view/tab/local_work.rs:1331:13:
assertion failed: should_prompt_dirty(&screen, &p, false, key == b"\x1b", key)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::local_work::tests::dirty_decision_only_applies_to_the_live_screen_owner

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 405 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`

```

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc /usr/bin/python3 /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/run-isolated-v3.py final-fix-nc-detour-v2-same-positive /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/final-fix-positive-v2/tui-tests view::tab::local_work::tests::dirty_decision_only_applies_to_the_live_screen_owner --exact

running 1 test
test view::tab::local_work::tests::dirty_decision_only_applies_to_the_live_screen_owner ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 405 filtered out; finished in 0.00s


```

### final-fix-nc-quit-v2

- 全dirty draftを保護するQuitの分岐だけを除去。

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc /usr/bin/python3 /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/run-isolated-v3.py final-fix-nc-quit-v2 /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-tui --lib -- view::tab::local_work::tests::quit_guards_retired_drafts_and_resume_never_revives_authority --exact
warning: unused import: `STANDARD`
 --> third_party/alacritty_terminal/src/term/kitty_graphics.rs:5:69
  |
5 |     engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
  |                                                                     ^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `alacritty_terminal` (lib) generated 1 warning (run `cargo fix --lib -p alacritty_terminal` to apply 1 suggestion)
   Compiling sodashitsu-tui v0.1.0 (/workspaces/sodashiitsu-rust/crates/tui)
warning: value assigned to `witness` is never read
   --> crates/tui/src/view/tab/graph/window.rs:303:25
    |
303 |                         witness = None; gesture = None;
    |                         ^^^^^^^^^^^^^^ this value is reassigned later and never used
...
335 |                         witness = self.publish_window(scope, target, snapshot, geometry)?;
    |                         ----------------------------------------------------------------- `witness` is overwritten here before the previous value is read
    |
    = note: `#[warn(unused_assignments)]` (part of `#[warn(unused)]`) on by default

warning: value assigned to `decision` is never read
   --> crates/tui/src/view/tab/graph/window.rs:185:28
    |
185 | ...let mut decision = Outcome::Back("Window closed");
    |                       ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ this value is reassigned later and never used
...
278 | ...        _ = sleep_until(frame_deadline), if first_frame || projection.has_pending() => { decision = Outcome::Back("Pane projecti...
    |                                                                                             -------- `decision` is overwritten here before the previous value is read

warning: unused variable: `quit`
    --> crates/tui/src/view/tab/local_work.rs:1185:5
     |
1185 |     quit: bool,
     |     ^^^^ help: if this is intentional, prefix it with an underscore: `_quit`
     |
     = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: type `view::tab::local_workspace::project::ProjectRecord` is more private than the item `view::tab::local_workspace::WorkspacePersistent::config`
   --> crates/tui/src/view/tab/local_workspace.rs:127:5
    |
127 |     pub config: Option<project::ProjectRecord>,
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::WorkspacePersistent::config` is reachable at visibility `pub(in crate::view::tab)`
    |
note: but type `view::tab::local_workspace::project::ProjectRecord` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
   --> crates/tui/src/view/tab/local_workspace/project.rs:48:1
    |
 48 | pub(super) struct ProjectRecord {
    | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    = note: `#[warn(private_interfaces)]` on by default

warning: field `revision` is never read
  --> crates/tui/src/connection/machine.rs:61:9
   |
59 | pub(crate) struct MachineCatalog {
   |                   -------------- field in this struct
60 |     pub runtime_id: Uuid,
61 |     pub revision: Uuid,
   |         ^^^^^^^^
   |
   = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: field `0` is never read
  --> crates/tui/src/connection/pane_arrangement.rs:13:14
   |
13 |     Rejected(Rejection),
   |     -------- ^^^^^^^^^
   |     |
   |     field in this variant
   |
help: consider changing the field to be of unit type to suppress this warning while preserving the field numbering, or remove the field
   |
13 -     Rejected(Rejection),
13 +     Rejected(()),
   |

warning: field `0` is never read
  --> crates/tui/src/connection/pane_arrangement.rs:14:23
   |
14 |     AdmissionRejected(StatusCode),
   |     ----------------- ^^^^^^^^^^
   |     |
   |     field in this variant
   |
help: consider changing the field to be of unit type to suppress this warning while preserving the field numbering, or remove the field
   |
14 -     AdmissionRejected(StatusCode),
14 +     AdmissionRejected(()),
   |

warning: field `0` is never read
  --> crates/tui/src/connection/pane_management.rs:13:14
   |
13 |     Rejected(Rejection),
   |     -------- ^^^^^^^^^
   |     |
   |     field in this variant
   |
help: consider changing the field to be of unit type to suppress this warning while preserving the field numbering, or remove the field
   |
13 -     Rejected(Rejection),
13 +     Rejected(()),
   |

warning: field `0` is never read
  --> crates/tui/src/connection/pane_management.rs:14:23
   |
14 |     AdmissionRejected(StatusCode),
   |     ----------------- ^^^^^^^^^^
   |     |
   |     field in this variant
   |
help: consider changing the field to be of unit type to suppress this warning while preserving the field numbering, or remove the field
   |
14 -     AdmissionRejected(StatusCode),
14 +     AdmissionRejected(()),
   |

warning: field `0` is never read
  --> crates/tui/src/connection/pane_transfer.rs:11:23
   |
11 |     AdmissionRejected(StatusCode),
   |     ----------------- ^^^^^^^^^^
   |     |
   |     field in this variant
   |
help: consider changing the field to be of unit type to suppress this warning while preserving the field numbering, or remove the field
   |
11 -     AdmissionRejected(StatusCode),
11 +     AdmissionRejected(()),
   |

warning: method `observes_questions` is never used
   --> crates/tui/src/connection/tab.rs:913:19
    |
877 | impl TabConnection {
    | ------------------ method in this implementation
...
913 |     pub(crate) fn observes_questions(&self) -> bool {
    |                   ^^^^^^^^^^^^^^^^^^

warning: variant `Unchanged` is never constructed
  --> crates/tui/src/scrollback.rs:80:5
   |
79 | pub(crate) enum BrowseEffect {
   |                 ------------ variant in this enum
80 |     Unchanged,
   |     ^^^^^^^^^
   |
   = note: `BrowseEffect` has a derived impl for the trait `Debug`, but this is intentionally ignored during dead code analysis

warning: field `end` is never read
   --> crates/tui/src/scrollback.rs:109:5
    |
106 | struct Selection {
    |        --------- field in this struct
...
109 |     end: CellPos,
    |     ^^^
    |
    = note: `Selection` has derived impls for the traits `Debug` and `Clone`, but these are intentionally ignored during dead code analysis

warning: method `kind` is never used
   --> crates/tui/src/scrollback.rs:133:19
    |
132 | impl SelectionProof {
    | ------------------- method in this implementation
133 |     pub(crate) fn kind(&self) -> SelectionKind {
    |                   ^^^^

warning: method `project` is never used
   --> crates/tui/src/view/tab/local_workspace/ui.rs:120:12
    |
 90 | impl Ui {
    | ------- method in this implementation
...
120 |     pub fn project(&self) -> Option<&str> {
    |            ^^^^^^^

warning: `sodashitsu-tui` (lib test) generated 15 warnings (run `cargo fix --lib -p sodashitsu-tui --tests` to apply 1 suggestion)
    Finished `release` profile [optimized] target(s) in 1m 01s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/19f64c1d6df13376/out/sodashitsu_tui-19f64c1d6df13376)

running 1 test
test view::tab::local_work::tests::quit_guards_retired_drafts_and_resume_never_revives_authority ... FAILED

failures:

---- view::tab::local_work::tests::quit_guards_retired_drafts_and_resume_never_revives_authority stdout ----

thread 'view::tab::local_work::tests::quit_guards_retired_drafts_and_resume_never_revives_authority' (516) panicked at crates/tui/src/view/tab/local_work.rs:1351:9:
assertion failed: should_prompt_dirty(&screen, &p, true, true, b"")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::local_work::tests::quit_guards_retired_drafts_and_resume_never_revives_authority

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 405 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`

```

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc /usr/bin/python3 /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/run-isolated-v3.py final-fix-nc-quit-v2-same-positive /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-work-binding-primary/final-fix-positive-v2/tui-tests view::tab::local_work::tests::quit_guards_retired_drafts_and_resume_never_revives_authority --exact

running 1 test
test view::tab::local_work::tests::quit_guards_retired_drafts_and_resume_never_revives_authority ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 405 filtered out; finished in 0.00s


```

2ケースの再実行は新規合格件数に加算しない。今回生成した負対照test実行物は、対応する保存済み正例bytes/modeへ戻してから着地する。

対象generated test3本は、自分がこのworkの負対照で書き換えたcompileログの正確な出力パスを照合し、正例に原子的に復元した。[receipt](evidence/final-generated-positive-restore-v2.json)。TUIは最終v2、serverはT1 v4、CLI unitは後続ヘルプ追加前のT2 v1の保存済みpositiveで、全てを現行ソースから再compileしたとは扱わない。通常配布pairは最終v2を保持。full source bytes/mode一致と `cargo fmt -- --check` PASS。T3修正の実行検証を揃え、T4の新commit正式smokeと最終R2を残す。

## 最終の正式committed外部worktree smoke（R1修正後）

HEAD `12e06ea776d4381dfbc058bd26b3600ba202712a` を外部worktreeへ展開し、normal pair最終v2、CLI一巡とTUI9群10シナリオで `./scripts/aidev smoke` PASS92.628秒。source1885/runtime470/pair/rootと外部HEADは前後一致。設定はfinallyで元bytes/modeへ復元。[receipt](evidence/final-fix-formal-v2-receipt.json)。以前のc833正式smokeは履歴であり、着地はこの修正後の結果に基づく。

```text
$ ./scripts/aidev smoke
smoke: 20261204-native-local-work-binding-controls
$ cd /workspaces/sodashitsu-local-work-smoke-dec04 && ./scripts/smoke --tui-local-work
normal CLI original confirmations rejected after conversation ABA; binding and memo bytes unchanged
normal CLI original confirmations rejected after target-project ABA; binding and memo bytes unchanged
native pane invocation smoke passed: actual PTYs and CLI, scoped authentication, 16 local slots, normal HTTP/PTY, restart and cleanup
native agent report smoke passed: two real panes, official Claude and Codex input, local HTTP, cross-pane denial and normal restart
native work binding smoke passed: real PTY and CLI, configured project, local authentication, durable revision and clear, physical replacement denial, normal restarts
native work memory smoke passed: actual PTYs and hooks, create, versioned update, independent panes, restart, rebind and physical replacement denial
basic explicit: passed
basic default: passed
edges explicit: passed
run-loss explicit: passed
connection explicit: passed
narrow explicit: passed
cross-project explicit: passed
dirty-draft explicit: passed
dirty-detour explicit: passed
dirty-retired-quit explicit: passed
smoke: pass (exit 0)

```

R1の修正について、対象unit、実TTY/normal pair、旧pairでの失敗、2単独変異と完全復元/同一positive再通過、同pair既存回帰とcommitted外部正式smokeを全て揃えた。最新の実行要件は11 AC全てpass。freshレビューR2で修正と追加の退役Quit保護を再点検する。対象外/既存CLI3 FAILの留保は引き続き最終集計どおり。

## 最新の最終受入判定

AC1〜6・AC-I1〜5は全てpass。独立fresh最終R1 must1と修正中に見つけた退役Quitの退行は解消し、修正差分R2はmust0/should0/nit0。修正後の正式外部smoke、406 TUIを含むRust780 PASSと既存CLI3 FAILの留保、実配布正例・独立変異/同一positive復元は上記どおり。初期の未完了/差戻しは履歴として残し、この判定を最新とする。T9.04.workspaceの全段階は規約・スキルの通常参照入口が残るので受入重みを加算しない。

### 固定進捗の同期

`python3 scripts/migration-progress.py --check` PASS。前JSON比較はbaseline 2026-11-29-v2・kind progress、旧/新weight `510509/9240`、67行・45完全・140/225段階で増分0。規約・スキルの通常参照入口が未受入で、会話固定/メモを完了した事実だけから段階全体を加算しない。定義と重みを保持し、親台帳とprogressNote/生成Markdownへ具体的な完了/残りを同期。[比較](evidence/progress-comparison-v1.json)。

### 着地前ゲート

```text
$ ./scripts/aidev verify --strict
verify: 20261204-native-local-work-binding-controls
  OK
```

origin/mainをfetchしてbase `bb43022a` と一致を確認。main取り込みによる新しい製品差分はない。user/AGENTSの明示方針に従いPRは作らず、全ローカル履歴を保持したno-ff mergeとpushを行い、その後も次の利用単位へ進む。
