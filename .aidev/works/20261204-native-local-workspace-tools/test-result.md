# 検証記録 — 通常TUIとCLIのローカルPJ作業

## T1 初回限定検証 v1

実装担当をSTOPした後rootがfmt。source-freeze-t1-v1は1868 files、SHA 9461066c82c7da3cf9c50b46f513e28385ece76b4f1c2c0a1302b256ab5f8307。前後一致を確認。apps/management-client/sodactlのreleaseテスト190件PASS、失敗0。94.681秒。既存vendor unused import警告あり。独立taskcheck R1のmust2は別途修正中であり、本結果を最終受入としない。

```text
   Compiling sodashitsu-protocol v0.1.0 (/workspaces/sodashiitsu-rust/crates/protocol)
   Compiling sodashitsu-domain v0.1.0 (/workspaces/sodashiitsu-rust/crates/domain)
   Compiling sodashitsu-pty v0.1.0 (/workspaces/sodashiitsu-rust/crates/pty)
warning: unused import: `STANDARD`
 --> third_party/alacritty_terminal/src/term/kitty_graphics.rs:5:69
  |
5 |     engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
  |                                                                     ^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `alacritty_terminal` (lib) generated 1 warning (run `cargo fix --lib -p alacritty_terminal` to apply 1 suggestion)
   Compiling sodashitsu-apps v0.1.0 (/workspaces/sodashiitsu-rust/crates/apps)
   Compiling sodashitsu-workspace-files v0.1.0 (/workspaces/sodashiitsu-rust/crates/workspace-files)
   Compiling sodashitsu-management-client v0.1.0 (/workspaces/sodashiitsu-rust/crates/management-client)
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
   Compiling sodashitsu-artifacts v0.1.0 (/workspaces/sodashiitsu-rust/crates/artifacts)
   Compiling sodashitsu-agent-observation v0.1.0 (/workspaces/sodashiitsu-rust/crates/agent-observation)
   Compiling sodashitsu-display v0.1.0 (/workspaces/sodashiitsu-rust/crates/display)
   Compiling sodashitsu-machines v0.1.0 (/workspaces/sodashiitsu-rust/crates/machines)
   Compiling sodashitsu-preview-helper v0.1.0 (/workspaces/sodashiitsu-rust/crates/preview-helper)
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
   Compiling sodashitsu-work-inspection v0.1.0 (/workspaces/sodashiitsu-rust/crates/work-inspection)
   Compiling sodashitsu-tasks v0.1.0 (/workspaces/sodashiitsu-rust/crates/tasks)
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
    Finished `release` profile [optimized] target(s) in 1m 21s
     Running unittests src/main.rs (target/release/build/sodactl/8bb89204d8914d18/out/sodactl-8bb89204d8914d18)

running 84 tests
test agent_fork::flow::tests::fork_cli_never_reports_an_unconfirmed_launch_as_success ... ok
test agent_fork::tests::first_notice_requires_an_explicit_waited_worktree_and_caps_only_the_selected_wait ... ok
test agent_fork::tests::fork_cli_parses_target_and_uses_the_existing_safe_connection_policy ... ok
test agent_hook::linux::tests::copilot_start_uses_either_official_uuid_field_and_discards_other_fields ... ok
test agent_hook::linux::tests::reopened_input_stays_nonblocking_after_a_shared_reader_drains_the_pipe ... ok
test agent_hook::linux::tests::official_input_activity_keeps_only_the_engine_and_session ... ok
test agent_hook::linux::tests::long_codex_stop_reaches_the_adapter_from_a_real_pipe ... ok
test agent_keys::tests::agent_keys_all_arguments_are_validated_before_connecting ... ok
test agent_keys::tests::agent_keys_only_confirms_exact_full_receipts ... ok
test agent_read::tests::agent_read_replies_reject_foreign_runs_duplicates_and_other_shapes ... ok
test agent_read::tests::agent_read_arguments_require_the_current_exact_target_and_an_allowed_origin ... ok
test approval_reply::tests::approval_reply_uses_an_exact_request_and_rejects_arbitrary_keys ... ok
test graph_reads::tests::distinguishes_canonical_ids_prefixes_and_argument_errors ... ok
test graph_reads::tests::fork_source_rejects_a_prefix_shared_by_a_terminal_and_an_app ... ok
test graph_reads::tests::history_preserves_values_and_validates_current_contract_before_printing ... ok
test graph_reads::tests::projection_and_settings_reject_duplicate_or_malformed_entities ... ok
test graph_reads::tests::show_keeps_stopped_terminal_endpoints_and_escapes_table_labels ... ok
test handoff::target::tests::source_report_must_belong_to_the_requested_run_and_identify_a_transferable_record ... ok
test operations::parse::tests::current_targets_and_instance_filter_remain_distinct_values ... ok
test handoff::flow::tests::cli_distinguishes_early_input_and_the_current_endpoint_arguments ... ok
test operations::parse::tests::call_generates_uuid_once_or_retains_supplied_known_id_and_exact_u64 ... ok
test handoff::flow::tests::publication_status_records_the_precise_failed_request_and_retains_the_receipt ... ok
test handoff::target::tests::selected_machine_state_requires_the_requested_workspace_with_a_configured_project ... ok
test operations::parse::tests::duplicate_unknown_missing_and_conflicting_flags_never_build_intent ... ok
test agent_hook::linux::tests::codex_stop_preserves_only_correlation_and_has_a_bounded_large_payload ... ok
test pane_display::linux::placement_tests::placement_is_validated_before_content_file_is_opened ... ok
test operations::parse::tests::network_classification_is_explicit_and_preserves_local_package_dispatch ... ok
test pane_invocation::linux::tests::agent_report_requires_the_acknowledgement_for_its_own_run ... ok
test pane_invocation::linux::tests::an_open_socket_cannot_extend_the_deadline ... ok
test operations::parse::tests::malformed_identity_key_name_and_url_are_non_echoing_input_errors ... ok
test pane_invocation::linux::tests::ready_unix_sockets_cannot_send_or_complete_at_the_exact_deadline ... ok
test pane_display::events::tests::option_terminator_preserves_accepted_names_in_wait_and_events ... ok
test pane_invocation::linux::tests::exact_single_reply_is_required_from_the_expected_kernel_uid ... ok
test pane_question::tests::timeout_must_be_in_range_and_other_arguments_are_rejected ... ok
test pane_invocation::tests::current_flag_reserves_its_route_but_only_accepts_the_exact_command ... ok
test plugin::tests::signal_setup_failure_never_admits_an_operation ... ok
test project_exec::linux::tests::command_inputs_and_controls_are_bounded ... ok
test project_exec::linux::tests::exit_codes_preserve_the_reason_and_observation_is_successful ... ok
test project_exec::linux::tests::accepted_at_either_observation_deadline_is_reported_unknown ... ok
test project_read::tests::git_diff_rejects_an_option_in_place_of_the_path ... ok
test project_read::tests::git_diff_validates_options_and_emits_the_selected_comparison ... ok
test project_read::tests::git_history_sends_a_fixed_request_and_does_not_read_stdin ... ok
test project_read::tests::git_status_uses_the_fixed_query_and_one_validated_json_result ... ok
test project_read::tests::git_show_validates_the_commit_path_and_one_result ... ok
test project_read::tests::skill_cli_uses_one_typed_pane_operation_and_literal_selectors ... ok
test web_preview::helper::tests::helper_requires_a_management_url_and_a_full_viewer_id ... ok
test work_mcp::tests::edit::edit_arguments_are_strict_and_use_existing_path_id_version_and_text_types ... ok
test operations::parse::tests::params_native_json_bounds_and_duplicate_policy_are_checked_before_network ... ok
test work_mcp::tests::file_calls_reuse_typed_paths_and_cli_search_defaults ... ok
test work_mcp::tests::git::calls_validate_the_selected_action_and_reuse_cli_types ... ok
test work_mcp::tests::malformed_envelope_preserves_only_a_readable_id_and_does_not_dispatch ... ok
test work_mcp::tests::only_initialized_explicit_tool_calls_can_start_or_cancel ... ok
test work_mcp::tests::skill::skill_calls_use_only_fixed_selectors_and_keep_the_rpc_id ... ok
test work_mcp::tests::stdio_negotiates_and_preserves_frame_ids ... ok
test work_mcp::tests::edit::oversized_notices_and_non_save_requests_are_rejected_before_dispatch ... ok
test project_read::linux::tests::edit_cli_checks_stdin_before_connecting_and_keeps_exact_bytes ... ok
test work_mcp::tests::structural_limits_and_utf8_id_bytes_hold_across_frames ... ok
test work_mcp::tests::tools_list_exposes_one_object_usable_by_both_engines ... ok
test workspace::tests::destructive_operations_require_exact_id_and_explicit_confirmation ... ok
test workspace::tests::paths_and_options_are_rejected_before_network ... ok
test work_mcp::tests::largest_tool_output_can_be_wrapped_in_one_json_rpc_frame ... ok
test work_mcp::tests::malformed_frames_are_bounded_and_cannot_turn_into_requests ... ok
test work_mcp::tests::oversized_unterminated_frames_report_once_without_dispatching ... ok
test project_exec::linux::tests::interrupt_retries_only_a_proved_unsent_cancel ... ok
test project_exec::linux::tests::interrupt_during_start_waits_for_settlement_then_cancels_once ... ok
test work_mcp::tests::memory::memory_tool_parses_scoped_notes_and_keeps_rpc_ids_at_the_size_bound ... ok
test project_read::linux::tests::a_local_refusal_differs_from_a_lost_save_reply ... ok
test project_exec::linux::tests::a_wrong_identity_after_local_write_cannot_prove_non_submission ... ok
test plugin::tests::interrupt_inside_commit_waits_and_preserves_the_published_effect ... ok
test ws_client::tests::terminal_close_has_no_definitive_reply_and_expired_requests_are_unsent ... ok
test plugin::tests::deadline_inside_commit_preserves_publication_and_returns_124 ... ok
test plugin::tests::deadline_before_commit_waits_for_cleanup_and_is_not_success ... ok
test agent_fork::flow::notice_tests::same_directory_start_uses_the_confirmed_preview_for_both_engines ... ok
test plugin::tests::interrupt_before_commit_waits_for_real_cleanup_before_returning ... ok
test handoff::flow::tests::actual_flow_stops_before_finish_for_changed_source_and_before_install_on_b_refusal ... ok
test work_mcp::tests::a_large_valid_search_reply_keeps_all_text_and_partial_result_markers ... ok
test pane_invocation::linux::tests::preview_open_distinguishes_an_unsent_request_and_a_lost_or_partial_receipt ... ok
test work_mcp::tests::git::mcp_wraps_a_large_valid_git_diff_in_one_response ... ok
test ws_client::tests::actual_http_upgrade_negotiates_the_existing_protocol_and_validates_welcome ... ok
test work_mcp::tests::edit::escaped_edit_text_round_trips_in_a_single_response ... ok
test handoff::target::tests::selected_state_uses_the_original_scope_once_even_if_its_generation_ends ... ok
test ws_client::tests::an_ambiguous_buffered_request_cannot_be_flushed_by_a_later_call ... ok
test agent_fork::flow::notice_tests::same_directory_retries_only_the_read_only_capacity_reply ... ok
test agent_fork::flow::notice_tests::notice_wait_retries_rpc_capacity_but_preserves_terminal_results ... ok

test result: ok. 84 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.75s

     Running tests/agent_hook.rs (target/release/build/sodactl/bd836d074a63a9e2/out/agent_hook-bd836d074a63a9e2)

running 5 tests
test actual_hook_extracts_only_supported_fields_and_accepts_the_exact_input_budget ... ok
test actual_claude_child_hooks_extract_identifiers_and_allow_the_exact_stop_limit ... ok
test child_hooks_reject_invalid_identifiers_engines_and_event_specific_input_sizes ... ok
test bad_hook_material_is_silent_without_connecting_or_switching_authentication ... ok
test one_deadline_spans_slow_stdin_and_a_peer_that_keeps_its_reply_open ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.01s

     Running tests/cli.rs (target/release/build/sodactl/d02ed8b5426a2712/out/cli-d02ed8b5426a2712)

running 4 tests
test bad_frame_is_explicit_and_old_command_is_not_an_alias ... ok
test hex_and_file_inspect_current_frames ... ok
test invalid_hex_usage_and_io_have_distinct_errors ... ok
test bounded_file_input_accepts_limit_and_rejects_one_more ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

     Running tests/lines.rs (target/release/build/sodactl/f1eba4410c260f7c/out/lines-f1eba4410c260f7c)

running 3 tests
test hex_reports_utf8_errors_and_unfinished_tail ... ok
test file_reports_native_lines ... ok
test parser_and_input_limits_are_shared ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s

     Running tests/plugin.rs (target/release/build/sodactl/5442051d5be33bc5/out/plugin-5442051d5be33bc5)

running 6 tests
test existing_output_and_nonliteral_leaf_are_explicit_errors_without_overwrite ... ok
test real_local_pack_inspect_json_is_inert_and_needs_no_server_credentials ... ok
test tamper_symlink_and_unknown_json_are_fixed_diagnostics ... ok
test invalid_flags_and_unavailable_commands_never_start_file_work ... ok
test actual_deadline_returns_124_after_cleanup_without_publishing ... ok
test actual_sigint_and_sigterm_return_machine_readable_effect_and_reap ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s

     Running tests/plugin_managed.rs (target/release/build/sodactl/52e05e464da1dd3a/out/plugin_managed-52e05e464da1dd3a)

running 11 tests
test lost_stdout_still_reports_published_registration_and_retained_artifact_on_stderr ... ok
test input_conflicts_and_invalid_current_config_preserve_data_and_report_no_artifact ... ok
test management_output_failure_preserves_the_actual_disabled_registration_effect ... ok
test scopes_are_explicit_and_invalid_flags_or_readonly_listing_do_not_initialize ... ok
test real_management_signals_and_deadline_settle_before_releasing_a_held_registration_lease ... ok
test update_keeps_old_files_and_list_distinguishes_header_missing_from_unverified_payload ... ok
test cli_disable_and_remove_broken_packages_keep_user_data_and_current_error_effects ... ok
test cli_management_rejects_invalid_ids_scopes_and_manual_entries_without_initialization ... ok
test actual_native_and_node_install_in_both_scopes_is_disabled_inert_and_listed_unverified ... ok
test actual_cli_management_changes_both_scopes_and_removes_only_the_current_registration ... ok
test real_signals_during_accepted_install_and_deadline_preserve_placement_information ... ok

test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.39s

     Running tests/plugin_operations.rs (target/release/build/sodactl/b1887ab29d2c14e0/out/plugin_operations-b1887ab29d2c14e0)

running 12 tests
test malformed_input_and_noncanonical_session_do_not_contact_the_network ... ok
test actual_cli_call_sends_one_native_intent_with_generated_id_and_no_screen ... ok
test ambiguity_hints_use_read_only_current_state_and_never_retarget_or_resubmit ... ok
test semantic_cli_ignores_proxy_and_does_not_follow_redirects ... ok
test actual_cli_list_and_known_read_preserve_opaque_u64_json_strings ... ok
test lost_reply_retains_generated_uuid_and_explicit_known_read_never_resends_mutation ... ok
test response_header_status_duplicates_and_declared_or_streamed_caps_close_without_waiting ... ok
test strict_list_rejects_mismatched_target_key_unknown_schema_shape_and_duplicate_operation ... ok
test known_read_failure_never_claims_the_referenced_operation_was_not_executed ... ok
test post_attempt_http_failure_keeps_id_unknown_effect_and_never_echoes_author_or_headers ... ok
test strict_record_rejects_wrong_id_domain_extra_fields_effects_and_malformed_raw_results ... ok
test timeout_keeps_call_id_without_retry_or_claiming_the_operation_was_cancelled ... ok

test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 10.04s

     Running tests/server_client.rs (target/release/build/sodactl/825834c0a3c5363c/out/server_client-825834c0a3c5363c)

running 5 tests
test login_does_not_follow_redirects_to_another_listener ... ok
test tls_ca_options_are_explicit_bounded_and_cannot_disable_verification ... ok
test noncanonical_environment_and_set_cookie_secrets_are_rejected ... ok
test oversized_declared_or_streamed_responses_are_closed_before_waiting_for_the_body_end ... ok
test endpoint_and_environment_validation_never_echo_credentials ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s

     Running unittests src/lib.rs (target/release/build/sodashitsu-apps/9146da37adc21c15/out/sodashitsu_apps-9146da37adc21c15)

running 3 tests
test project_reply::tests::catalog_binds_workspace_and_exposes_revision ... ok
test project_reply::tests::project_completion_requires_a_clean_published_success_and_accepts_noop ... ok
test project_reply::tests::operation_binds_id_and_parses_inner_without_losing_other_outcomes ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/api.rs (target/release/build/sodashitsu-apps/4be63e4dbb15f71e/out/api-4be63e4dbb15f71e)

running 10 tests
test call_intent_preserves_exact_parameters_and_target_but_requires_all_fields ... ok
test canonical_prefix_references_are_bounded_without_implicit_coercion ... ok
test config_fields_selection_and_revision_are_required_current_values ... ok
test debug_does_not_disclose_config_keys_paths_or_call_params ... ok
test call_params_use_their_own_budget_and_allow_maximum_payload_envelope_margin ... ok
test config_project_path_and_view_names_are_native_bounded_and_do_not_execute ... ok
test duplicate_raw_fields_and_unknown_aliases_are_not_accepted_as_new_requests ... ok
test semantic_key_is_a_required_immutable_reference_and_instance_is_a_current_selector_kind ... ok
test strict_config_variants_roundtrip_without_generating_replacement_target_ids ... ok
test public_schema_and_result_json_preserve_uint64_through_outer_json_strings ... ok

test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/calls.rs (target/release/build/sodashitsu-apps/6cf743c009637f78/out/calls-6cf743c009637f78)

running 8 tests
test current_event_rejects_old_aliases_unknown_shape_duplicates_and_nonobject_params ... ok
test current_event_roundtrips_standard_integer_extremes ... ok
test event_debug_does_not_expose_key_operation_or_parameters ... ok
test opaque_keys_are_bounded_values_not_permissions_or_normalized_paths ... ok
test legal_maximum_escaped_key_and_parameters_fit_the_declared_envelope ... ok
test target_roundtrip_preserves_each_fixed_identity_and_registration_version ... ok
test exact_params_budget_is_separate_from_envelope_overhead ... ok
test parameter_depth_and_node_limits_count_actual_structure ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/values.rs (target/release/build/sodashitsu-apps/2c48dff07a14ec5f/out/values-2c48dff07a14ec5f)

running 12 tests
test author_result_has_strict_exclusive_fields_and_current_identity ... ok
test author_result_preserves_integer_extremes_and_null ... ok
test bytes_reject_invalid_utf8_duplicate_keys_and_whitespace_overflow ... ok
test current_register_is_strict_and_empty_operations_are_valid ... ok
test debug_never_exposes_author_schema_description_error_or_result ... ok
test descriptions_count_scalars_and_bytes_and_reject_control_or_bidi ... ok
test identities_are_canonical_nonnil_and_never_reused ... ok
test each_schema_has_an_encoded_byte_limit ... ok
test operation_names_and_registration_count_are_bounded_and_unique ... ok
test registration_depth_and_nodes_are_real_structural_limits ... ok
test aggregate_schema_and_whole_registration_budgets_are_separate ... ok
test author_result_limits_include_the_envelope_and_real_structure ... ok

test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/lib.rs (target/release/build/sodashitsu-management-client/d1e1d81cdd896e4c/out/sodashitsu_management_client-d1e1d81cdd896e4c)

running 21 tests
test agent_fork::tests::notice_wire_validates_each_identifier_and_strict_status_fields ... ok
test agent_fork::tests::fork_wire_checks_start_and_status_identities_and_strict_fields ... ok
test agent_fork::worktree::tests::validates_paths_revision_and_all_worktree_child_ids ... ok
test agent_history::tests::strict_catalogue_and_child_identity ... ok
test local_tui::tests::never_exposes_a_stream_to_http_until_the_peer_confirms_the_scope ... ok
test loopback::tests::accepts_only_numeric_loopback_and_safe_session_bytes ... ok
test local_tui::tests::rejects_an_unowned_peer_before_sending_even_the_control_request ... ok
test loopback::tests::machine_route_rejects_nil_ids ... ok
test loopback::tests::dropping_an_inflight_upgrade_closes_the_real_tcp_stream ... ok
test loopback::tests::authenticated_upgrade_exchanges_frames_over_the_owned_connection ... ok
test loopback::tests::reminder_http_reports_lost_response_as_unknown ... ok
test loopback::tests::machine_upgrade_uses_bound_scope_and_physical_connection ... ok
test loopback::tests::reminder_http_sends_cookie_and_origin_without_following_redirects ... ok
test tests::expired_deadline_precedes_ready_transport_on_the_same_poll ... ok
test tests::an_upgraded_transport_validates_welcome_before_sending_native_requests ... ok
test tests::pending_transport_is_not_repolled_when_readiness_arrives_after_deadline ... ok
test tests::rpc_envelopes_enforce_id_size_and_fixed_error_shape ... ok
test tests::worktree_notice_sends_only_an_explicit_selection_and_reads_the_recorded_child ... ok
test tests::graph_reads_share_a_socket_and_accept_bounded_results_beyond_default_nodes ... ok
test tests::state_event_is_observed_during_reply_and_idle_monitor_can_be_cancelled ... ok
test tests::guarded_resume_observes_queued_state_before_one_shot_send ... ok

test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.16s

   Doc-tests sodashitsu_apps

running 6 tests
test crates/apps/src/api.rs - api::ConfigRequest (line 121) - compile fail ... ok
test crates/apps/src/target.rs - target::CallTarget (line 33) - compile fail ... ok
test crates/apps/src/types.rs - types::Id (line 9) - compile fail ... ok
test crates/apps/src/commands.rs - commands::Register (line 31) - compile fail ... ok
test crates/apps/src/api.rs - api::CallRequest (line 275) - compile fail ... ok
test crates/apps/src/event.rs - event::AppCall (line 8) - compile fail ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.23s

   Doc-tests sodashitsu_management_client

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


```


T1現時点: unique 194件PASS（修正後全3package）、normal CLI16コマンドPASS。独立taskcheck R2指摘0。fixture単独初期化の一行だけrootがR2後に修正し単独5件PASS、cross/新しい独立最終へ申し送り。負対照2件は実assert失敗を確認し、exact bytes/modeと全sourcefreeze復元後、同じ保存済み正例でPASS。auth-v2のsetup panicは負対照成功に数えない。shared targetのsodactl test実行物はauth負対照版のため直接正例として使わず、保存済みv3を使うかcurrent sourceからcargoで再buildする。T1の通常CLI成果物はテスト限定fixture変更前v2で、製品処理は同一。work全体の正式pair/スモークはT4で未実施。

## T1 修正後の全対象パッケージ v2

実行receipt: [evidence/t1-unit-v2.json](evidence/t1-unit-v2.json)。終了0、70.552秒。

```text
   Compiling sodashitsu-apps v0.1.0 (/workspaces/sodashiitsu-rust/crates/apps)
warning: unused import: `STANDARD`
 --> third_party/alacritty_terminal/src/term/kitty_graphics.rs:5:69
  |
5 |     engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
  |                                                                     ^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `alacritty_terminal` (lib) generated 1 warning (run `cargo fix --lib -p alacritty_terminal` to apply 1 suggestion)
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
    Finished `release` profile [optimized] target(s) in 57.60s
     Running unittests src/main.rs (target/release/build/sodactl/8bb89204d8914d18/out/sodactl-8bb89204d8914d18)

running 87 tests
test agent_fork::flow::tests::fork_cli_never_reports_an_unconfirmed_launch_as_success ... ok
test agent_fork::tests::first_notice_requires_an_explicit_waited_worktree_and_caps_only_the_selected_wait ... ok
test agent_fork::tests::fork_cli_parses_target_and_uses_the_existing_safe_connection_policy ... ok
test agent_hook::linux::tests::copilot_start_uses_either_official_uuid_field_and_discards_other_fields ... ok
test agent_hook::linux::tests::reopened_input_stays_nonblocking_after_a_shared_reader_drains_the_pipe ... ok
test agent_keys::tests::agent_keys_all_arguments_are_validated_before_connecting ... ok
test agent_keys::tests::agent_keys_only_confirms_exact_full_receipts ... ok
test agent_read::tests::agent_read_arguments_require_the_current_exact_target_and_an_allowed_origin ... ok
test approval_reply::tests::approval_reply_uses_an_exact_request_and_rejects_arbitrary_keys ... ok
test agent_read::tests::agent_read_replies_reject_foreign_runs_duplicates_and_other_shapes ... ok
test graph_reads::tests::distinguishes_canonical_ids_prefixes_and_argument_errors ... ok
test agent_hook::linux::tests::long_codex_stop_reaches_the_adapter_from_a_real_pipe ... ok
test graph_reads::tests::fork_source_rejects_a_prefix_shared_by_a_terminal_and_an_app ... ok
test agent_hook::linux::tests::official_input_activity_keeps_only_the_engine_and_session ... ok
test agent_hook::linux::tests::codex_stop_preserves_only_correlation_and_has_a_bounded_large_payload ... ok
test graph_reads::tests::history_preserves_values_and_validates_current_contract_before_printing ... ok
test graph_reads::tests::show_keeps_stopped_terminal_endpoints_and_escapes_table_labels ... ok
test graph_reads::tests::projection_and_settings_reject_duplicate_or_malformed_entities ... ok
test handoff::flow::tests::cli_distinguishes_early_input_and_the_current_endpoint_arguments ... ok
test handoff::flow::tests::publication_status_records_the_precise_failed_request_and_retains_the_receipt ... ok
test handoff::target::tests::selected_machine_state_requires_the_requested_workspace_with_a_configured_project ... ok
test handoff::target::tests::source_report_must_belong_to_the_requested_run_and_identify_a_transferable_record ... ok
test operations::parse::tests::current_targets_and_instance_filter_remain_distinct_values ... ok
test operations::parse::tests::duplicate_unknown_missing_and_conflicting_flags_never_build_intent ... ok
test operations::parse::tests::call_generates_uuid_once_or_retains_supplied_known_id_and_exact_u64 ... ok
test operations::parse::tests::network_classification_is_explicit_and_preserves_local_package_dispatch ... ok
test operations::parse::tests::malformed_identity_key_name_and_url_are_non_echoing_input_errors ... ok
test pane_display::events::tests::option_terminator_preserves_accepted_names_in_wait_and_events ... ok
test pane_display::linux::placement_tests::placement_is_validated_before_content_file_is_opened ... ok
test operations::parse::tests::params_native_json_bounds_and_duplicate_policy_are_checked_before_network ... ok
test pane_invocation::linux::tests::agent_report_requires_the_acknowledgement_for_its_own_run ... ok
test pane_invocation::linux::tests::an_open_socket_cannot_extend_the_deadline ... ok
test pane_invocation::tests::current_flag_reserves_its_route_but_only_accepts_the_exact_command ... ok
test pane_invocation::linux::tests::exact_single_reply_is_required_from_the_expected_kernel_uid ... ok
test pane_invocation::linux::tests::ready_unix_sockets_cannot_send_or_complete_at_the_exact_deadline ... ok
test pane_question::tests::timeout_must_be_in_range_and_other_arguments_are_rejected ... ok
test plugin::tests::signal_setup_failure_never_admits_an_operation ... ok
test project_exec::linux::tests::command_inputs_and_controls_are_bounded ... ok
test project_exec::linux::tests::exit_codes_preserve_the_reason_and_observation_is_successful ... ok
test project_exec::linux::tests::accepted_at_either_observation_deadline_is_reported_unknown ... ok
test project_exec::linux::tests::interrupt_retries_only_a_proved_unsent_cancel ... ok
test project_read::tests::git_diff_rejects_an_option_in_place_of_the_path ... ok
test project_read::tests::git_status_uses_the_fixed_query_and_one_validated_json_result ... ok
test project_read::tests::git_history_sends_a_fixed_request_and_does_not_read_stdin ... ok
test web_preview::helper::tests::helper_requires_a_management_url_and_a_full_viewer_id ... ok
test project_read::tests::skill_cli_uses_one_typed_pane_operation_and_literal_selectors ... ok
test project_read::tests::git_diff_validates_options_and_emits_the_selected_comparison ... ok
test project_read::tests::git_show_validates_the_commit_path_and_one_result ... ok
test work_mcp::tests::edit::edit_arguments_are_strict_and_use_existing_path_id_version_and_text_types ... ok
test work_mcp::tests::git::calls_validate_the_selected_action_and_reuse_cli_types ... ok
test work_mcp::tests::malformed_envelope_preserves_only_a_readable_id_and_does_not_dispatch ... ok
test project_read::linux::tests::edit_cli_checks_stdin_before_connecting_and_keeps_exact_bytes ... ok
test work_mcp::tests::file_calls_reuse_typed_paths_and_cli_search_defaults ... ok
test work_mcp::tests::only_initialized_explicit_tool_calls_can_start_or_cancel ... ok
test work_mcp::tests::skill::skill_calls_use_only_fixed_selectors_and_keep_the_rpc_id ... ok
test work_mcp::tests::stdio_negotiates_and_preserves_frame_ids ... ok
test work_mcp::tests::structural_limits_and_utf8_id_bytes_hold_across_frames ... ok
test work_mcp::tests::tools_list_exposes_one_object_usable_by_both_engines ... ok
test workspace::tests::destructive_operations_require_exact_id_and_explicit_confirmation ... ok
test work_mcp::tests::edit::oversized_notices_and_non_save_requests_are_rejected_before_dispatch ... ok
test workspace::tests::paths_and_options_are_rejected_before_network ... ok
test work_mcp::tests::malformed_frames_are_bounded_and_cannot_turn_into_requests ... ok
test work_mcp::tests::largest_tool_output_can_be_wrapped_in_one_json_rpc_frame ... ok
test work_mcp::tests::oversized_unterminated_frames_report_once_without_dispatching ... ok
test work_mcp::tests::memory::memory_tool_parses_scoped_notes_and_keeps_rpc_ids_at_the_size_bound ... ok
test work_mcp::tests::a_large_valid_search_reply_keeps_all_text_and_partial_result_markers ... ok
test project_exec::linux::tests::interrupt_during_start_waits_for_settlement_then_cancels_once ... ok
test project_exec::linux::tests::a_wrong_identity_after_local_write_cannot_prove_non_submission ... ok
test project_read::linux::tests::a_local_refusal_differs_from_a_lost_save_reply ... ok
test ws_client::tests::terminal_close_has_no_definitive_reply_and_expired_requests_are_unsent ... ok
test plugin::tests::deadline_before_commit_waits_for_cleanup_and_is_not_success ... ok
test plugin::tests::deadline_inside_commit_preserves_publication_and_returns_124 ... ok
test agent_fork::flow::notice_tests::same_directory_start_uses_the_confirmed_preview_for_both_engines ... ok
test plugin::tests::interrupt_inside_commit_waits_and_preserves_the_published_effect ... ok
test handoff::flow::tests::actual_flow_stops_before_finish_for_changed_source_and_before_install_on_b_refusal ... ok
test plugin::tests::interrupt_before_commit_waits_for_real_cleanup_before_returning ... ok
test workspace::tests::mutation_auth_response_preserves_workspace_and_send_phase ... ok
test workspace::project::tests::change_auth_response_preserves_operation_and_workspace ... ok
test workspace::tests::http_auth_error_requires_exact_status_and_bounded_json ... ok
test work_mcp::tests::git::mcp_wraps_a_large_valid_git_diff_in_one_response ... ok
test pane_invocation::linux::tests::preview_open_distinguishes_an_unsent_request_and_a_lost_or_partial_receipt ... ok
test ws_client::tests::actual_http_upgrade_negotiates_the_existing_protocol_and_validates_welcome ... ok
test work_mcp::tests::edit::escaped_edit_text_round_trips_in_a_single_response ... ok
test handoff::target::tests::selected_state_uses_the_original_scope_once_even_if_its_generation_ends ... ok
test ws_client::tests::an_ambiguous_buffered_request_cannot_be_flushed_by_a_later_call ... ok
test agent_fork::flow::notice_tests::same_directory_retries_only_the_read_only_capacity_reply ... ok
test agent_fork::flow::notice_tests::notice_wait_retries_rpc_capacity_but_preserves_terminal_results ... ok

test result: ok. 87 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.76s

     Running tests/agent_hook.rs (target/release/build/sodactl/bd836d074a63a9e2/out/agent_hook-bd836d074a63a9e2)

running 5 tests
test actual_claude_child_hooks_extract_identifiers_and_allow_the_exact_stop_limit ... ok
test actual_hook_extracts_only_supported_fields_and_accepts_the_exact_input_budget ... ok
test child_hooks_reject_invalid_identifiers_engines_and_event_specific_input_sizes ... ok
test bad_hook_material_is_silent_without_connecting_or_switching_authentication ... ok
test one_deadline_spans_slow_stdin_and_a_peer_that_keeps_its_reply_open ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.02s

     Running tests/cli.rs (target/release/build/sodactl/d02ed8b5426a2712/out/cli-d02ed8b5426a2712)

running 4 tests
test bad_frame_is_explicit_and_old_command_is_not_an_alias ... ok
test hex_and_file_inspect_current_frames ... ok
test invalid_hex_usage_and_io_have_distinct_errors ... ok
test bounded_file_input_accepts_limit_and_rejects_one_more ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s

     Running tests/lines.rs (target/release/build/sodactl/f1eba4410c260f7c/out/lines-f1eba4410c260f7c)

running 3 tests
test file_reports_native_lines ... ok
test hex_reports_utf8_errors_and_unfinished_tail ... ok
test parser_and_input_limits_are_shared ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

     Running tests/plugin.rs (target/release/build/sodactl/5442051d5be33bc5/out/plugin-5442051d5be33bc5)

running 6 tests
test existing_output_and_nonliteral_leaf_are_explicit_errors_without_overwrite ... ok
test real_local_pack_inspect_json_is_inert_and_needs_no_server_credentials ... ok
test tamper_symlink_and_unknown_json_are_fixed_diagnostics ... ok
test invalid_flags_and_unavailable_commands_never_start_file_work ... ok
test actual_deadline_returns_124_after_cleanup_without_publishing ... ok
test actual_sigint_and_sigterm_return_machine_readable_effect_and_reap ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

     Running tests/plugin_managed.rs (target/release/build/sodactl/52e05e464da1dd3a/out/plugin_managed-52e05e464da1dd3a)

running 11 tests
test input_conflicts_and_invalid_current_config_preserve_data_and_report_no_artifact ... ok
test lost_stdout_still_reports_published_registration_and_retained_artifact_on_stderr ... ok
test management_output_failure_preserves_the_actual_disabled_registration_effect ... ok
test scopes_are_explicit_and_invalid_flags_or_readonly_listing_do_not_initialize ... ok
test real_management_signals_and_deadline_settle_before_releasing_a_held_registration_lease ... ok
test update_keeps_old_files_and_list_distinguishes_header_missing_from_unverified_payload ... ok
test cli_disable_and_remove_broken_packages_keep_user_data_and_current_error_effects ... ok
test actual_native_and_node_install_in_both_scopes_is_disabled_inert_and_listed_unverified ... ok
test cli_management_rejects_invalid_ids_scopes_and_manual_entries_without_initialization ... ok
test actual_cli_management_changes_both_scopes_and_removes_only_the_current_registration ... ok
test real_signals_during_accepted_install_and_deadline_preserve_placement_information ... ok

test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.33s

     Running tests/plugin_operations.rs (target/release/build/sodactl/b1887ab29d2c14e0/out/plugin_operations-b1887ab29d2c14e0)

running 12 tests
test actual_cli_call_sends_one_native_intent_with_generated_id_and_no_screen ... ok
test ambiguity_hints_use_read_only_current_state_and_never_retarget_or_resubmit ... ok
test malformed_input_and_noncanonical_session_do_not_contact_the_network ... ok
test lost_reply_retains_generated_uuid_and_explicit_known_read_never_resends_mutation ... ok
test actual_cli_list_and_known_read_preserve_opaque_u64_json_strings ... ok
test semantic_cli_ignores_proxy_and_does_not_follow_redirects ... ok
test response_header_status_duplicates_and_declared_or_streamed_caps_close_without_waiting ... ok
test strict_list_rejects_mismatched_target_key_unknown_schema_shape_and_duplicate_operation ... ok
test known_read_failure_never_claims_the_referenced_operation_was_not_executed ... ok
test post_attempt_http_failure_keeps_id_unknown_effect_and_never_echoes_author_or_headers ... ok
test strict_record_rejects_wrong_id_domain_extra_fields_effects_and_malformed_raw_results ... ok
test timeout_keeps_call_id_without_retry_or_claiming_the_operation_was_cancelled ... ok

test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 10.01s

     Running tests/server_client.rs (target/release/build/sodactl/825834c0a3c5363c/out/server_client-825834c0a3c5363c)

running 5 tests
test login_does_not_follow_redirects_to_another_listener ... ok
test tls_ca_options_are_explicit_bounded_and_cannot_disable_verification ... ok
test noncanonical_environment_and_set_cookie_secrets_are_rejected ... ok
test oversized_declared_or_streamed_responses_are_closed_before_waiting_for_the_body_end ... ok
test endpoint_and_environment_validation_never_echo_credentials ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

     Running unittests src/lib.rs (target/release/build/sodashitsu-apps/9146da37adc21c15/out/sodashitsu_apps-9146da37adc21c15)

running 4 tests
test project_reply::tests::config_rejection_accepts_only_known_error_codes ... ok
test project_reply::tests::catalog_binds_workspace_and_exposes_revision ... ok
test project_reply::tests::operation_binds_id_and_parses_inner_without_losing_other_outcomes ... ok
test project_reply::tests::project_completion_requires_a_clean_published_success_and_accepts_noop ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/api.rs (target/release/build/sodashitsu-apps/4be63e4dbb15f71e/out/api-4be63e4dbb15f71e)

running 10 tests
test call_intent_preserves_exact_parameters_and_target_but_requires_all_fields ... ok
test config_project_path_and_view_names_are_native_bounded_and_do_not_execute ... ok
test canonical_prefix_references_are_bounded_without_implicit_coercion ... ok
test call_params_use_their_own_budget_and_allow_maximum_payload_envelope_margin ... ok
test debug_does_not_disclose_config_keys_paths_or_call_params ... ok
test config_fields_selection_and_revision_are_required_current_values ... ok
test duplicate_raw_fields_and_unknown_aliases_are_not_accepted_as_new_requests ... ok
test semantic_key_is_a_required_immutable_reference_and_instance_is_a_current_selector_kind ... ok
test strict_config_variants_roundtrip_without_generating_replacement_target_ids ... ok
test public_schema_and_result_json_preserve_uint64_through_outer_json_strings ... ok

test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/calls.rs (target/release/build/sodashitsu-apps/6cf743c009637f78/out/calls-6cf743c009637f78)

running 8 tests
test current_event_rejects_old_aliases_unknown_shape_duplicates_and_nonobject_params ... ok
test event_debug_does_not_expose_key_operation_or_parameters ... ok
test current_event_roundtrips_standard_integer_extremes ... ok
test opaque_keys_are_bounded_values_not_permissions_or_normalized_paths ... ok
test legal_maximum_escaped_key_and_parameters_fit_the_declared_envelope ... ok
test exact_params_budget_is_separate_from_envelope_overhead ... ok
test target_roundtrip_preserves_each_fixed_identity_and_registration_version ... ok
test parameter_depth_and_node_limits_count_actual_structure ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/values.rs (target/release/build/sodashitsu-apps/2c48dff07a14ec5f/out/values-2c48dff07a14ec5f)

running 12 tests
test author_result_has_strict_exclusive_fields_and_current_identity ... ok
test author_result_preserves_integer_extremes_and_null ... ok
test bytes_reject_invalid_utf8_duplicate_keys_and_whitespace_overflow ... ok
test current_register_is_strict_and_empty_operations_are_valid ... ok
test debug_never_exposes_author_schema_description_error_or_result ... ok
test aggregate_schema_and_whole_registration_budgets_are_separate ... ok
test each_schema_has_an_encoded_byte_limit ... ok
test descriptions_count_scalars_and_bytes_and_reject_control_or_bidi ... ok
test operation_names_and_registration_count_are_bounded_and_unique ... ok
test identities_are_canonical_nonnil_and_never_reused ... ok
test registration_depth_and_nodes_are_real_structural_limits ... ok
test author_result_limits_include_the_envelope_and_real_structure ... ok

test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/lib.rs (target/release/build/sodashitsu-management-client/d1e1d81cdd896e4c/out/sodashitsu_management_client-d1e1d81cdd896e4c)

running 21 tests
test agent_fork::tests::notice_wire_validates_each_identifier_and_strict_status_fields ... ok
test agent_fork::tests::fork_wire_checks_start_and_status_identities_and_strict_fields ... ok
test agent_history::tests::strict_catalogue_and_child_identity ... ok
test agent_fork::worktree::tests::validates_paths_revision_and_all_worktree_child_ids ... ok
test local_tui::tests::never_exposes_a_stream_to_http_until_the_peer_confirms_the_scope ... ok
test local_tui::tests::rejects_an_unowned_peer_before_sending_even_the_control_request ... ok
test loopback::tests::accepts_only_numeric_loopback_and_safe_session_bytes ... ok
test loopback::tests::machine_route_rejects_nil_ids ... ok
test loopback::tests::dropping_an_inflight_upgrade_closes_the_real_tcp_stream ... ok
test loopback::tests::authenticated_upgrade_exchanges_frames_over_the_owned_connection ... ok
test loopback::tests::reminder_http_reports_lost_response_as_unknown ... ok
test loopback::tests::machine_upgrade_uses_bound_scope_and_physical_connection ... ok
test tests::expired_deadline_precedes_ready_transport_on_the_same_poll ... ok
test loopback::tests::reminder_http_sends_cookie_and_origin_without_following_redirects ... ok
test tests::an_upgraded_transport_validates_welcome_before_sending_native_requests ... ok
test tests::pending_transport_is_not_repolled_when_readiness_arrives_after_deadline ... ok
test tests::rpc_envelopes_enforce_id_size_and_fixed_error_shape ... ok
test tests::worktree_notice_sends_only_an_explicit_selection_and_reads_the_recorded_child ... ok
test tests::graph_reads_share_a_socket_and_accept_bounded_results_beyond_default_nodes ... ok
test tests::state_event_is_observed_during_reply_and_idle_monitor_can_be_cancelled ... ok
test tests::guarded_resume_observes_queued_state_before_one_shot_send ... ok

test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.16s

   Doc-tests sodashitsu_apps

running 6 tests
test crates/apps/src/api.rs - api::ConfigRequest (line 121) - compile fail ... ok
test crates/apps/src/target.rs - target::CallTarget (line 33) - compile fail ... ok
test crates/apps/src/api.rs - api::CallRequest (line 275) - compile fail ... ok
test crates/apps/src/event.rs - event::AppCall (line 8) - compile fail ... ok
test crates/apps/src/types.rs - types::Id (line 9) - compile fail ... ok
test crates/apps/src/commands.rs - commands::Register (line 31) - compile fail ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s

   Doc-tests sodashitsu_management_client

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


```

## 通常CLI実経路 v2（既存固定serverと新CLI）

実行receipt: [evidence/t1-actual-cli-v2.json](evidence/t1-actual-cli-v2.json)。終了0、0.974秒。

```text
normal workspace/PJ CLI smoke passed 16 commands

```

## journal回帰の実負対照 v2

実行receipt: [evidence/t1-nc-journal-v2.json](evidence/t1-nc-journal-v2.json)。終了101、14.757秒。

```text
   Compiling sodashitsu-protocol v0.1.0 (/workspaces/sodashiitsu-rust/crates/protocol)
   Compiling sodashitsu-domain v0.1.0 (/workspaces/sodashiitsu-rust/crates/domain)
   Compiling sodashitsu-apps v0.1.0 (/workspaces/sodashiitsu-rust/crates/apps)
    Finished `release` profile [optimized] target(s) in 14.70s
     Running unittests src/lib.rs (target/release/build/sodashitsu-apps/60aae32c657149a6/out/sodashitsu_apps-60aae32c657149a6)

running 1 test
test project_reply::tests::config_rejection_accepts_only_known_error_codes ... FAILED

failures:

---- project_reply::tests::config_rejection_accepts_only_known_error_codes stdout ----

thread 'project_reply::tests::config_rejection_accepts_only_known_error_codes' (2765612) panicked at crates/apps/src/project_reply.rs:278:9:
assertion failed: ConfigOperation::parse(&bytes(v), Id::parse(A).unwrap()).is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    project_reply::tests::config_rejection_accepts_only_known_error_codes

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-apps --lib`

```

## journal同じ保存済み正例の再通過

実行receipt: [evidence/t1-nc-journal-v2-same-positive.json](evidence/t1-nc-journal-v2-same-positive.json)。終了0、0.003秒。

```text

running 1 test
test project_reply::tests::config_rejection_accepts_only_known_error_codes ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.00s


```

## auth負対照 v2はfixture初期化失敗で不成立

実行receipt: [evidence/t1-nc-auth-v2.json](evidence/t1-nc-auth-v2.json)。終了101、52.462秒。

```text
warning: unused import: `STANDARD`
 --> third_party/alacritty_terminal/src/term/kitty_graphics.rs:5:69
  |
5 |     engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
  |                                                                     ^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

   Compiling sodashitsu-apps v0.1.0 (/workspaces/sodashiitsu-rust/crates/apps)
warning: `alacritty_terminal` (lib) generated 1 warning (run `cargo fix --lib -p alacritty_terminal` to apply 1 suggestion)
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
    Finished `release` profile [optimized] target(s) in 52.36s
     Running unittests src/main.rs (target/release/build/sodactl/8bb89204d8914d18/out/sodactl-8bb89204d8914d18)

running 1 test
test workspace::tests::http_auth_error_requires_exact_status_and_bounded_json ... FAILED

failures:

---- workspace::tests::http_auth_error_requires_exact_status_and_bounded_json stdout ----

thread 'workspace::tests::http_auth_error_requires_exact_status_and_bounded_json' (2768472) panicked at /home/asaomaro/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/reqwest-0.13.5/src/async_impl/client.rs:2501:5:
No rustls crypto provider is configured. When using the `rustls-no-provider` feature you must install a crypto provider before building a Client. For example: `rustls::crypto::aws_lc_rs::default_provider().install_default().unwrap();` See https://docs.rs/rustls/latest/rustls/#cryptography-providers for details.
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    workspace::tests::http_auth_error_requires_exact_status_and_bounded_json

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 86 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodactl --bin sodactl`

```

## fixture単独正例 v3

実行receipt: [evidence/t1-cli-single-tests-v3.json](evidence/t1-cli-single-tests-v3.json)。終了0、40.607秒。

```text
warning: unused import: `STANDARD`
 --> third_party/alacritty_terminal/src/term/kitty_graphics.rs:5:69
  |
5 |     engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
  |                                                                     ^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `alacritty_terminal` (lib) generated 1 warning (run `cargo fix --lib -p alacritty_terminal` to apply 1 suggestion)
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
    Finished `release` profile [optimized] target(s) in 40.44s
     Running unittests src/main.rs (target/release/build/sodactl/8bb89204d8914d18/out/sodactl-8bb89204d8914d18)

running 5 tests
test workspace::tests::destructive_operations_require_exact_id_and_explicit_confirmation ... ok
test workspace::tests::paths_and_options_are_rejected_before_network ... ok
test workspace::tests::mutation_auth_response_preserves_workspace_and_send_phase ... ok
test workspace::project::tests::change_auth_response_preserves_operation_and_workspace ... ok
test workspace::tests::http_auth_error_requires_exact_status_and_bounded_json ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 82 filtered out; finished in 0.05s

     Running tests/agent_hook.rs (target/release/build/sodactl/bd836d074a63a9e2/out/agent_hook-bd836d074a63a9e2)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s

     Running tests/cli.rs (target/release/build/sodactl/d02ed8b5426a2712/out/cli-d02ed8b5426a2712)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.00s

     Running tests/lines.rs (target/release/build/sodactl/f1eba4410c260f7c/out/lines-f1eba4410c260f7c)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.00s

     Running tests/plugin.rs (target/release/build/sodactl/5442051d5be33bc5/out/plugin-5442051d5be33bc5)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.00s

     Running tests/plugin_managed.rs (target/release/build/sodactl/52e05e464da1dd3a/out/plugin_managed-52e05e464da1dd3a)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 11 filtered out; finished in 0.00s

     Running tests/plugin_operations.rs (target/release/build/sodactl/b1887ab29d2c14e0/out/plugin_operations-b1887ab29d2c14e0)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 12 filtered out; finished in 0.00s

     Running tests/server_client.rs (target/release/build/sodactl/825834c0a3c5363c/out/server_client-825834c0a3c5363c)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s


```

## auth回帰の実負対照 v3

実行receipt: [evidence/t1-nc-auth-v3.json](evidence/t1-nc-auth-v3.json)。終了101、36.679秒。

```text
warning: unused import: `STANDARD`
 --> third_party/alacritty_terminal/src/term/kitty_graphics.rs:5:69
  |
5 |     engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
  |                                                                     ^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `alacritty_terminal` (lib) generated 1 warning (run `cargo fix --lib -p alacritty_terminal` to apply 1 suggestion)
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
    Finished `release` profile [optimized] target(s) in 36.59s
     Running unittests src/main.rs (target/release/build/sodactl/8bb89204d8914d18/out/sodactl-8bb89204d8914d18)

running 1 test
test workspace::tests::http_auth_error_requires_exact_status_and_bounded_json ... FAILED

failures:

---- workspace::tests::http_auth_error_requires_exact_status_and_bounded_json stdout ----

thread 'workspace::tests::http_auth_error_requires_exact_status_and_bounded_json' (2772816) panicked at crates/sodactl/src/workspace.rs:522:13:
assertion `left == right` failed
  left: "not_sent"
 right: "rejected"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    workspace::tests::http_auth_error_requires_exact_status_and_bounded_json

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 86 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodactl --bin sodactl`

```

## auth同じ保存済み正例の再通過

実行receipt: [evidence/t1-nc-auth-v3-same-positive.json](evidence/t1-nc-auth-v3-same-positive.json)。終了0、0.032秒。

```text

running 1 test
test workspace::tests::http_auth_error_requires_exact_status_and_bounded_json ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 86 filtered out; finished in 0.02s


```

source-freeze-t1-v3: 1868 files、SHA 852c0a3f63d91ebe0fcefd2454336facb187635ed26077dcf2d0bcbc1973787e。各負対照のfinallyでsource bytes/modeを戻し、freeze一致を確認。


## T2検証の条件

全T3作者が編集STOP後にT2対象のsodactlだけをfmt/build/testした。TUIは未完成でコンパイル/受入していない。source freezeは1876files、SHA6bf17091022efa3102a5c38b65275073fcd7198297e1414d6f95ae1e121fcbe1、前後一致。CLI138件PASS48.596秒、既存型/APIを使う通常CLI22コマンドPASS1.0秒。新CLIは47de232a25eada22c2f8efeb3ffafa37e5cc6f778a42b89873db02da12d48a2e/0755、受入済み固定serverを再利用。新しい全work配布pair/正式smokeはT4で未実施。T2独立点検R1指摘0。

fixture v1/v2の失敗は製品退行ではなくrootの準備不足。PJを通常一時dirへ移し、既存namespace helperと同じbyte一致のtrusted loaderをprivate mountした。host loaderのmetadata/hashは実行前後一致。製品保護は変更しなかった。docID照合だけ除去すると実assert FAIL、source bytes/mode/full freeze復元後、同じ保存済み正例PASS。shared target CLI test binaryは負対照版のため正例として直接使わない。

## T2 CLI全対象テスト138件

[evidence/t2-unit-v1.json](evidence/t2-unit-v1.json)、終了0、48.596秒。

```text
warning: unused import: `STANDARD`
 --> third_party/alacritty_terminal/src/term/kitty_graphics.rs:5:69
  |
5 |     engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
  |                                                                     ^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `alacritty_terminal` (lib) generated 1 warning (run `cargo fix --lib -p alacritty_terminal` to apply 1 suggestion)
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
    Finished `release` profile [optimized] target(s) in 36.31s
     Running unittests src/main.rs (target/release/build/sodactl/8bb89204d8914d18/out/sodactl-8bb89204d8914d18)

running 92 tests
test agent_fork::flow::tests::fork_cli_never_reports_an_unconfirmed_launch_as_success ... ok
test agent_fork::tests::first_notice_requires_an_explicit_waited_worktree_and_caps_only_the_selected_wait ... ok
test agent_hook::linux::tests::copilot_start_uses_either_official_uuid_field_and_discards_other_fields ... ok
test agent_fork::tests::fork_cli_parses_target_and_uses_the_existing_safe_connection_policy ... ok
test agent_hook::linux::tests::codex_stop_preserves_only_correlation_and_has_a_bounded_large_payload ... ok
test agent_hook::linux::tests::reopened_input_stays_nonblocking_after_a_shared_reader_drains_the_pipe ... ok
test agent_hook::linux::tests::official_input_activity_keeps_only_the_engine_and_session ... ok
test agent_hook::linux::tests::long_codex_stop_reaches_the_adapter_from_a_real_pipe ... ok
test agent_keys::tests::agent_keys_all_arguments_are_validated_before_connecting ... ok
test agent_keys::tests::agent_keys_only_confirms_exact_full_receipts ... ok
test agent_read::tests::agent_read_arguments_require_the_current_exact_target_and_an_allowed_origin ... ok
test agent_read::tests::agent_read_replies_reject_foreign_runs_duplicates_and_other_shapes ... ok
test approval_reply::tests::approval_reply_uses_an_exact_request_and_rejects_arbitrary_keys ... ok
test graph_reads::tests::distinguishes_canonical_ids_prefixes_and_argument_errors ... ok
test graph_reads::tests::fork_source_rejects_a_prefix_shared_by_a_terminal_and_an_app ... ok
test graph_reads::tests::history_preserves_values_and_validates_current_contract_before_printing ... ok
test graph_reads::tests::projection_and_settings_reject_duplicate_or_malformed_entities ... ok
test graph_reads::tests::show_keeps_stopped_terminal_endpoints_and_escapes_table_labels ... ok
test handoff::flow::tests::cli_distinguishes_early_input_and_the_current_endpoint_arguments ... ok
test handoff::flow::tests::publication_status_records_the_precise_failed_request_and_retains_the_receipt ... ok
test handoff::target::tests::selected_machine_state_requires_the_requested_workspace_with_a_configured_project ... ok
test handoff::target::tests::source_report_must_belong_to_the_requested_run_and_identify_a_transferable_record ... ok
test operations::parse::tests::call_generates_uuid_once_or_retains_supplied_known_id_and_exact_u64 ... ok
test operations::parse::tests::current_targets_and_instance_filter_remain_distinct_values ... ok
test operations::parse::tests::duplicate_unknown_missing_and_conflicting_flags_never_build_intent ... ok
test operations::parse::tests::malformed_identity_key_name_and_url_are_non_echoing_input_errors ... ok
test operations::parse::tests::network_classification_is_explicit_and_preserves_local_package_dispatch ... ok
test pane_display::linux::placement_tests::placement_is_validated_before_content_file_is_opened ... ok
test pane_display::events::tests::option_terminator_preserves_accepted_names_in_wait_and_events ... ok
test pane_invocation::linux::tests::an_open_socket_cannot_extend_the_deadline ... ok
test pane_invocation::linux::tests::agent_report_requires_the_acknowledgement_for_its_own_run ... ok
test pane_invocation::tests::current_flag_reserves_its_route_but_only_accepts_the_exact_command ... ok
test pane_question::tests::timeout_must_be_in_range_and_other_arguments_are_rejected ... ok
test agent_fork::flow::notice_tests::same_directory_start_uses_the_confirmed_preview_for_both_engines ... ok
test handoff::flow::tests::actual_flow_stops_before_finish_for_changed_source_and_before_install_on_b_refusal ... ok
test pane_invocation::linux::tests::ready_unix_sockets_cannot_send_or_complete_at_the_exact_deadline ... ok
test operations::parse::tests::params_native_json_bounds_and_duplicate_policy_are_checked_before_network ... ok
test pane_invocation::linux::tests::exact_single_reply_is_required_from_the_expected_kernel_uid ... ok
test plugin::tests::signal_setup_failure_never_admits_an_operation ... ok
test plugin::tests::deadline_before_commit_waits_for_cleanup_and_is_not_success ... ok
test project_exec::linux::tests::command_inputs_and_controls_are_bounded ... ok
test project_exec::linux::tests::a_wrong_identity_after_local_write_cannot_prove_non_submission ... ok
test project_exec::linux::tests::exit_codes_preserve_the_reason_and_observation_is_successful ... ok
test project_exec::linux::tests::accepted_at_either_observation_deadline_is_reported_unknown ... ok
test project_exec::linux::tests::interrupt_during_start_waits_for_settlement_then_cancels_once ... ok
test project_exec::linux::tests::interrupt_retries_only_a_proved_unsent_cancel ... ok
test plugin::tests::deadline_inside_commit_preserves_publication_and_returns_124 ... ok
test project_read::tests::git_diff_rejects_an_option_in_place_of_the_path ... ok
test plugin::tests::interrupt_before_commit_waits_for_real_cleanup_before_returning ... ok
test project_read::linux::tests::a_local_refusal_differs_from_a_lost_save_reply ... ok
test project_read::tests::git_history_sends_a_fixed_request_and_does_not_read_stdin ... ok
test project_read::tests::git_show_validates_the_commit_path_and_one_result ... ok
test project_read::tests::git_status_uses_the_fixed_query_and_one_validated_json_result ... ok
test project_read::tests::git_diff_validates_options_and_emits_the_selected_comparison ... ok
test work_mcp::tests::edit::edit_arguments_are_strict_and_use_existing_path_id_version_and_text_types ... ok
test project_read::tests::skill_cli_uses_one_typed_pane_operation_and_literal_selectors ... ok
test web_preview::helper::tests::helper_requires_a_management_url_and_a_full_viewer_id ... ok
test plugin::tests::interrupt_inside_commit_waits_and_preserves_the_published_effect ... ok
test work_mcp::tests::stdio_negotiates_and_preserves_frame_ids ... ok
test work_mcp::tests::structural_limits_and_utf8_id_bytes_hold_across_frames ... ok
test work_mcp::tests::tools_list_exposes_one_object_usable_by_both_engines ... ok
test work_mcp::tests::git::calls_validate_the_selected_action_and_reuse_cli_types ... ok
test work_mcp::tests::file_calls_reuse_typed_paths_and_cli_search_defaults ... ok
test workspace::file_git_args_tests::file_save_cannot_override_document_target_and_flags_are_unique ... ok
test workspace::files::tests::save_receipt_is_bound_and_classified ... ok
test workspace::git::tests::replies_must_match_workspace_commit_and_mode ... ok
test work_mcp::tests::skill::skill_calls_use_only_fixed_selectors_and_keep_the_rpc_id ... ok
test work_mcp::tests::only_initialized_explicit_tool_calls_can_start_or_cancel ... ok
test workspace::tests::destructive_operations_require_exact_id_and_explicit_confirmation ... ok
test workspace::tests::paths_and_options_are_rejected_before_network ... ok
test work_mcp::tests::edit::oversized_notices_and_non_save_requests_are_rejected_before_dispatch ... ok
test work_mcp::tests::malformed_envelope_preserves_only_a_readable_id_and_does_not_dispatch ... ok
test workspace::files::tests::stdin_bound_and_utf8_are_checked ... ok
test project_read::linux::tests::edit_cli_checks_stdin_before_connecting_and_keeps_exact_bytes ... ok
test work_mcp::tests::malformed_frames_are_bounded_and_cannot_turn_into_requests ... ok
test work_mcp::tests::largest_tool_output_can_be_wrapped_in_one_json_rpc_frame ... ok
test work_mcp::tests::oversized_unterminated_frames_report_once_without_dispatching ... ok
test work_mcp::tests::memory::memory_tool_parses_scoped_notes_and_keeps_rpc_ids_at_the_size_bound ... ok
test work_mcp::tests::a_large_valid_search_reply_keeps_all_text_and_partial_result_markers ... ok
test ws_client::tests::terminal_close_has_no_definitive_reply_and_expired_requests_are_unsent ... ok
test workspace::tests::mutation_auth_response_preserves_workspace_and_send_phase ... ok
test workspace::project::tests::change_auth_response_preserves_operation_and_workspace ... ok
test workspace::files::tests::strict_file_errors_do_not_confuse_server_failures_with_rejections ... ok
test work_mcp::tests::git::mcp_wraps_a_large_valid_git_diff_in_one_response ... ok
test workspace::tests::http_auth_error_requires_exact_status_and_bounded_json ... ok
test pane_invocation::linux::tests::preview_open_distinguishes_an_unsent_request_and_a_lost_or_partial_receipt ... ok
test ws_client::tests::actual_http_upgrade_negotiates_the_existing_protocol_and_validates_welcome ... ok
test handoff::target::tests::selected_state_uses_the_original_scope_once_even_if_its_generation_ends ... ok
test work_mcp::tests::edit::escaped_edit_text_round_trips_in_a_single_response ... ok
test ws_client::tests::an_ambiguous_buffered_request_cannot_be_flushed_by_a_later_call ... ok
test agent_fork::flow::notice_tests::same_directory_retries_only_the_read_only_capacity_reply ... ok
test agent_fork::flow::notice_tests::notice_wait_retries_rpc_capacity_but_preserves_terminal_results ... ok

test result: ok. 92 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.71s

     Running tests/agent_hook.rs (target/release/build/sodactl/bd836d074a63a9e2/out/agent_hook-bd836d074a63a9e2)

running 5 tests
test actual_hook_extracts_only_supported_fields_and_accepts_the_exact_input_budget ... ok
test actual_claude_child_hooks_extract_identifiers_and_allow_the_exact_stop_limit ... ok
test child_hooks_reject_invalid_identifiers_engines_and_event_specific_input_sizes ... ok
test bad_hook_material_is_silent_without_connecting_or_switching_authentication ... ok
test one_deadline_spans_slow_stdin_and_a_peer_that_keeps_its_reply_open ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.01s

     Running tests/cli.rs (target/release/build/sodactl/d02ed8b5426a2712/out/cli-d02ed8b5426a2712)

running 4 tests
test bad_frame_is_explicit_and_old_command_is_not_an_alias ... ok
test hex_and_file_inspect_current_frames ... ok
test invalid_hex_usage_and_io_have_distinct_errors ... ok
test bounded_file_input_accepts_limit_and_rejects_one_more ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

     Running tests/lines.rs (target/release/build/sodactl/f1eba4410c260f7c/out/lines-f1eba4410c260f7c)

running 3 tests
test hex_reports_utf8_errors_and_unfinished_tail ... ok
test file_reports_native_lines ... ok
test parser_and_input_limits_are_shared ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s

     Running tests/plugin.rs (target/release/build/sodactl/5442051d5be33bc5/out/plugin-5442051d5be33bc5)

running 6 tests
test real_local_pack_inspect_json_is_inert_and_needs_no_server_credentials ... ok
test existing_output_and_nonliteral_leaf_are_explicit_errors_without_overwrite ... ok
test tamper_symlink_and_unknown_json_are_fixed_diagnostics ... ok
test invalid_flags_and_unavailable_commands_never_start_file_work ... ok
test actual_deadline_returns_124_after_cleanup_without_publishing ... ok
test actual_sigint_and_sigterm_return_machine_readable_effect_and_reap ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

     Running tests/plugin_managed.rs (target/release/build/sodactl/52e05e464da1dd3a/out/plugin_managed-52e05e464da1dd3a)

running 11 tests
test input_conflicts_and_invalid_current_config_preserve_data_and_report_no_artifact ... ok
test lost_stdout_still_reports_published_registration_and_retained_artifact_on_stderr ... ok
test management_output_failure_preserves_the_actual_disabled_registration_effect ... ok
test scopes_are_explicit_and_invalid_flags_or_readonly_listing_do_not_initialize ... ok
test real_management_signals_and_deadline_settle_before_releasing_a_held_registration_lease ... ok
test update_keeps_old_files_and_list_distinguishes_header_missing_from_unverified_payload ... ok
test cli_disable_and_remove_broken_packages_keep_user_data_and_current_error_effects ... ok
test actual_native_and_node_install_in_both_scopes_is_disabled_inert_and_listed_unverified ... ok
test cli_management_rejects_invalid_ids_scopes_and_manual_entries_without_initialization ... ok
test actual_cli_management_changes_both_scopes_and_removes_only_the_current_registration ... ok
test real_signals_during_accepted_install_and_deadline_preserve_placement_information ... ok

test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.36s

     Running tests/plugin_operations.rs (target/release/build/sodactl/b1887ab29d2c14e0/out/plugin_operations-b1887ab29d2c14e0)

running 12 tests
test actual_cli_call_sends_one_native_intent_with_generated_id_and_no_screen ... ok
test malformed_input_and_noncanonical_session_do_not_contact_the_network ... ok
test ambiguity_hints_use_read_only_current_state_and_never_retarget_or_resubmit ... ok
test actual_cli_list_and_known_read_preserve_opaque_u64_json_strings ... ok
test lost_reply_retains_generated_uuid_and_explicit_known_read_never_resends_mutation ... ok
test semantic_cli_ignores_proxy_and_does_not_follow_redirects ... ok
test response_header_status_duplicates_and_declared_or_streamed_caps_close_without_waiting ... ok
test strict_list_rejects_mismatched_target_key_unknown_schema_shape_and_duplicate_operation ... ok
test known_read_failure_never_claims_the_referenced_operation_was_not_executed ... ok
test post_attempt_http_failure_keeps_id_unknown_effect_and_never_echoes_author_or_headers ... ok
test strict_record_rejects_wrong_id_domain_extra_fields_effects_and_malformed_raw_results ... ok
test timeout_keeps_call_id_without_retry_or_claiming_the_operation_was_cancelled ... ok

test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 10.02s

     Running tests/server_client.rs (target/release/build/sodactl/825834c0a3c5363c/out/server_client-825834c0a3c5363c)

running 5 tests
test login_does_not_follow_redirects_to_another_listener ... ok
test tls_ca_options_are_explicit_bounded_and_cannot_disable_verification ... ok
test noncanonical_environment_and_set_cookie_secrets_are_rejected ... ok
test oversized_declared_or_streamed_responses_are_closed_before_waiting_for_the_body_end ... ok
test endpoint_and_environment_validation_never_echo_credentials ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s


```

## T2初回実経路：fixture PJが保護対象内のため不成立

[evidence/t2-actual-cli-v1.json](evidence/t2-actual-cli-v1.json)、終了1、0.539秒。

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/cli-files-git-smoke.py", line 79, in <module>
    scope=call(['file','scope','--workspace',ws]);assert scope['scope']['workspace_id']==ws and scope['scope']['project_dir']==str(project)
          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/cli-files-git-smoke.py", line 60, in call
    assert p.returncode==expected, f'CLI {sequence} exit={p.returncode}, expected {expected}'
           ^^^^^^^^^^^^^^^^^^^^^^
AssertionError: CLI 3 exit=1, expected 0

```

## T2実経路v2：user namespaceのloader所有者でGit拒否

[evidence/t2-actual-cli-v2.json](evidence/t2-actual-cli-v2.json)、終了1、0.525秒。

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/cli-files-git-smoke-v2.py", line 92, in <module>
    value=call(['git',*args,'--workspace',ws]);assert value['workspace_id']==ws and value['version']==1
          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/cli-files-git-smoke-v2.py", line 60, in call
    assert p.returncode==expected, f'CLI {sequence} exit={p.returncode}, expected {expected}'
           ^^^^^^^^^^^^^^^^^^^^^^
AssertionError: CLI 9 exit=1, expected 0

```

## T2通常CLI files/Git22コマンド

[evidence/t2-actual-cli-v3.json](evidence/t2-actual-cli-v3.json)、終了0、1.0秒。

```text
normal CLI files/Git smoke passed 22 commands

```

## T2文書ID照合の実負対照

[evidence/t2-nc-document-v1.json](evidence/t2-nc-document-v1.json)、終了101、38.527秒。

```text
warning: unused import: `STANDARD`
 --> third_party/alacritty_terminal/src/term/kitty_graphics.rs:5:69
  |
5 |     engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
  |                                                                     ^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `alacritty_terminal` (lib) generated 1 warning (run `cargo fix --lib -p alacritty_terminal` to apply 1 suggestion)
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
    Finished `release` profile [optimized] target(s) in 38.45s
     Running unittests src/main.rs (target/release/build/sodactl/8bb89204d8914d18/out/sodactl-8bb89204d8914d18)

running 1 test
test workspace::files::tests::save_receipt_is_bound_and_classified ... FAILED

failures:

---- workspace::files::tests::save_receipt_is_bound_and_classified stdout ----

thread 'workspace::files::tests::save_receipt_is_bound_and_classified' (2785588) panicked at crates/sodactl/src/workspace/files.rs:359:9:
assertion failed: receipt(f::Id::parse("22222222-2222-4222-8222-222222222222").unwrap(),
        &pending, None, true).is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    workspace::files::tests::save_receipt_is_bound_and_classified

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 91 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodactl --bin sodactl`

```

## T2同じ保存済み正例の再通過

[evidence/t2-nc-document-v1-same-positive.json](evidence/t2-nc-document-v1-same-positive.json)、終了0、0.003秒。

```text

running 1 test
test workspace::files::tests::save_receipt_is_bound_and_classified ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 91 filtered out; finished in 0.00s


```

## T2 scoped fmt check

[evidence/t2-fmt-check-v1.json](evidence/t2-fmt-check-v1.json)、終了0、0.347秒。

```text

```
