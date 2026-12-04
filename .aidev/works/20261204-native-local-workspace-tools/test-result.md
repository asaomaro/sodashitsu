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

## T3途中の型境界確認 v1（完成・受入ではない）

全作者STOP後に対象TUI/serverをfmt。source1877files、SHA b9603ce83c74c028997213c4af7b4777449e6dfd5a63aa7f5c241d9bb3c41746、前後一致。release locked TUI lib --no-run、17.681秒/exit101。reconnect closureのawait不足1箇所から3型エラーが派生。テストは実行せず、合格件数へ加算しない。親作者へ修正と未結線経路の継続を依頼した。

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
   Compiling sodashitsu-management-client v0.1.0 (/workspaces/sodashiitsu-rust/crates/management-client)
   Compiling sodashitsu-tui v0.1.0 (/workspaces/sodashiitsu-rust/crates/tui)
error[E0308]: mismatched types
   --> crates/tui/src/view/tab/local_workspace.rs:693:57
    |
693 |                         super::retry_transport(async || endpoint.connect_tab(tab, session)),
    |                                                         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ expected `Result<_, connection::Error>`, found future
    |
    = note: expected `async` closure body `{async closure body@crates/tui/src/view/tab/local_workspace.rs:693:57: 693:91}` (`Result<_, connection::Error>`)
               found `async` closure body `{async closure body@crates/tui/src/view/tab/local_workspace.rs:693:57: 693:91}` (opaque type at <crates/tui/src/connection/tab.rs:556:10>)
    = note: no two async blocks, even if identical, have the same type
    = help: consider pinning your async block and casting it to a trait object

warning: method call on a diverging inference variable
   --> crates/tui/src/view/tab/local_workspace.rs:705:55
    |
705 |         let same = original.is_some_and(|target| next.targets().any(|current| current == target));
    |                                                       ^^^^^^^
    |
    = help: consider providing a type annotation
    = warning: this was previously accepted by the compiler but is being phased out; it will become a hard error in a future release!
    = note: for more information, see issue #156047 <https://github.com/rust-lang/rust/issues/156047>
    = note: `#[warn(method_call_on_diverging_infer_var)]` (part of `#[warn(future_incompatible)]`) on by default

error[E0599]: no method named `targets` found for type `!` in the current scope
   --> crates/tui/src/view/tab/local_workspace.rs:705:55
    |
705 |         let same = original.is_some_and(|target| next.targets().any(|current| current == target));
    |                                                       ^^^^^^^ method not found in `!`

error[E0609]: no field `initial_focus` on type `!`
   --> crates/tui/src/view/tab/local_workspace.rs:707:18
    |
707 |             next.initial_focus = original.unwrap().pane_id;
    |                  ^^^^^^^^^^^^^ unknown field

warning: unreachable expression
   --> crates/tui/src/view/tab/local_workspace.rs:709:32
    |
709 |         self.display_tab(next, false, !same).await
    |                          ----  ^^^^^ unreachable expression
    |                          |
    |                          any code following this expression is unreachable
    |
    = note: `#[warn(unreachable_code)]` (part of `#[warn(unused)]`) on by default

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

Some errors have detailed explanations: E0308, E0599, E0609.
For more information about an error, try `rustc --explain E0308`.
warning: `sodashitsu-tui` (lib test) generated 4 warnings
error: could not compile `sodashitsu-tui` (lib test) due to 3 previous errors; 5 warnings emitted

```

## T3 release TUI単体 v2

全作者STOP、fmt後freeze1877files、SHA6f491eec37ae563fd69ffa7e2aff260e1c875bd6cb77544256c646a0cf813e2c、前後一致。385件PASS/失敗0、70.723秒。T3独立taskcheck R1指摘0。通常実TTY/負対照/正式pairは未検証のためtask3は未チェックを維持する。正例libtest43fa5a96aa322983fa06b09a6363768cb6af5abab9ac8daf0aeab58efc55bd9f/0755を先に保存済み。

```text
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

warning: type `editor::Editor` is more private than the item `view::tab::local_workspace::Draft::editor`
  --> crates/tui/src/view/tab/local_workspace.rs:30:5
   |
30 |     pub editor: Editor,
   |     ^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::Draft::editor` is reachable at visibility `pub(in crate::view::tab)`
   |
note: but type `editor::Editor` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
  --> crates/tui/src/view/tab/local_workspace/editor.rs:28:1
   |
28 | pub(super) struct Editor {
   | ^^^^^^^^^^^^^^^^^^^^^^^^
   = note: `#[warn(private_interfaces)]` on by default

warning: type `project::ProjectRecord` is more private than the item `view::tab::local_workspace::WorkspacePersistent::config`
   --> crates/tui/src/view/tab/local_workspace.rs:127:5
    |
127 |     pub config: Option<project::ProjectRecord>,
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::WorkspacePersistent::config` is reachable at visibility `pub(in crate::view::tab)`
    |
note: but type `project::ProjectRecord` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
   --> crates/tui/src/view/tab/local_workspace/project.rs:48:1
    |
 48 | pub(super) struct ProjectRecord {
    | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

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

warning: methods `project` and `path` are never used
   --> crates/tui/src/view/tab/local_workspace/ui.rs:120:12
    |
 90 | impl Ui {
    | ------- methods in this implementation
...
120 |     pub fn project(&self) -> Option<&str> {
    |            ^^^^^^^
...
123 |     pub fn path(&self) -> &f::RelativePath {
    |            ^^^^

warning: `sodashitsu-tui` (lib test) generated 15 warnings
    Finished `release` profile [optimized] target(s) in 1m 08s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/597e747ed394b600/out/sodashitsu_tui-597e747ed394b600)

running 385 tests
test clipboard::tests::builds_the_wayland_commands_from_fixed_arguments ... ok
test clipboard::tests::chooses_the_supported_mime_in_preference_order ... ok
test clipboard::tests::requires_one_named_seat_from_the_compositor ... ok
test clipboard::tests::selects_the_declared_local_session_and_excludes_ssh_and_wsl ... ok
test connection::dropped_file::tests::body_reports_premature_source_close_and_requires_credit ... ok
test connection::dropped_file::tests::commit_receipt_loss_and_auth_change_keep_save_uncertain ... ok
test connection::clipboard::tests::accepts_only_a_bounded_absolute_image_path_in_the_uploaded_format ... ok
test connection::dropped_file::tests::lane_bounds_inflight_chunks_and_cancel ... ok
test connection::dropped_file::tests::retired_ids_are_consumed_without_reopening_lane_and_offsets_are_exact ... ok
test connection::dropped_file::tests::saved_path_requires_current_managed_directory_and_safe_name ... ok
test connection::git::tests::run_identity_and_unavailable_errors_fail_closed ... ok
test connection::git::tests::scoped_errors_distinguish_confirmed_loss_from_unavailable ... ok
test connection::git::tests::post_rejects_invalid_content_type_and_declared_oversize ... ok
test connection::git::tests::four_public_git_reads_send_scoped_correlated_bodies ... ok
test connection::git::tests::scoped_status_checks_run_and_pane_identity ... ok
test connection::git::tests::scoped_post_preserves_error_codes_and_bounds_streamed_body ... ok
test connection::local_workspace::tests::config_mismatched_operation_id_is_not_sent ... ok
test connection::git::tests::scoped_git_routes_pin_physical_connection_and_keep_body ... ok
test connection::git::tests::status_404_is_not_a_stopped_pane_and_cancel_drops_the_socket ... ok
test connection::local_workspace::tests::only_known_status_and_code_pairs_are_rejections ... ok
test connection::machine::tests::catalog_rejects_duplicate_rows_and_noncanonical_ids ... ok
test connection::git::tests::envelopes_and_payloads_are_correlated_and_bounded ... ok
test connection::local_workspace::tests::numeric_loopback_uses_cookie_and_rejects_wrong_read_path_and_hash ... ok
test connection::pane_arrangement::tests::rejects_wrong_status_operation_and_unsorted_runs ... ok
test connection::pane_management::tests::strict_status_shape_operation_and_timeout_classification ... ok
test connection::machine::tests::only_enabled_online_rows_produce_expected_physical_binding ... ok
test connection::pane_transfer::tests::malformed_and_wrong_operation_are_unknown ... ok
test connection::pane_transfer::tests::begun_rejects_duplicate_workspaces_and_long_labels ... ok
test connection::schedules::tests::only_a_valid_current_error_is_an_explicit_rejection ... ok
test connection::schedules::tests::revisions_reject_stale_snapshots_but_new_connections_start_fresh ... ok
test connection::pane_transfer::tests::prepared_binds_owner_destination_reserved_and_selected_run ... ok
test connection::machine::tests::owned_http_body_limit_and_cancel_drop_the_unix_stream ... ok
test connection::local_workspace::tests::saved_receipt_must_match_document_and_sent_text ... ok
test connection::machine::tests::scope_rejects_each_changed_identity_and_invalid_capabilities ... ok
test connection::pane_arrangement::tests::begin_checks_owner_and_stopped_selection_with_other_live_run ... ok
test connection::local_workspace::tests::response_headers_must_be_single_json_and_bounded ... ok
test connection::tab::inbox::sort_tests::occurred_time_descending_then_uuid_and_unknown_last ... ok
test connection::pane_arrangement::tests::prepare_checks_runs_no_change_and_replace_hidden_live ... ok
test connection::tab::inbox::tests::closing_pending_then_reopening_ignores_both_old_replies_and_old_events ... ok
test connection::tab::inbox::tests::malformed_initial_and_active_events_are_not_empty_success ... ok
test connection::tab::graph::tests::timed_out_form_request_still_drains_its_late_reply ... ok
test connection::tab::questions::tests::invalid_input_retains_current_question_and_unknown_outcome_clears_it ... ok
test connection::pane_management::tests::real_pane_http_preserves_grant_and_nullable_and_bounds_response ... ok
test connection::tab::tests::an_exact_terminal_is_located_in_its_workspace_even_when_not_active ... ok
test connection::tab::questions::tests::replies_with_presentation_and_repeated_list_ids_are_rejected ... ok
test connection::pane_management::tests::before_requires_the_original_layout_selection_and_runs ... ok
test connection::tab::tests::input_and_control_replies_do_not_consume_one_another ... ok
test connection::tab::tests::input_requires_the_acknowledged_target_and_run ... ok
test connection::pane_arrangement::tests::http_accepts_large_valid_reply_and_rejects_above_128k ... ok
test connection::tab::graph::tests::watch_coalesces_and_discards_a_read_older_than_the_notification ... ok
test connection::tab::tests::label_metadata_does_not_change_selection_proof ... ok
test connection::tab::tests::one_packet_header_borrows_event_and_identity_without_choosing_a_frame_target_early ... ok
test connection::tab::tests::arrangement_candidate_can_verify_before_paint_without_replacing_expected_run ... ok
test clipboard::tests::reaps_a_real_helper_before_returning_from_cancel ... ok
test connection::tab::inbox::tests::unsubscribe_ack_requires_exact_matching_watch_and_a_success_result ... ok
test connection::tab::questions::tests::changes_during_a_read_refresh_the_list_before_presenting ... ok
test connection::tab::questions::tests::current_id_and_origin_are_required_and_response_is_sent_once ... ok
test connection::tab::graph::tests::late_older_attempt_or_phase_cannot_replace_confirmed_receipt ... ok
test connection::tab::tests::pane_candidate_does_not_replace_original_run_proof ... ok
test connection::tab::tests::tab_selection_uses_the_current_workspaces_order_and_wraps ... ok
test connection::tab::tests::retired_file_reply_does_not_steal_input_or_frames_on_real_socket ... ok
test connection::tab::tests::restore_empty_and_changed_run_require_explicit_selection ... ok
test connection::tab::waiting::decisions::tests::an_early_snapshot_after_timeout_cannot_release_the_write ... ok
test connection::tab::waiting::decisions::tests::an_explicit_failure_waits_for_a_read_and_a_replacement_can_stay_blocked ... ok
test connection::tab::waiting::decisions::tests::receipt_and_publication_must_both_arrive_in_either_order ... ok
test connection::tab::waiting::tests::labels_cover_all_workspaces_and_track_membership_changes ... ok
test connection::tab::tests::unrelated_tabs_do_not_rebind_the_selected_geometry ... ok
test connection::tab_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::tab::tests::workspace_choices_use_the_rendered_order_and_keep_the_shown_identity ... ok
test connection::tests::input_reply_requires_the_exact_request_and_accepted_bytes ... ok
test connection::tab::waiting::tests::waiting_subscribes_once_and_ignores_another_watch_and_older_snapshots ... ok
test connection::tab_management::tests::response_requires_status_and_operation_to_match ... ok
test connection::workspace_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::workspace_management::tests::strict_context_and_result_classification ... ok
test file_source::tests::invalid_start_does_not_occupy_source_slot ... ok
test connection::tests::endpoint_accepts_only_a_numeric_loopback_origin_with_a_port ... ok
test connection::tests::response_requires_the_current_request_and_does_not_print_peer_messages ... ok
test graphics::tests::kitty_chunks_are_bounded_and_place_below_text ... ok
test graphics::tests::sixel_respects_pixel_bounds_and_transparency ... ok
test input::extended::tests::workspace_search_controls_match_plain_and_csi_u_keys ... ok
test input::scrollback::tests::encodes_only_supported_tracking_and_coordinate_ranges ... ok
test input::scrollback::tests::sgr_is_bounded_and_retains_epoch ... ok
test graphics::tests::png_decode_rejects_trailing_bytes_and_preserves_alpha ... ok
test input::tests::a_local_prefix_has_a_deadline_even_without_another_key ... ok
test graphics::tests::sixel_work_limit_applies_across_images ... ok
test input::tests::a_split_paste_opener_or_utf8_key_is_unfinished_input ... ok
test file_source::tests::source_pins_inode_and_checks_empty_and_last_block ... ok
test input::tests::an_unconfirmed_control_probe_releases_new_typing_and_keeps_local_quit ... ok
test file_source::tests::framed_protocol_handles_short_reads_and_limits ... ok
test input::tests::another_typing_fragment_cannot_extend_the_ambiguous_control_deadline ... ok
test input::tests::committed_text_control_keys_and_utf8_survive_split_reads ... ok
test input::tests::all_lowercase_bracket_text_survives_a_stale_escape_probe ... ok
test file_source::tests::source_recheck_rejects_change_and_non_regular ... ok
test input::tests::an_incomplete_csi_from_before_activation_keeps_later_plain_text ... ok
test input::tests::encoding_uses_the_committed_pane_modes_and_a_single_paste_request ... ok
test graphics::tests::charges_are_shared_and_released_with_last_owner ... ok
test input::tests::an_ambiguous_escape_probe_does_not_consume_new_bracket_text ... ok
test input::tests::extended_characters_use_ordinary_terminal_bytes_at_every_split ... ok
test input::tests::an_oversized_unconfirmed_string_releases_the_ordinary_bytes ... ok
test input::tests::extended_local_chords_use_the_original_modifiers_and_input_boundary ... ok
test input::tests::fragmented_terminal_string_replies_are_consumed_through_the_terminator ... ok
test input::tests::each_partial_paste_start_remains_blocked_at_activation_even_after_timeout ... ok
test input::tests::incomplete_keys_and_paste_from_before_the_first_paint_are_not_replayed ... ok
test input::tests::even_the_two_byte_csi_introducer_can_hold_a_late_reply ... ok
test input::tests::extended_characters_started_before_activation_are_discarded_as_units ... ok
test input::tests::cycles_only_for_active_prefix_keys_and_discards_a_started_old_paste ... ok
test input::tests::malformed_paste_has_no_transferable_body ... ok
test input::tests::only_live_unwrapped_control_v_is_a_clipboard_request ... ok
test input::tests::ordinary_cursor_and_status_reports_are_not_keys ... ok
test graphics::tests::ancillary_and_indexed_transparency_are_decoded_without_metadata ... ok
test input::tests::delayed_reports_never_turn_into_pane_keys ... ok
test input::tests::graph_window_extended_commands_are_not_folded_into_terminal_keys ... ok
test input::tests::delayed_paste_keeps_the_original_eligibility_and_its_body_boundary ... ok
test input::tests::oversized_paste_discards_the_entire_body_and_recovers_once ... ok
test input::tests::paste_is_literal_even_across_a_split_end_marker ... ok
test input::tests::tab_management_overlay_escape_and_paste_remain_distinct ... ok
test input::tests::extended_characters_drop_invalid_formats_and_do_not_copy_response_bytes ... ok
test input::tests::timing_out_an_activation_probe_preserves_a_split_utf8_character ... ok
test input::tests::real_string_reports_can_still_complete_after_activation_in_separate_reads ... ok
test input::tests::waits_for_escape_and_sequences_then_routes_only_keys ... ok
test input::tests::split_malformed_extended_input_is_discarded_before_the_next_key ... ok
test interactive::tests::a_painted_stopped_tab_enables_only_local_navigation ... ok
test input::tests::split_sgr_uses_the_epoch_at_its_first_escape ... ok
test interactive::tests::an_unfinished_outer_paste_is_not_an_idle_input ... ok
test interactive::tests::fills_the_byte_limit_without_truncating_or_merging_pastes ... ok
test interactive::tests::fixed_pane_chord_notifies_and_preserves_same_read_input ... ok
test input::tests::overlong_terminal_replies_discard_their_tails_without_buffering ... ok
test input::tests::string_reports_keep_every_split_across_activation ... ok
test interactive::tests::focus_direction_requires_a_running_workspace_view_and_unmodified_keys ... ok
test interactive::tests::batch_keeps_first_boundary_candidates_in_order ... ok
test interactive::tests::arrangement_chord_and_replace_confirmation_require_distinct_reads ... ok
test interactive::tests::fork_modal_consumes_only_a_fresh_confirm_or_cancel_and_never_pastes ... ok
test interactive::tests::git_overlay_quarantines_paste_mouse_and_preexisting_input ... ok
test interactive::tests::batch_preserves_key_mouse_and_release_order_and_old_mouse_bytes ... ok
test connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit ... ok
test file_source::tests::host_poll_reply_retains_partial_header_and_body_across_cancellation ... ok
test interactive::tests::clipboard_reserves_its_position_and_releases_unused_capacity ... ok
test interactive::tests::file_ack_and_rejection_release_reservation_unknown_discards_old_queue ... ok
test connection::schedules::tests::timestamps_preserve_original_and_resolve_offsets_and_dst ... ok
test interactive::tests::file_chord_preserves_prior_read_and_reservation_orders_later_input ... ok
test input::tests::stale_escape_leaves_unrecognized_string_introducers_as_typing ... ok
test interactive::tests::graph_overlay_quarantines_existing_input_and_routes_paste_locally ... ok
test interactive::tests::cancelling_reserved_file_preserves_only_queued_normal_input ... ok
test interactive::tests::graph_window_keeps_split_paste_and_close_in_the_window_batch ... ok
test interactive::tests::machine_open_quarantines_partial_paste_and_utf8_across_reads ... ok
test interactive::tests::graph_extended_printable_keys_are_local_form_input ... ok
test interactive::tests::machine_picker_and_disconnected_keep_cancel_open_and_quit_local ... ok
test interactive::tests::history_overlay_routes_keys_and_never_pastes_into_pane ... ok
test interactive::tests::machine_reopen_rejects_backlog_and_keeps_fresh_disconnected_controls ... ok
test interactive::tests::machine_reopen_requires_both_chord_bytes_to_be_eligible ... ok
test interactive::tests::mouse_budget_counts_in_flight_and_only_coalesces_adjacent_matching_moves ... ok
test interactive::tests::local_workspace_open_and_modal_keys_are_isolated ... ok
test interactive::tests::only_a_painted_workspace_tab_accepts_the_zoom_chord ... ok
test interactive::tests::question_form_batches_keys_and_pastes_and_drops_pre_paint_bytes ... ok
test interactive::tests::machine_open_discards_the_whole_read_and_partial_paste ... ok
test interactive::tests::question_form_extended_text_and_edit_keys_are_delivered_without_alt_or_meta ... ok
test interactive::tests::question_form_redraw_preserves_edits_and_marks_old_decisions ... ok
test interactive::tests::question_form_stale_escape_and_split_extended_key_stay_stale ... ok
test interactive::tests::graph_extended_entry_and_tag_keys_preserve_modifiers ... ok
test interactive::tests::only_enabled_ready_input_routes_unmodified_tab_navigation_keys ... ok
test interactive::tests::opening_gate_discards_keys_but_keeps_quit_and_cancel ... ok
test interactive::tests::pane_chord_and_confirmation_batches_are_distinct ... ok
test interactive::tests::queues_at_most_one_active_request_and_bounds_pending_jobs ... ok
test interactive::tests::schedule_overlay_keeps_keys_and_multiline_paste_out_of_pane ... ok
test interactive::tests::question_keys_use_the_painted_overlay_and_reject_modified_enter ... ok
test interactive::tests::question_form_long_utf8_paste_across_reads_is_bounded ... ok
test interactive::tests::ownership_switch_clears_opening_gate_and_new_input_works ... ok
test interactive::tests::selection_pause_preserves_working_capacity_and_discards_queued_input ... ok
test interactive::tests::splits_require_a_painted_workspace_tab_and_unmodified_direction_keys ... ok
test interactive::tests::tab_management_chords_reach_fixed_and_stopped_tabs ... ok
test interactive::tests::tab_management_overlays_consume_keys_pastes_and_cancel ... ok
test interactive::tests::waiting_list_uses_the_existing_hotkey_and_a_separate_input_boundary ... ok
test projection::tests::compact_row_keys_preserve_the_exact_spelling_and_support_other_text_keys ... ok
test interactive::tests::workspace_picker_consumes_only_local_keys_after_it_is_displayed ... ok
test projection::tests::an_already_classified_frame_still_checks_its_tag_and_complete_transaction ... ok
test navigation::tests::directional_neighbours_use_the_closest_matching_split_and_first_running_leaf ... ok
test navigation::tests::uses_the_split_order_and_skips_apps_in_the_current_tab ... ok
test connection::tab::graph::tests::obsolete_large_read_results_are_evicted_before_mutation_results ... ok
test interactive::tests::local_workspace_split_paste_and_extended_keys_are_local_and_bounded ... ok
test projection::tests::decodes_the_event_independently_of_order_without_relaxing_the_object_format ... ok
test interactive::tests::worktree_branch_editor_preserves_key_order_and_consumes_bracketed_paste ... ok
test projection::tests::copy_distinguishes_padding_real_space_and_combining_glyphs ... ok
test projection::tests::browse_geometry_uses_same_rows_for_hits_and_graphics ... ok
test projection::tests::commits_current_producer_rows_and_reuses_only_referenced_delta_rows ... ok
test projection::tests::native_trailing_tab_is_trimmed_for_copy_search_and_line_end ... ok
test projection::tests::preserves_combining_marks_on_a_producer_tab_and_rejects_extra_base_glyphs ... ok
test projection::tests::rejects_wrong_run_incomplete_and_unsafe_rows_before_publishing ... ok
test projection::tests::invalid_or_missing_graphics_does_not_discard_text_commit ... ok
test projection::tests::scrollback_selection_copy_wrap_unicode_search_and_stale_keys ... ok
test projection::tests::graphics_plan_requires_complete_visible_cells_and_preserves_wide_text ... ok
test projection::tests::current_row_metadata_is_required_and_consistent ... ok
test projection::tests::search_wraps_back_to_a_single_match ... ok
test projection::tests::search_repeats_in_both_directions_and_wraps ... ok
test projection::tests::missing_graphics_clears_previously_drawable_image ... ok
test projection::tests::native_commit_ignores_optional_graphics_and_paints_text ... ok
test projection::tests::metadata_exhaustion_keeps_text_and_later_graphics_recover ... ok
test projection::tests::invalid_reused_width_and_repeated_keys_leave_the_previous_snapshot_available ... ok
test projection::tests::graphics_plan_uses_active_buffer_and_excludes_history ... ok
test projection::tests::tab_cursor_maps_into_the_visible_region_and_respects_hidden_or_clipped_cells ... ok
test tab_layout::tests::splits_nested_axes_with_the_existing_rounding_and_keeps_one_global_header ... ok
test projection::tests::tab_pane_paints_only_its_assigned_cells_and_clips_a_wide_edge ... ok
test tab_layout::tests::zoom_uses_the_entire_grid_and_tiny_regions_never_underflow ... ok
test tty::tests::an_incomplete_cursor_reply_does_not_consume_the_quit_prefix ... ok
test tty::tests::capability_evidence_is_bounded_and_exact ... ok
test projection::tests::selection_rejects_changed_intermediate_row_and_clamps_top_after_resize ... ok
test tty::tests::aborted_frame_ledger_retains_only_targeted_cleanup ... ok
test tty::tests::image_candidates_require_explicit_sixel_and_no_multiplexer ... ok
test tty::tests::kitty_probe_is_a_decodable_png ... ok
test projection::tests::unchanged_graphics_reuses_current_asset_and_bad_png_keeps_only_marker ... ok
test projection::tests::uses_the_active_buffer_and_keeps_the_cursor_in_a_short_viewport ... ok
test tty::tests::mode_queries_ignore_partial_and_unrelated_input ... ok
test projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe ... ok
test tty::tests::mouse_replies_keep_unsupported_and_permanent_states_distinct ... ok
test tty::tests::mouse_permanent_conflict_never_changes_the_terminal ... ok
test tty::tests::mouse_lease_restores_exclusive_tracking_and_encoding ... ok
test projection::tests::graphics_browse_horizontal_clip_uses_source_and_destination_columns ... ok
test tty::tests::mouse_mismatched_verification_rolls_back_and_checks_previous_modes ... ok
test tty::tests::pane_image_candidates_respect_other_panes_ownership ... ok
test tty::tests::resize_reports_inside_a_paste_started_before_capability_are_ignored ... ok
test tty::tests::resize_discards_stale_replies_even_if_grid_returns_and_timeout_is_final ... ok
test view::tab::agent_fork::notice::tests::notice_result_and_reason_precede_the_long_checkout_path ... ok
test tty::tests::contradictory_mouse_replies_fall_back_or_roll_back ... ok
test view::tab::agent_fork::branch::tests::branch_editing_preserves_unicode_boundaries_and_rejects_invalid_pastes ... ok
test view::tab::agent_fork::tests::exiting_retires_the_notice_before_waiting_for_the_clipboard ... ok
test tty::tests::osc_copy_survives_caller_cancellation_before_restore ... ok
test view::tab::agent_fork::tests::leaving_before_a_fork_result_is_drawn_preserves_the_receipt ... ok
test view::tab::agent_fork::worktree::tests::path_on_exit_is_escaped_and_branch_view_does_not_split_a_character ... ok
test view::tab::file_transfer::tests::confirmation_is_one_fresh_unmodified_key ... ok
test view::tab::file_transfer::tests::sent_prefix_alone_gets_ack_or_unknown ... ok
test view::tab::file_transfer::tests::target_identity_allows_new_buffer_but_not_new_run_or_socket ... ok
test view::tab::git::tests::changing_mode_or_back_invalidates_all_older_reads ... ok
test view::tab::file_transfer::tests::editor_add_delete_and_inspect_boundaries ... ok
test view::tab::git::tests::diff_scroll_and_control_characters_are_safe ... ok
test view::tab::file_transfer::tests::remote_hold_is_remaining_time_and_never_zero_or_late ... ok
test view::tab::git::tests::distinct_same_path_rows_and_navigation_are_preserved ... ok
test view::tab::git::tests::enter_then_escape_in_one_batch_clears_unsent_read ... ok
test view::tab::git::tests::history_pan_and_selection_survive_a_diff_round_trip ... ok
test view::tab::file_transfer::tests::paste_keeps_complete_ordered_paths_and_quotes ... ok
test view::tab::git::tests::repository_disappearance_clears_all_cached_content ... ok
test view::tab::git::tests::local_project_invalidation_keeps_diff_back_then_close_and_notice ... ok
test view::tab::git::tests::switching_diff_never_displays_previous_patch_while_loading ... ok
test view::tab::git::tests::remote_refresh_keeps_the_same_diff_on_ordinary_failure_and_invalidates_on_owner_loss ... ok
test view::tab::git::tests::remote_git_heading_identifies_the_selected_machine ... ok
test view::tab::graph::connection_render_tests::both_link_and_fork_connect_to_the_correct_side_after_nodes_are_drawn ... ok
test view::tab::graph::forms::tests::add_requires_separate_review_and_freezes_payload ... ok
test view::tab::graph::connection_render_tests::vertically_separated_nodes_keep_both_routes_visible_in_final_cells ... ok
test view::tab::graph::forms::tests::app_only_tabs_remain_targets_but_apps_never_become_endpoint_choices ... ok
test view::tab::graph::forms::tests::conflict_reads_again_and_preserves_draft_without_resending ... ok
test connection::git::tests::unsupported_remote_starts_no_git_or_status_or_project_connection ... ok
test view::tab::graph::connection_render_tests::visible_node_text_keeps_child_counts_and_distinguishes_apps ... ok
test view::tab::graph::forms::tests::late_update_reply_does_not_fence_current_form_input ... ok
test view::tab::graph::forms::tests::escape_during_add_closes_without_losing_payload_or_late_receipt ... ok
test view::tab::graph::forms::tests::review_transition_fences_the_tail_of_a_single_batch ... ok
test view::tab::graph::forms::tests::stale_graph_cannot_confirm_mutation ... ok
test view::tab::graph::forms::tests::text_cursor_edits_unicode_without_executing_pasted_enter ... ok
test view::tab::graph::layout::tests::node_and_background_drags_survive_own_redraw_and_never_click_after_motion ... ok
test view::tab::graph::forms::tests::unknown_never_continues_and_partial_requires_explicit_action ... ok
test view::tab::graph::layout::tests::resize_invalidates_gesture_and_extreme_segments_are_clipped ... ok
test view::tab::graph::tests::ids_names_keyboard_and_narrow_screen_are_visible_without_control_injection ... ok
test view::tab::graph::window::tests::queued_mouse_requires_a_sent_press_and_current_generation ... ok
test view::tab::graph::forms::tests::paste_only_edits_text_and_narrow_output_filters_controls ... ok
test view::tab::graph::layout::tests::labels_strip_terminal_and_direction_controls_and_clip_wide_characters ... ok
test view::tab::history::tests::changed_project_cannot_be_restored_by_changing_it_back ... ok
test view::tab::history::tests::child_focus_then_explicit_return_to_original_is_not_overwritten ... ok
test view::tab::graph::window::tests::mouse_coordinates_are_limited_to_the_window_and_exclude_history ... ok
test view::tab::history::tests::display_treats_session_fields_as_text ... ok
test view::tab::history::tests::focus_change_then_return_invalidates_the_original_selection ... ok
test view::tab::inbox::tests::details_extend_collisions_ignore_duplicates_and_obey_width ... ok
test view::tab::inbox::tests::identity_reconciliation_retains_selection_across_reordering ... ok
test view::tab::inbox::tests::missing_and_future_occurrence_are_unknown ... ok
test view::tab::history::tests::narrow_view_keeps_selected_title_path_tail_and_utc_time ... ok
test view::tab::inbox::tests::moved_or_replaced_row_clears_selection_without_auto_selecting_another ... ok
test view::tab::local_workspace::editor::tests::edits_cannot_leave_cursor_inside_new_crlf ... ok
test view::tab::history::tests::path_pages_distinguish_equal_tails_and_return_to_tail ... ok
test view::tab::history::tests::selection_is_cleared_after_connection_failure ... ok
test view::tab::local_workspace::editor::tests::paste_is_atomic_and_preserves_bytes ... ok
test view::tab::inbox::tests::strips_terminal_controls_and_bidi_but_keeps_unicode ... ok
test view::tab::local_workspace::editor::tests::preserves_mixed_line_endings_and_moves_crlf_atomically ... ok
test view::tab::local_workspace::editor::tests::vertical_motion_retains_display_column_across_short_lines ... ok
test view::tab::local_workspace::files::tests::definitely_not_sent_allows_same_draft_but_unknown_does_not ... ok
test view::tab::local_workspace::files::tests::fresh_read_keeps_original_and_uses_shorter_lease ... ok
test connection::machine::tests::remote_legacy_http_rejects_before_connecting_to_a ... ok
test view::tab::local_workspace::editor::tests::visible_controls_and_bidi_use_the_rendered_cell_width ... ok
test view::tab::local_workspace::files::tests::late_saved_updates_record_but_not_retired_or_changed_draft ... ok
test view::tab::local_workspace::files::tests::observed_status_never_moves_backwards_or_changes_document ... ok
test view::tab::local_workspace::files::tests::rejected_save_is_distinct_from_unknown_and_preserves_attempt ... ok
test view::tab::local_workspace::files::tests::unknown_save_requires_status_or_forget_and_never_reuses_document ... ok
test view::tab::local_workspace::files::tests::stale_read_error_cannot_retire_new_read ... ok
test view::tab::local_workspace::project::tests::aba_and_owner_loss_are_permanent_but_old_journal_is_retained ... ok
test view::tab::local_workspace::project::tests::own_generation_change_and_matching_publication_can_be_adopted ... ok
test view::tab::local_workspace::project::tests::preflight_rejects_project_generation_or_connection_change ... ok
test view::tab::local_workspace::render::tests::clipped_wide_and_tab_cells_keep_following_columns ... ok
test view::tab::local_workspace::project::tests::uncertain_remains_unresolved_until_the_same_operation_settles ... ok
test view::tab::local_workspace::project::tests::unknown_does_not_repost_and_generation_fences_journal ... ok
test view::tab::local_workspace::tests::late_saved_does_not_clear_other_owner_or_edited_draft ... ok
test view::tab::local_workspace::ui::tests::dirty_quit_and_discard_default_to_keep_editing ... ok
test view::tab::local_workspace::ui::tests::search_mode_and_case_are_explicit_and_controls_are_not_query_text ... ok
test view::tab::local_workspace::render::tests::crlf_is_a_break_but_bare_carriage_return_is_visible ... ok
test view::tab::local_workspace::ui::tests::project_confirmation_starts_with_continue_and_never_submits_on_enter ... ok
test view::tab::local_workspace::ui::tests::records_cancels_confirm_and_returns_to_stable_screen ... ok
test view::tab::local_workspace::ui::tests::dirty_quit_confirmation_remains_usable_during_mutation ... ok
test view::tab::local_workspace::ui::tests::status_and_forget_are_disabled_during_http_wait ... ok
test projection::tests::enforces_frame_transaction_and_combined_retention_limits ... ok
test projection::tests::large_wire_with_many_valid_spans_draws_within_metadata_budget ... ok
test connection::pane_arrangement::tests::http_sends_once_and_preserves_grant ... ok
test projection::tests::selection_limit_does_not_allow_a_partial_copy ... ok
test view::tab::local_workspace::files::tests::changed_run_is_rejected_before_scope_between_requests_and_after_reply ... ok
test view::tab::machine::ownership_tests::managed_child_requires_exact_new_run_and_layout_before_display ... ok
test view::tab::machine::ownership_tests::file_switch_cancel_send_failure_preserves_typed_unknown_result ... ok
test tty::tests::mouse_interrupted_setting_keeps_restoration_ledger ... ok
test view::tab::machine::ownership_tests::file_returning_reserves_only_after_restored_frame_ack_and_starts_recheck ... ok
test view::tab::machine::ownership_tests::real_viewer_quarantines_the_whole_browse_boundary_read ... ok
test view::tab::machine::ownership_tests::remote_git_capability_gates_open_before_input_is_suspended ... ok
test view::tab::machine::ownership_tests::real_viewer_rail_drag_clamps_outside_and_does_not_mix_gestures ... ok
test view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key ... ok
test view::tab::machine::ownership_tests::redisplaying_same_tab_keeps_tab_return_but_changing_scope_clears_it ... ok
test view::tab::machine::ownership_tests::tab_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::ownership_tests::real_viewer_cursor_respects_the_shared_body_and_rail ... ok
test view::tab::machine::ownership_tests::arrangement_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::ownership_tests::remote_unsupported_git_keeps_same_read_keys_for_the_current_pane ... ok
test view::tab::machine::ownership_tests::file_chunk_and_credit_events_only_write_when_heading_changes ... ok
test view::tab::machine::tests::cancelled_candidate_keeps_disconnected_origin_reason_and_target ... ok
test view::tab::machine::tests::catalog_failure_keeps_local_and_reconnect_distinguishes_offline_from_changed ... ok
test view::tab::machine::ownership_tests::workspace_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::tests::list_follows_cursor_and_filters_control_characters ... ok
test view::tab::machine::ownership_tests::unsupported_workspace_management_keeps_same_read_keys ... ok
test view::tab::machine::tests::same_target_from_another_realm_is_not_the_same_clipboard_owner ... ok
test view::tab::machine::tests::unauthorized_while_picking_overrides_live_and_cancel_does_not_restore ... ok
test view::tab::pane_arrangement::tests::frame_identifies_source_peer_edge_and_scrolls_to_last_of_64 ... ok
test view::tab::pane_arrangement::tests::phase_transition_drops_same_read_and_replace_requires_single_y ... ok
test view::tab::machine::tests::picker_transport_keeps_live_restorable_and_preserves_disconnected_reason ... ok
test view::tab::machine::ownership_tests::workspace_management_start_quarantines_same_read ... ok
test view::tab::machine::ownership_tests::transfer_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys ... ok
test view::tab::pane_arrangement::tests::ratio_uses_nearest_axis_and_draft ... ok
test view::tab::pane_arrangement::tests::replace_n_cancels_even_when_read_contains_other_keys ... ok
test view::tab::pane_management::tests::close_accepts_only_a_distinct_physical_y_read ... ok
test view::tab::pane_transfer::tests::confirmation_requires_one_fresh_key_and_rejects_paste ... ok
test view::tab::pane_transfer::tests::colliding_ids_show_enlarge_and_block_confirmation_but_allow_cancel ... ok
test view::tab::pane_transfer::tests::five_rows_show_identity_before_long_names_and_cancel_survives_small_size ... ok
test view::tab::pane_transfer::tests::kind_transition_discards_tail_and_collision_ids_extend ... ok
test view::tab::questions::form::tests::empty_optional_text_is_omitted_without_dropping_empty_edit_or_showing_condition ... ok
test view::tab::questions::form::tests::optional_empty_multi_is_omitted_and_blank_other_is_rejected ... ok
test view::tab::questions::form::tests::long_text_cursor_is_visible_after_edit_and_manual_scroll ... ok
test view::tab::questions::form::tests::form_view_handles_conditions_other_comments_rank_table_and_paste ... ok
test view::tab::questions::form::tests::oversize_paste_does_not_modify_draft_and_sets_error ... ok
test view::tab::questions::form::tests::focused_choice_rank_and_table_rows_follow_keyboard ... ok
test view::tab::schedule::tests::delete_confirmation_is_bound_to_selected_id ... ok
test view::tab::schedule::tests::multiline_body_wraps_and_keeps_the_cursor_line_visible ... ok
test view::tab::questions::form::tests::tiny_terminal_and_resize_preserve_draft_and_focus ... ok
test view::tab::schedule::tests::multiline_paste_and_escape_are_local_to_edit ... ok
test view::tab::schedule::tests::save_reply_cannot_close_a_draft_changed_while_saving ... ok
test view::tab::schedule::tests::delayed_save_and_other_operations_do_not_close_a_new_draft ... ok
test view::tab::questions::tests::question_text_wraps_to_cells_and_only_prints_text ... ok
test view::tab::machine::ownership_tests::file_reply_wakes_its_own_lane_and_unowned_reply_is_rejected ... ok
test view::tab::scrollback::tests::owner_distinguishes_realm_socket_scope_run_and_buffer ... ok
test view::tab::questions::form::tests::same_read_edits_keep_draft_and_discard_decisions_without_validation ... ok
test view::tab::tab_management::draft::tests::unicode_editing_rejects_whole_invalid_insert ... ok
test view::tab::tab_management::tests::confirmation_is_explicit_and_labels_cannot_inject_terminal_commands ... ok
test view::tab::tests::ack_waits_for_the_cursor_tail_of_the_same_frame ... ok
test view::tab::tests::frame_queue_allows_another_pane_but_rejects_same_owner_or_pause ... ok
test view::tab::tests::graphics_frame_failure_or_signal_never_acknowledges ... ok
test view::tab::tests::history_admission_rejects_queued_run_events ... ok
test view::tab::waiting::tests::same_rank_cannot_select_a_different_live_notice ... ok
test view::tab::workspace_management::tests::confirmation_shows_impact_and_sanitizes_label ... ok
test view::tab::workspace_management::tests::workspace_return_is_scoped_to_the_child_and_focus_races_fail ... ok
test view::tests::an_expired_projection_is_ready_before_the_timer_driver_ticks ... ok
test view::tests::heading_marks_use_the_filtered_visible_width ... ok
test view::tests::pre_ack_rejects_queued_and_unexpected_frames_before_following_invalidation ... ok
test view::tests::resize_during_ack_waits_for_the_same_send_once ... ok
test view::tab::machine::ownership_tests::real_viewer_discards_browse_when_the_same_run_changes_buffer ... ok
test view::tab::machine::ownership_tests::overlay_return_republishes_current_owner_and_file_chord_reopens_after_input ... ok
test view::tab::machine::ownership_tests::real_viewer_preserves_same_read_key_and_mouse_order ... ok
test view::tab::machine::ownership_tests::file_open_witness_returns_after_background_pane_last_ack ... ok
test view::tab::machine::ownership_tests::remote_file_pipeline_waits_for_all_chunk_acks_before_one_commit ... ok
test tty::tests::mouse_unanswered_queries_do_not_start_a_lease ... ok
test view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input ... ok
test view::tab::machine::ownership_tests::failed_remote_source_cancels_old_stage_and_keeps_normal_input_usable ... ok
test tty::tests::osc_zero_byte_write_is_not_sent ... ok
test view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output ... ok
test tty::tests::osc_partial_write_is_unknown_and_terminates_the_string ... ok
test view::tab::tests::graphics_frame_writes_the_tty_tail_before_acknowledging ... ok
test projection::tests::copy_and_search_stop_at_their_independent_budgets ... ok
test view::tab::machine::ownership_tests::file_owner_switch_discards_old_queue_and_resumes_new_pane_input ... ok
test tty::tests::restores_the_actual_tty_after_a_blocked_draw ... ok

test result: ok. 385 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.45s


```

## T3 v2実操作と負対照の条件

normal soda b001859469ab6d48c41f99e8166008b51cebecbdc29b9755546e5cde3642a7a5/0755（78,253,952bytes）、CLI06865b0bf1882fe4aec20426aa44a362b7f1398085afdf056a616e2bd09860c3/0755。build273.238秒、fullsource前後一致。通常両起動basic8.304秒PASS。PJ set/search(mode/case/line)/既定続行/確認破棄は通過したが、続くclearでUIのadoption_triedが残ってTarget changedへ停止。owned保存sessionのPJ=nullもroot確認し、mutation済みだが画面採用不良と切り分けた。空workspace名でheaderにIDもなかったためD17で修正依頼中。T3は未チェックを維持し、新pairで再検証する。

ownerとpublicationの各guardだけを外す実assert FAILを確認し、exactbytes/modeとsourcefreeze復元後、保存済み同正例PASS。これらv2で検証した不変条件は別の連続操作修正とは独立。shared target TUIlibtestは最後のpublication負対照版、直接正例として使わない。

## T3通常pairビルドv2

[evidence/t3-normal-build-v2.json](evidence/t3-normal-build-v2.json)、終了0、273.238秒。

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
   Compiling sodashitsu-management-client v0.1.0 (/workspaces/sodashiitsu-rust/crates/management-client)
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
   Compiling sodashitsu-preview-helper v0.1.0 (/workspaces/sodashiitsu-rust/crates/preview-helper)
   Compiling sodashitsu-tui v0.1.0 (/workspaces/sodashiitsu-rust/crates/tui)
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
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

warning: type `editor::Editor` is more private than the item `view::tab::local_workspace::Draft::editor`
  --> crates/tui/src/view/tab/local_workspace.rs:30:5
   |
30 |     pub editor: Editor,
   |     ^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::Draft::editor` is reachable at visibility `pub(in crate::view::tab)`
   |
note: but type `editor::Editor` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
  --> crates/tui/src/view/tab/local_workspace/editor.rs:28:1
   |
28 | pub(super) struct Editor {
   | ^^^^^^^^^^^^^^^^^^^^^^^^
   = note: `#[warn(private_interfaces)]` on by default

warning: type `ProjectRecord` is more private than the item `WorkspacePersistent::config`
   --> crates/tui/src/view/tab/local_workspace.rs:127:5
    |
127 |     pub config: Option<project::ProjectRecord>,
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ field `WorkspacePersistent::config` is reachable at visibility `pub(in crate::view::tab)`
    |
note: but type `ProjectRecord` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
   --> crates/tui/src/view/tab/local_workspace/project.rs:48:1
    |
 48 | pub(super) struct ProjectRecord {
    | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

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

warning: function `write_frame` is never used
   --> crates/tui/src/file_source.rs:192:4
    |
192 | fn write_frame<T: Serialize>(out: &mut impl Write, value: &T) -> io::Result<()> {
    |    ^^^^^^^^^^^

warning: function `pane_body` is never used
   --> crates/tui/src/screen.rs:281:15
    |
281 | pub(crate) fn pane_body(
    |               ^^^^^^^^^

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

warning: method `cursor` is never used
  --> crates/tui/src/view/tab/local_workspace/editor.rs:55:19
   |
35 | impl Editor {
   | ----------- method in this implementation
...
55 |     pub(super) fn cursor(&self) -> usize {
   |                   ^^^^^^

warning: field `0` is never read
   --> crates/tui/src/view/tab/local_workspace/files.rs:202:14
    |
202 |     Rejected(String),
    |     -------- ^^^^^^
    |     |
    |     field in this variant
    |
    = note: `SaveFinish` has a derived impl for the trait `Debug`, but this is intentionally ignored during dead code analysis
help: consider changing the field to be of unit type to suppress this warning while preserving the field numbering, or remove the field
    |
202 -     Rejected(String),
202 +     Rejected(()),
    |

warning: methods `project` and `path` are never used
   --> crates/tui/src/view/tab/local_workspace/ui.rs:120:12
    |
 90 | impl Ui {
    | ------- methods in this implementation
...
120 |     pub fn project(&self) -> Option<&str> {
    |            ^^^^^^^
...
123 |     pub fn path(&self) -> &f::RelativePath {
    |            ^^^^

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
warning: unused import: `OriginHints`
 --> crates/server/src/runtime/panes/pane_management.rs:7:43
  |
7 |     CloseImpact, ClosePlan, DisplayedRun, OriginHints, PaneLabelCheck,
  |                                           ^^^^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-tui` (lib) generated 19 warnings
warning: use of deprecated method `std::sync::atomic::Atomic::<usize>::fetch_update`: renamed to `try_update` for consistency
   --> crates/server/src/runtime/terminal_files/opener.rs:117:14
    |
117 |             .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
    |              ^^^^^^^^^^^^
    |
    = note: `#[warn(deprecated)]` on by default
help: replace the use of the deprecated method
    |
117 -             .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
117 +             .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
    |

warning: method `stop` is never used
   --> crates/server/src/runtime/dropped_files/ingress.rs:293:31
    |
280 | impl StreamingSave {
    | ------------------ method in this implementation
...
293 |     pub(in crate::runtime) fn stop(&self) -> Stop {
    |                               ^^^^
    |
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: field `candidate` is never read
  --> crates/server/src/runtime/terminal_files/mod.rs:48:5
   |
45 | struct Record {
   |        ------ field in this struct
...
48 |     candidate: Candidate,
   |     ^^^^^^^^^

warning: `sodashitsu-server` (lib) generated 4 warnings (run `cargo fix --lib -p sodashitsu-server` to apply 2 suggestions)
    Finished `release` profile [optimized] target(s) in 4m 32s

```

## T3初回basic fixtureは手動照会を待たず不成立

[evidence/t3-actual-tui-basic-v2.json](evidence/t3-actual-tui-basic-v2.json)、終了1、23.786秒。

```text
READY initial pane_ack request {'pane_id': 'b836ba21-4f55-4766-b0ad-58acf59044df', 'run_id': '382c8df6-68e3-47bd-ad01-ab197ecda71e', 'sequence': '1'}
READY raw PTY fence received GIT_READY_a7f384cd2b4745d5b6e1fd3ad4800306 baseline bytes 42
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/tui-files-basic.py", line 52, in <module>
    for explicit in (True,False):run_case(str(Path(soda).resolve()),str(Path(cli).resolve()),temporary/str(explicit),output/str(explicit),explicit)
                                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/tui-files-basic.py", line 35, in run_case
    frame(tty,'Saved',log,'saved-record',after=offset)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: saved-record: 'Saved' absent from completed screen: ['Local workspace', 'Workspace  | /tmp/soda-owned-tui-files-0x28h_lu/True/project | ', '> Save 004bd5f8-0d2c-479e-8a77-3d3dbc58f723 Queued effect=None cleanup=false error=None', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', 'Draft workspace b417ff5a-1c1e-4ccb-bee3-b4896cd91ac5 / sample.txt (unsaved)', 'Left/Right pan  v draft  r check  f forget  d discard  Esc back']

```

## T3通常両起動の編集/保存/手動結果照会/同PTY復帰

[evidence/t3-actual-tui-basic-v3.json](evidence/t3-actual-tui-basic-v3.json)、終了0、8.304秒。

```text
READY initial pane_ack request {'pane_id': '77786a80-392e-457e-97ae-f7003e4a9e29', 'run_id': '08c8ccbd-da18-4808-a7a2-d867ea8f4158', 'sequence': '1'}
READY raw PTY fence received GIT_READY_6c35ed98eb86449ea63663fde2b3f076 baseline bytes 42
normal both TUI local files edit/save/records/PTY-return basics passed

```

## T3連続PJ操作の実不具合を再現

[evidence/t3-actual-tui-project-v2.json](evidence/t3-actual-tui-project-v2.json)、終了1、24.706秒。

```text
READY initial pane_ack request {'pane_id': 'a4561667-2a94-40f0-9ec9-f47be92cdd9b', 'run_id': '56042cf5-2f9f-41ae-813f-013632e15afe', 'sequence': '1'}
READY raw PTY fence received GIT_READY_88e087a391104f2fbf69597d760f45e5 baseline bytes 42
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/tui-project-search-v2.py", line 43, in <module>
    if __name__=='__main__':run(str(Path(sys.argv[1]).resolve()),sys.argv[2])
                            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/tui-project-search-v2.py", line 36, in run
    send(tty,b'\x1b[C',log);offset=len(tty.data);send(tty,b'\r',log);frame(tty,'Project: (not set)',log,'cleared',after=offset)
                                                                     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: cleared: 'Project: (not set)' absent from completed screen: ['Local workspace', 'Workspace  | /tmp/soda-owned-tui-project-edkw2gyu/case/project | ', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', 'Target changed; reopen to confirm', 'Esc close  Ctrl+R records']

```

## T3旧owner保存結果の負対照

[evidence/t3-nc-owner-v2.json](evidence/t3-nc-owner-v2.json)、終了101、65.862秒。

```text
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

warning: type `editor::Editor` is more private than the item `view::tab::local_workspace::Draft::editor`
  --> crates/tui/src/view/tab/local_workspace.rs:30:5
   |
30 |     pub editor: Editor,
   |     ^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::Draft::editor` is reachable at visibility `pub(in crate::view::tab)`
   |
note: but type `editor::Editor` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
  --> crates/tui/src/view/tab/local_workspace/editor.rs:28:1
   |
28 | pub(super) struct Editor {
   | ^^^^^^^^^^^^^^^^^^^^^^^^
   = note: `#[warn(private_interfaces)]` on by default

warning: type `project::ProjectRecord` is more private than the item `view::tab::local_workspace::WorkspacePersistent::config`
   --> crates/tui/src/view/tab/local_workspace.rs:127:5
    |
127 |     pub config: Option<project::ProjectRecord>,
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::WorkspacePersistent::config` is reachable at visibility `pub(in crate::view::tab)`
    |
note: but type `project::ProjectRecord` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
   --> crates/tui/src/view/tab/local_workspace/project.rs:48:1
    |
 48 | pub(super) struct ProjectRecord {
    | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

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

warning: methods `project` and `path` are never used
   --> crates/tui/src/view/tab/local_workspace/ui.rs:120:12
    |
 90 | impl Ui {
    | ------- methods in this implementation
...
120 |     pub fn project(&self) -> Option<&str> {
    |            ^^^^^^^
...
123 |     pub fn path(&self) -> &f::RelativePath {
    |            ^^^^

warning: `sodashitsu-tui` (lib test) generated 15 warnings
    Finished `release` profile [optimized] target(s) in 1m 05s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/597e747ed394b600/out/sodashitsu_tui-597e747ed394b600)

running 1 test
test view::tab::local_workspace::tests::late_saved_does_not_clear_other_owner_or_edited_draft ... FAILED

failures:

---- view::tab::local_workspace::tests::late_saved_does_not_clear_other_owner_or_edited_draft stdout ----

thread 'view::tab::local_workspace::tests::late_saved_does_not_clear_other_owner_or_edited_draft' (2804232) panicked at crates/tui/src/view/tab/local_workspace.rs:190:9:
assertion `left == right` failed
  left: Version { bytes: 64 }
 right: Version { bytes: 64 }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::local_workspace::tests::late_saved_does_not_clear_other_owner_or_edited_draft

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 384 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`

```

## T3旧owner保存結果の同正例

[evidence/t3-nc-owner-v2-same-positive.json](evidence/t3-nc-owner-v2-same-positive.json)、終了0、0.023秒。

```text

running 1 test
test view::tab::local_workspace::tests::late_saved_does_not_clear_other_owner_or_edited_draft ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 384 filtered out; finished in 0.00s


```

## T3別publication採用の負対照

[evidence/t3-nc-publication-v2.json](evidence/t3-nc-publication-v2.json)、終了101、63.257秒。

```text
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

warning: unused variable: `completion`
   --> crates/tui/src/view/tab/local_workspace/project.rs:212:31
    |
212 |                 .is_some_and(|completion| true)
    |                               ^^^^^^^^^^ help: if this is intentional, prefix it with an underscore: `_completion`
    |
    = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: type `editor::Editor` is more private than the item `view::tab::local_workspace::Draft::editor`
  --> crates/tui/src/view/tab/local_workspace.rs:30:5
   |
30 |     pub editor: Editor,
   |     ^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::Draft::editor` is reachable at visibility `pub(in crate::view::tab)`
   |
note: but type `editor::Editor` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
  --> crates/tui/src/view/tab/local_workspace/editor.rs:28:1
   |
28 | pub(super) struct Editor {
   | ^^^^^^^^^^^^^^^^^^^^^^^^
   = note: `#[warn(private_interfaces)]` on by default

warning: type `project::ProjectRecord` is more private than the item `view::tab::local_workspace::WorkspacePersistent::config`
   --> crates/tui/src/view/tab/local_workspace.rs:127:5
    |
127 |     pub config: Option<project::ProjectRecord>,
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::WorkspacePersistent::config` is reachable at visibility `pub(in crate::view::tab)`
    |
note: but type `project::ProjectRecord` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
   --> crates/tui/src/view/tab/local_workspace/project.rs:48:1
    |
 48 | pub(super) struct ProjectRecord {
    | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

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

warning: methods `project` and `path` are never used
   --> crates/tui/src/view/tab/local_workspace/ui.rs:120:12
    |
 90 | impl Ui {
    | ------- methods in this implementation
...
120 |     pub fn project(&self) -> Option<&str> {
    |            ^^^^^^^
...
123 |     pub fn path(&self) -> &f::RelativePath {
    |            ^^^^

warning: `sodashitsu-tui` (lib test) generated 16 warnings (run `cargo fix --lib -p sodashitsu-tui --tests` to apply 1 suggestion)
    Finished `release` profile [optimized] target(s) in 1m 03s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/597e747ed394b600/out/sodashitsu_tui-597e747ed394b600)

running 1 test
test view::tab::local_workspace::project::tests::own_generation_change_and_matching_publication_can_be_adopted ... FAILED

failures:

---- view::tab::local_workspace::project::tests::own_generation_change_and_matching_publication_can_be_adopted stdout ----

thread 'view::tab::local_workspace::project::tests::own_generation_change_and_matching_publication_can_be_adopted' (2805342) panicked at crates/tui/src/view/tab/local_workspace/project.rs:283:9:
assertion failed: !record.may_adopt(&current, &catalog(3))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::local_workspace::project::tests::own_generation_change_and_matching_publication_can_be_adopted

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 384 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`

```

## T3別publication採用の同正例

[evidence/t3-nc-publication-v2-same-positive.json](evidence/t3-nc-publication-v2-same-positive.json)、終了0、0.003秒。

```text

running 1 test
test view::tab::local_workspace::project::tests::own_generation_change_and_matching_publication_can_be_adopted ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 384 filtered out; finished in 0.00s


```

## t3-unit-v3

[evidence/t3-unit-v3.json](evidence/t3-unit-v3.json)、終了0、69.479秒。

```text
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

warning: type `editor::Editor` is more private than the item `view::tab::local_workspace::Draft::editor`
  --> crates/tui/src/view/tab/local_workspace.rs:30:5
   |
30 |     pub editor: Editor,
   |     ^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::Draft::editor` is reachable at visibility `pub(in crate::view::tab)`
   |
note: but type `editor::Editor` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
  --> crates/tui/src/view/tab/local_workspace/editor.rs:28:1
   |
28 | pub(super) struct Editor {
   | ^^^^^^^^^^^^^^^^^^^^^^^^
   = note: `#[warn(private_interfaces)]` on by default

warning: type `project::ProjectRecord` is more private than the item `view::tab::local_workspace::WorkspacePersistent::config`
   --> crates/tui/src/view/tab/local_workspace.rs:127:5
    |
127 |     pub config: Option<project::ProjectRecord>,
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::WorkspacePersistent::config` is reachable at visibility `pub(in crate::view::tab)`
    |
note: but type `project::ProjectRecord` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
   --> crates/tui/src/view/tab/local_workspace/project.rs:48:1
    |
 48 | pub(super) struct ProjectRecord {
    | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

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

warning: methods `project` and `path` are never used
   --> crates/tui/src/view/tab/local_workspace/ui.rs:120:12
    |
 90 | impl Ui {
    | ------- methods in this implementation
...
120 |     pub fn project(&self) -> Option<&str> {
    |            ^^^^^^^
...
123 |     pub fn path(&self) -> &f::RelativePath {
    |            ^^^^

warning: `sodashitsu-tui` (lib test) generated 15 warnings
    Finished `release` profile [optimized] target(s) in 1m 06s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/597e747ed394b600/out/sodashitsu_tui-597e747ed394b600)

running 387 tests
test clipboard::tests::builds_the_wayland_commands_from_fixed_arguments ... ok
test clipboard::tests::chooses_the_supported_mime_in_preference_order ... ok
test clipboard::tests::requires_one_named_seat_from_the_compositor ... ok
test clipboard::tests::selects_the_declared_local_session_and_excludes_ssh_and_wsl ... ok
test connection::clipboard::tests::accepts_only_a_bounded_absolute_image_path_in_the_uploaded_format ... ok
test connection::dropped_file::tests::body_reports_premature_source_close_and_requires_credit ... ok
test connection::dropped_file::tests::commit_receipt_loss_and_auth_change_keep_save_uncertain ... ok
test connection::dropped_file::tests::retired_ids_are_consumed_without_reopening_lane_and_offsets_are_exact ... ok
test connection::dropped_file::tests::lane_bounds_inflight_chunks_and_cancel ... ok
test connection::dropped_file::tests::saved_path_requires_current_managed_directory_and_safe_name ... ok
test connection::git::tests::run_identity_and_unavailable_errors_fail_closed ... ok
test connection::git::tests::scoped_errors_distinguish_confirmed_loss_from_unavailable ... ok
test connection::git::tests::post_rejects_invalid_content_type_and_declared_oversize ... ok
test connection::git::tests::four_public_git_reads_send_scoped_correlated_bodies ... ok
test connection::git::tests::scoped_git_routes_pin_physical_connection_and_keep_body ... ok
test connection::git::tests::status_404_is_not_a_stopped_pane_and_cancel_drops_the_socket ... ok
test connection::git::tests::envelopes_and_payloads_are_correlated_and_bounded ... ok
test connection::git::tests::scoped_post_preserves_error_codes_and_bounds_streamed_body ... ok
test connection::git::tests::scoped_status_checks_run_and_pane_identity ... ok
test connection::local_workspace::tests::response_headers_must_be_single_json_and_bounded ... ok
test connection::machine::tests::catalog_rejects_duplicate_rows_and_noncanonical_ids ... ok
test connection::local_workspace::tests::config_mismatched_operation_id_is_not_sent ... ok
test connection::machine::tests::scope_rejects_each_changed_identity_and_invalid_capabilities ... ok
test connection::local_workspace::tests::only_known_status_and_code_pairs_are_rejections ... ok
test connection::pane_arrangement::tests::begin_checks_owner_and_stopped_selection_with_other_live_run ... ok
test connection::machine::tests::only_enabled_online_rows_produce_expected_physical_binding ... ok
test connection::pane_arrangement::tests::prepare_checks_runs_no_change_and_replace_hidden_live ... ok
test connection::local_workspace::tests::numeric_loopback_uses_cookie_and_rejects_wrong_read_path_and_hash ... ok
test connection::pane_management::tests::before_requires_the_original_layout_selection_and_runs ... ok
test connection::local_workspace::tests::saved_receipt_must_match_document_and_sent_text ... ok
test connection::machine::tests::owned_http_body_limit_and_cancel_drop_the_unix_stream ... ok
test connection::pane_transfer::tests::malformed_and_wrong_operation_are_unknown ... ok
test connection::pane_management::tests::strict_status_shape_operation_and_timeout_classification ... ok
test connection::schedules::tests::only_a_valid_current_error_is_an_explicit_rejection ... ok
test connection::schedules::tests::revisions_reject_stale_snapshots_but_new_connections_start_fresh ... ok
test connection::pane_transfer::tests::prepared_binds_owner_destination_reserved_and_selected_run ... ok
test connection::pane_arrangement::tests::rejects_wrong_status_operation_and_unsorted_runs ... ok
test connection::tab::graph::tests::watch_coalesces_and_discards_a_read_older_than_the_notification ... ok
test connection::pane_transfer::tests::begun_rejects_duplicate_workspaces_and_long_labels ... ok
test connection::tab::inbox::sort_tests::occurred_time_descending_then_uuid_and_unknown_last ... ok
test connection::tab::graph::tests::late_older_attempt_or_phase_cannot_replace_confirmed_receipt ... ok
test connection::tab::inbox::tests::closing_pending_then_reopening_ignores_both_old_replies_and_old_events ... ok
test connection::tab::inbox::tests::malformed_initial_and_active_events_are_not_empty_success ... ok
test clipboard::tests::reaps_a_real_helper_before_returning_from_cancel ... ok
test connection::tab::tests::an_exact_terminal_is_located_in_its_workspace_even_when_not_active ... ok
test connection::tab::tests::input_and_control_replies_do_not_consume_one_another ... ok
test connection::tab::tests::input_requires_the_acknowledged_target_and_run ... ok
test connection::tab::tests::label_metadata_does_not_change_selection_proof ... ok
test connection::tab::inbox::tests::unsubscribe_ack_requires_exact_matching_watch_and_a_success_result ... ok
test connection::tab::tests::one_packet_header_borrows_event_and_identity_without_choosing_a_frame_target_early ... ok
test connection::tab::tests::pane_candidate_does_not_replace_original_run_proof ... ok
test connection::pane_arrangement::tests::http_accepts_large_valid_reply_and_rejects_above_128k ... ok
test connection::tab::questions::tests::changes_during_a_read_refresh_the_list_before_presenting ... ok
test connection::tab::questions::tests::invalid_input_retains_current_question_and_unknown_outcome_clears_it ... ok
test connection::tab::graph::tests::timed_out_form_request_still_drains_its_late_reply ... ok
test connection::tab::tests::unrelated_tabs_do_not_rebind_the_selected_geometry ... ok
test connection::tab::questions::tests::replies_with_presentation_and_repeated_list_ids_are_rejected ... ok
test connection::tab::tests::workspace_choices_use_the_rendered_order_and_keep_the_shown_identity ... ok
test connection::tab::tests::arrangement_candidate_can_verify_before_paint_without_replacing_expected_run ... ok
test connection::tab::waiting::decisions::tests::an_early_snapshot_after_timeout_cannot_release_the_write ... ok
test connection::tab::waiting::decisions::tests::an_explicit_failure_waits_for_a_read_and_a_replacement_can_stay_blocked ... ok
test connection::tab::tests::restore_empty_and_changed_run_require_explicit_selection ... ok
test connection::tab::waiting::decisions::tests::receipt_and_publication_must_both_arrive_in_either_order ... ok
test connection::tests::endpoint_accepts_only_a_numeric_loopback_origin_with_a_port ... ok
test connection::tab::tests::tab_selection_uses_the_current_workspaces_order_and_wraps ... ok
test connection::tab::questions::tests::current_id_and_origin_are_required_and_response_is_sent_once ... ok
test connection::tests::input_reply_requires_the_exact_request_and_accepted_bytes ... ok
test connection::tab::waiting::tests::waiting_subscribes_once_and_ignores_another_watch_and_older_snapshots ... ok
test connection::workspace_management::tests::strict_context_and_result_classification ... ok
test file_source::tests::framed_protocol_handles_short_reads_and_limits ... ok
test connection::tab_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::tab_management::tests::response_requires_status_and_operation_to_match ... ok
test connection::tab::waiting::tests::labels_cover_all_workspaces_and_track_membership_changes ... ok
test connection::schedules::tests::timestamps_preserve_original_and_resolve_offsets_and_dst ... ok
test connection::tab::tests::retired_file_reply_does_not_steal_input_or_frames_on_real_socket ... ok
test connection::tests::response_requires_the_current_request_and_does_not_print_peer_messages ... ok
test connection::workspace_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test graphics::tests::charges_are_shared_and_released_with_last_owner ... ok
test graphics::tests::kitty_chunks_are_bounded_and_place_below_text ... ok
test file_source::tests::invalid_start_does_not_occupy_source_slot ... ok
test connection::pane_management::tests::real_pane_http_preserves_grant_and_nullable_and_bounds_response ... ok
test input::extended::tests::workspace_search_controls_match_plain_and_csi_u_keys ... ok
test graphics::tests::ancillary_and_indexed_transparency_are_decoded_without_metadata ... ok
test input::scrollback::tests::encodes_only_supported_tracking_and_coordinate_ranges ... ok
test graphics::tests::png_decode_rejects_trailing_bytes_and_preserves_alpha ... ok
test file_source::tests::source_pins_inode_and_checks_empty_and_last_block ... ok
test input::tests::an_ambiguous_escape_probe_does_not_consume_new_bracket_text ... ok
test input::scrollback::tests::sgr_is_bounded_and_retains_epoch ... ok
test input::tests::an_incomplete_csi_from_before_activation_keeps_later_plain_text ... ok
test graphics::tests::sixel_respects_pixel_bounds_and_transparency ... ok
test input::tests::an_oversized_unconfirmed_string_releases_the_ordinary_bytes ... ok
test input::tests::an_unconfirmed_control_probe_releases_new_typing_and_keeps_local_quit ... ok
test input::tests::a_local_prefix_has_a_deadline_even_without_another_key ... ok
test input::tests::another_typing_fragment_cannot_extend_the_ambiguous_control_deadline ... ok
test file_source::tests::source_recheck_rejects_change_and_non_regular ... ok
test input::tests::committed_text_control_keys_and_utf8_survive_split_reads ... ok
test input::tests::a_split_paste_opener_or_utf8_key_is_unfinished_input ... ok
test graphics::tests::sixel_work_limit_applies_across_images ... ok
test input::tests::encoding_uses_the_committed_pane_modes_and_a_single_paste_request ... ok
test input::tests::even_the_two_byte_csi_introducer_can_hold_a_late_reply ... ok
test input::tests::cycles_only_for_active_prefix_keys_and_discards_a_started_old_paste ... ok
test input::tests::all_lowercase_bracket_text_survives_a_stale_escape_probe ... ok
test connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit ... ok
test input::tests::delayed_paste_keeps_the_original_eligibility_and_its_body_boundary ... ok
test input::tests::delayed_reports_never_turn_into_pane_keys ... ok
test input::tests::each_partial_paste_start_remains_blocked_at_activation_even_after_timeout ... ok
test input::tests::extended_characters_drop_invalid_formats_and_do_not_copy_response_bytes ... ok
test input::tests::extended_characters_started_before_activation_are_discarded_as_units ... ok
test input::tests::extended_characters_use_ordinary_terminal_bytes_at_every_split ... ok
test input::tests::malformed_paste_has_no_transferable_body ... ok
test input::tests::fragmented_terminal_string_replies_are_consumed_through_the_terminator ... ok
test input::tests::graph_window_extended_commands_are_not_folded_into_terminal_keys ... ok
test input::tests::only_live_unwrapped_control_v_is_a_clipboard_request ... ok
test input::tests::incomplete_keys_and_paste_from_before_the_first_paint_are_not_replayed ... ok
test input::tests::extended_local_chords_use_the_original_modifiers_and_input_boundary ... ok
test input::tests::oversized_paste_discards_the_entire_body_and_recovers_once ... ok
test input::tests::real_string_reports_can_still_complete_after_activation_in_separate_reads ... ok
test input::tests::split_malformed_extended_input_is_discarded_before_the_next_key ... ok
test input::tests::split_sgr_uses_the_epoch_at_its_first_escape ... ok
test input::tests::overlong_terminal_replies_discard_their_tails_without_buffering ... ok
test input::tests::stale_escape_leaves_unrecognized_string_introducers_as_typing ... ok
test input::tests::paste_is_literal_even_across_a_split_end_marker ... ok
test input::tests::string_reports_keep_every_split_across_activation ... ok
test input::tests::ordinary_cursor_and_status_reports_are_not_keys ... ok
test input::tests::tab_management_overlay_escape_and_paste_remain_distinct ... ok
test interactive::tests::an_unfinished_outer_paste_is_not_an_idle_input ... ok
test interactive::tests::arrangement_chord_and_replace_confirmation_require_distinct_reads ... ok
test interactive::tests::batch_keeps_first_boundary_candidates_in_order ... ok
test interactive::tests::clipboard_reserves_its_position_and_releases_unused_capacity ... ok
test input::tests::timing_out_an_activation_probe_preserves_a_split_utf8_character ... ok
test input::tests::waits_for_escape_and_sequences_then_routes_only_keys ... ok
test interactive::tests::file_ack_and_rejection_release_reservation_unknown_discards_old_queue ... ok
test interactive::tests::a_painted_stopped_tab_enables_only_local_navigation ... ok
test interactive::tests::batch_preserves_key_mouse_and_release_order_and_old_mouse_bytes ... ok
test interactive::tests::graph_extended_entry_and_tag_keys_preserve_modifiers ... ok
test interactive::tests::graph_extended_printable_keys_are_local_form_input ... ok
test interactive::tests::graph_overlay_quarantines_existing_input_and_routes_paste_locally ... ok
test interactive::tests::graph_window_keeps_split_paste_and_close_in_the_window_batch ... ok
test interactive::tests::file_chord_preserves_prior_read_and_reservation_orders_later_input ... ok
test interactive::tests::fills_the_byte_limit_without_truncating_or_merging_pastes ... ok
test interactive::tests::history_overlay_routes_keys_and_never_pastes_into_pane ... ok
test interactive::tests::fixed_pane_chord_notifies_and_preserves_same_read_input ... ok
test interactive::tests::focus_direction_requires_a_running_workspace_view_and_unmodified_keys ... ok
test interactive::tests::fork_modal_consumes_only_a_fresh_confirm_or_cancel_and_never_pastes ... ok
test interactive::tests::local_workspace_open_and_modal_keys_are_isolated ... ok
test interactive::tests::git_overlay_quarantines_paste_mouse_and_preexisting_input ... ok
test interactive::tests::machine_reopen_rejects_backlog_and_keeps_fresh_disconnected_controls ... ok
test interactive::tests::cancelling_reserved_file_preserves_only_queued_normal_input ... ok
test interactive::tests::machine_open_discards_the_whole_read_and_partial_paste ... ok
test interactive::tests::only_enabled_ready_input_routes_unmodified_tab_navigation_keys ... ok
test interactive::tests::machine_open_quarantines_partial_paste_and_utf8_across_reads ... ok
test interactive::tests::opening_gate_discards_keys_but_keeps_quit_and_cancel ... ok
test interactive::tests::machine_picker_and_disconnected_keep_cancel_open_and_quit_local ... ok
test connection::tab::graph::tests::obsolete_large_read_results_are_evicted_before_mutation_results ... ok
test interactive::tests::selection_pause_preserves_working_capacity_and_discards_queued_input ... ok
test interactive::tests::splits_require_a_painted_workspace_tab_and_unmodified_direction_keys ... ok
test interactive::tests::machine_reopen_requires_both_chord_bytes_to_be_eligible ... ok
test interactive::tests::mouse_budget_counts_in_flight_and_only_coalesces_adjacent_matching_moves ... ok
test interactive::tests::only_a_painted_workspace_tab_accepts_the_zoom_chord ... ok
test interactive::tests::ownership_switch_clears_opening_gate_and_new_input_works ... ok
test interactive::tests::pane_chord_and_confirmation_batches_are_distinct ... ok
test interactive::tests::tab_management_chords_reach_fixed_and_stopped_tabs ... ok
test interactive::tests::question_form_batches_keys_and_pastes_and_drops_pre_paint_bytes ... ok
test interactive::tests::waiting_list_uses_the_existing_hotkey_and_a_separate_input_boundary ... ok
test interactive::tests::question_form_extended_text_and_edit_keys_are_delivered_without_alt_or_meta ... ok
test interactive::tests::tab_management_overlays_consume_keys_pastes_and_cancel ... ok
test interactive::tests::workspace_picker_consumes_only_local_keys_after_it_is_displayed ... ok
test interactive::tests::worktree_branch_editor_preserves_key_order_and_consumes_bracketed_paste ... ok
test interactive::tests::question_form_redraw_preserves_edits_and_marks_old_decisions ... ok
test interactive::tests::question_form_stale_escape_and_split_extended_key_stay_stale ... ok
test navigation::tests::directional_neighbours_use_the_closest_matching_split_and_first_running_leaf ... ok
test navigation::tests::uses_the_split_order_and_skips_apps_in_the_current_tab ... ok
test interactive::tests::question_form_long_utf8_paste_across_reads_is_bounded ... ok
test interactive::tests::queues_at_most_one_active_request_and_bounds_pending_jobs ... ok
test interactive::tests::schedule_overlay_keeps_keys_and_multiline_paste_out_of_pane ... ok
test interactive::tests::question_keys_use_the_painted_overlay_and_reject_modified_enter ... ok
test projection::tests::an_already_classified_frame_still_checks_its_tag_and_complete_transaction ... ok
test projection::tests::metadata_exhaustion_keeps_text_and_later_graphics_recover ... ok
test projection::tests::copy_distinguishes_padding_real_space_and_combining_glyphs ... ok
test projection::tests::browse_geometry_uses_same_rows_for_hits_and_graphics ... ok
test projection::tests::compact_row_keys_preserve_the_exact_spelling_and_support_other_text_keys ... ok
test projection::tests::commits_current_producer_rows_and_reuses_only_referenced_delta_rows ... ok
test projection::tests::graphics_plan_requires_complete_visible_cells_and_preserves_wide_text ... ok
test projection::tests::invalid_or_missing_graphics_does_not_discard_text_commit ... ok
test interactive::tests::local_workspace_split_paste_and_extended_keys_are_local_and_bounded ... ok
test projection::tests::preserves_combining_marks_on_a_producer_tab_and_rejects_extra_base_glyphs ... ok
test projection::tests::decodes_the_event_independently_of_order_without_relaxing_the_object_format ... ok
test projection::tests::graphics_plan_uses_active_buffer_and_excludes_history ... ok
test projection::tests::search_repeats_in_both_directions_and_wraps ... ok
test projection::tests::scrollback_selection_copy_wrap_unicode_search_and_stale_keys ... ok
test projection::tests::search_wraps_back_to_a_single_match ... ok
test projection::tests::native_trailing_tab_is_trimmed_for_copy_search_and_line_end ... ok
test projection::tests::invalid_reused_width_and_repeated_keys_leave_the_previous_snapshot_available ... ok
test projection::tests::current_row_metadata_is_required_and_consistent ... ok
test projection::tests::rejects_wrong_run_incomplete_and_unsafe_rows_before_publishing ... ok
test projection::tests::missing_graphics_clears_previously_drawable_image ... ok
test projection::tests::uses_the_active_buffer_and_keeps_the_cursor_in_a_short_viewport ... ok
test tab_layout::tests::splits_nested_axes_with_the_existing_rounding_and_keeps_one_global_header ... ok
test projection::tests::graphics_browse_horizontal_clip_uses_source_and_destination_columns ... ok
test tab_layout::tests::zoom_uses_the_entire_grid_and_tiny_regions_never_underflow ... ok
test projection::tests::native_commit_ignores_optional_graphics_and_paints_text ... ok
test projection::tests::tab_pane_paints_only_its_assigned_cells_and_clips_a_wide_edge ... ok
test tty::tests::an_incomplete_cursor_reply_does_not_consume_the_quit_prefix ... ok
test tty::tests::aborted_frame_ledger_retains_only_targeted_cleanup ... ok
test tty::tests::capability_evidence_is_bounded_and_exact ... ok
test projection::tests::tab_cursor_maps_into_the_visible_region_and_respects_hidden_or_clipped_cells ... ok
test file_source::tests::host_poll_reply_retains_partial_header_and_body_across_cancellation ... ok
test tty::tests::kitty_probe_is_a_decodable_png ... ok
test tty::tests::mode_queries_ignore_partial_and_unrelated_input ... ok
test projection::tests::unchanged_graphics_reuses_current_asset_and_bad_png_keeps_only_marker ... ok
test tty::tests::image_candidates_require_explicit_sixel_and_no_multiplexer ... ok
test tty::tests::mouse_replies_keep_unsupported_and_permanent_states_distinct ... ok
test tty::tests::mouse_permanent_conflict_never_changes_the_terminal ... ok
test tty::tests::contradictory_mouse_replies_fall_back_or_roll_back ... ok
test tty::tests::mouse_lease_restores_exclusive_tracking_and_encoding ... ok
test tty::tests::mouse_mismatched_verification_rolls_back_and_checks_previous_modes ... ok
test projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe ... ok
test tty::tests::pane_image_candidates_respect_other_panes_ownership ... ok
test tty::tests::resize_discards_stale_replies_even_if_grid_returns_and_timeout_is_final ... ok
test tty::tests::resize_reports_inside_a_paste_started_before_capability_are_ignored ... ok
test tty::tests::osc_copy_survives_caller_cancellation_before_restore ... ok
test view::tab::agent_fork::notice::tests::notice_result_and_reason_precede_the_long_checkout_path ... ok
test view::tab::agent_fork::tests::exiting_retires_the_notice_before_waiting_for_the_clipboard ... ok
test view::tab::agent_fork::worktree::tests::path_on_exit_is_escaped_and_branch_view_does_not_split_a_character ... ok
test view::tab::agent_fork::branch::tests::branch_editing_preserves_unicode_boundaries_and_rejects_invalid_pastes ... ok
test view::tab::file_transfer::tests::confirmation_is_one_fresh_unmodified_key ... ok
test view::tab::file_transfer::tests::editor_add_delete_and_inspect_boundaries ... ok
test projection::tests::selection_rejects_changed_intermediate_row_and_clamps_top_after_resize ... ok
test view::tab::file_transfer::tests::paste_keeps_complete_ordered_paths_and_quotes ... ok
test view::tab::agent_fork::tests::leaving_before_a_fork_result_is_drawn_preserves_the_receipt ... ok
test view::tab::file_transfer::tests::remote_hold_is_remaining_time_and_never_zero_or_late ... ok
test view::tab::file_transfer::tests::sent_prefix_alone_gets_ack_or_unknown ... ok
test view::tab::file_transfer::tests::target_identity_allows_new_buffer_but_not_new_run_or_socket ... ok
test view::tab::git::tests::changing_mode_or_back_invalidates_all_older_reads ... ok
test view::tab::git::tests::diff_scroll_and_control_characters_are_safe ... ok
test view::tab::git::tests::distinct_same_path_rows_and_navigation_are_preserved ... ok
test view::tab::git::tests::enter_then_escape_in_one_batch_clears_unsent_read ... ok
test view::tab::git::tests::history_pan_and_selection_survive_a_diff_round_trip ... ok
test view::tab::git::tests::local_project_invalidation_keeps_diff_back_then_close_and_notice ... ok
test view::tab::git::tests::remote_git_heading_identifies_the_selected_machine ... ok
test view::tab::git::tests::remote_refresh_keeps_the_same_diff_on_ordinary_failure_and_invalidates_on_owner_loss ... ok
test view::tab::git::tests::repository_disappearance_clears_all_cached_content ... ok
test view::tab::git::tests::switching_diff_never_displays_previous_patch_while_loading ... ok
test view::tab::graph::connection_render_tests::both_link_and_fork_connect_to_the_correct_side_after_nodes_are_drawn ... ok
test view::tab::graph::connection_render_tests::vertically_separated_nodes_keep_both_routes_visible_in_final_cells ... ok
test view::tab::graph::connection_render_tests::visible_node_text_keeps_child_counts_and_distinguishes_apps ... ok
test view::tab::graph::forms::tests::add_requires_separate_review_and_freezes_payload ... ok
test view::tab::graph::forms::tests::app_only_tabs_remain_targets_but_apps_never_become_endpoint_choices ... ok
test view::tab::graph::forms::tests::conflict_reads_again_and_preserves_draft_without_resending ... ok
test view::tab::graph::forms::tests::escape_during_add_closes_without_losing_payload_or_late_receipt ... ok
test view::tab::graph::forms::tests::late_update_reply_does_not_fence_current_form_input ... ok
test view::tab::graph::forms::tests::paste_only_edits_text_and_narrow_output_filters_controls ... ok
test view::tab::graph::forms::tests::review_transition_fences_the_tail_of_a_single_batch ... ok
test view::tab::graph::forms::tests::stale_graph_cannot_confirm_mutation ... ok
test view::tab::graph::forms::tests::text_cursor_edits_unicode_without_executing_pasted_enter ... ok
test view::tab::graph::forms::tests::unknown_never_continues_and_partial_requires_explicit_action ... ok
test view::tab::graph::layout::tests::labels_strip_terminal_and_direction_controls_and_clip_wide_characters ... ok
test view::tab::graph::layout::tests::node_and_background_drags_survive_own_redraw_and_never_click_after_motion ... ok
test view::tab::graph::layout::tests::resize_invalidates_gesture_and_extreme_segments_are_clipped ... ok
test view::tab::graph::tests::ids_names_keyboard_and_narrow_screen_are_visible_without_control_injection ... ok
test view::tab::graph::window::tests::mouse_coordinates_are_limited_to_the_window_and_exclude_history ... ok
test view::tab::graph::window::tests::queued_mouse_requires_a_sent_press_and_current_generation ... ok
test view::tab::history::tests::changed_project_cannot_be_restored_by_changing_it_back ... ok
test view::tab::history::tests::display_treats_session_fields_as_text ... ok
test view::tab::history::tests::child_focus_then_explicit_return_to_original_is_not_overwritten ... ok
test view::tab::history::tests::focus_change_then_return_invalidates_the_original_selection ... ok
test view::tab::history::tests::narrow_view_keeps_selected_title_path_tail_and_utc_time ... ok
test view::tab::history::tests::path_pages_distinguish_equal_tails_and_return_to_tail ... ok
test view::tab::history::tests::selection_is_cleared_after_connection_failure ... ok
test view::tab::inbox::tests::details_extend_collisions_ignore_duplicates_and_obey_width ... ok
test view::tab::inbox::tests::identity_reconciliation_retains_selection_across_reordering ... ok
test view::tab::inbox::tests::missing_and_future_occurrence_are_unknown ... ok
test view::tab::inbox::tests::moved_or_replaced_row_clears_selection_without_auto_selecting_another ... ok
test view::tab::inbox::tests::strips_terminal_controls_and_bidi_but_keeps_unicode ... ok
test view::tab::local_workspace::editor::tests::edits_cannot_leave_cursor_inside_new_crlf ... ok
test view::tab::local_workspace::editor::tests::preserves_mixed_line_endings_and_moves_crlf_atomically ... ok
test view::tab::local_workspace::editor::tests::vertical_motion_retains_display_column_across_short_lines ... ok
test view::tab::local_workspace::editor::tests::visible_controls_and_bidi_use_the_rendered_cell_width ... ok
test view::tab::local_workspace::editor::tests::paste_is_atomic_and_preserves_bytes ... ok
test view::tab::local_workspace::files::tests::definitely_not_sent_allows_same_draft_but_unknown_does_not ... ok
test view::tab::local_workspace::files::tests::fresh_read_keeps_original_and_uses_shorter_lease ... ok
test view::tab::local_workspace::files::tests::observed_status_never_moves_backwards_or_changes_document ... ok
test view::tab::local_workspace::files::tests::stale_read_error_cannot_retire_new_read ... ok
test view::tab::local_workspace::files::tests::late_saved_updates_record_but_not_retired_or_changed_draft ... ok
test view::tab::local_workspace::files::tests::unknown_save_requires_status_or_forget_and_never_reuses_document ... ok
test view::tab::local_workspace::project::tests::aba_and_owner_loss_are_permanent_but_old_journal_is_retained ... ok
test view::tab::local_workspace::files::tests::rejected_save_is_distinct_from_unknown_and_preserves_attempt ... ok
test view::tab::local_workspace::project::tests::preflight_rejects_project_generation_or_connection_change ... ok
test view::tab::local_workspace::project::tests::uncertain_remains_unresolved_until_the_same_operation_settles ... ok
test view::tab::local_workspace::render::tests::crlf_is_a_break_but_bare_carriage_return_is_visible ... ok
test view::tab::local_workspace::project::tests::own_generation_change_and_matching_publication_can_be_adopted ... ok
test view::tab::local_workspace::tests::adoption_attempt_is_per_operation_and_rejects_old_completion ... ok
test view::tab::local_workspace::tests::late_saved_does_not_clear_other_owner_or_edited_draft ... ok
test view::tab::local_workspace::project::tests::unknown_does_not_repost_and_generation_fences_journal ... ok
test projection::tests::enforces_frame_transaction_and_combined_retention_limits ... ok
test view::tab::local_workspace::ui::tests::project_confirmation_starts_with_continue_and_never_submits_on_enter ... ok
test view::tab::local_workspace::render::tests::clipped_wide_and_tab_cells_keep_following_columns ... ok
test view::tab::local_workspace::ui::tests::records_cancels_confirm_and_returns_to_stable_screen ... ok
test view::tab::local_workspace::ui::tests::dirty_quit_and_discard_default_to_keep_editing ... ok
test view::tab::local_workspace::ui::tests::search_mode_and_case_are_explicit_and_controls_are_not_query_text ... ok
test view::tab::local_workspace::ui::tests::empty_workspace_name_keeps_short_and_full_id_in_heading ... ok
test view::tab::local_workspace::ui::tests::status_and_forget_are_disabled_during_http_wait ... ok
test view::tab::local_workspace::ui::tests::dirty_quit_confirmation_remains_usable_during_mutation ... ok
test connection::git::tests::unsupported_remote_starts_no_git_or_status_or_project_connection ... ok
test view::tab::local_workspace::files::tests::changed_run_is_rejected_before_scope_between_requests_and_after_reply ... ok
test connection::machine::tests::remote_legacy_http_rejects_before_connecting_to_a ... ok
test projection::tests::large_wire_with_many_valid_spans_draws_within_metadata_budget ... ok
test view::tab::machine::ownership_tests::real_viewer_cursor_respects_the_shared_body_and_rail ... ok
test projection::tests::selection_limit_does_not_allow_a_partial_copy ... ok
test connection::pane_arrangement::tests::http_sends_once_and_preserves_grant ... ok
test view::tab::machine::ownership_tests::file_switch_cancel_send_failure_preserves_typed_unknown_result ... ok
test view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key ... ok
test view::tab::machine::ownership_tests::file_returning_reserves_only_after_restored_frame_ack_and_starts_recheck ... ok
test view::tab::machine::ownership_tests::arrangement_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::ownership_tests::real_viewer_quarantines_the_whole_browse_boundary_read ... ok
test view::tab::machine::ownership_tests::remote_git_capability_gates_open_before_input_is_suspended ... ok
test view::tab::machine::ownership_tests::managed_child_requires_exact_new_run_and_layout_before_display ... ok
test view::tab::machine::ownership_tests::real_viewer_rail_drag_clamps_outside_and_does_not_mix_gestures ... ok
test view::tab::machine::ownership_tests::redisplaying_same_tab_keeps_tab_return_but_changing_scope_clears_it ... ok
test view::tab::machine::ownership_tests::remote_unsupported_git_keeps_same_read_keys_for_the_current_pane ... ok
test view::tab::machine::ownership_tests::file_chunk_and_credit_events_only_write_when_heading_changes ... ok
test view::tab::machine::ownership_tests::tab_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::tests::cancelled_candidate_keeps_disconnected_origin_reason_and_target ... ok
test view::tab::machine::tests::catalog_failure_keeps_local_and_reconnect_distinguishes_offline_from_changed ... ok
test view::tab::machine::ownership_tests::workspace_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::tests::list_follows_cursor_and_filters_control_characters ... ok
test view::tab::machine::ownership_tests::workspace_management_start_quarantines_same_read ... ok
test view::tab::machine::tests::picker_transport_keeps_live_restorable_and_preserves_disconnected_reason ... ok
test view::tab::machine::tests::same_target_from_another_realm_is_not_the_same_clipboard_owner ... ok
test view::tab::machine::tests::unauthorized_while_picking_overrides_live_and_cancel_does_not_restore ... ok
test view::tab::pane_arrangement::tests::phase_transition_drops_same_read_and_replace_requires_single_y ... ok
test view::tab::pane_arrangement::tests::frame_identifies_source_peer_edge_and_scrolls_to_last_of_64 ... ok
test view::tab::pane_arrangement::tests::ratio_uses_nearest_axis_and_draft ... ok
test view::tab::pane_arrangement::tests::replace_n_cancels_even_when_read_contains_other_keys ... ok
test view::tab::machine::ownership_tests::transfer_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::pane_management::tests::close_accepts_only_a_distinct_physical_y_read ... ok
test view::tab::machine::ownership_tests::unsupported_workspace_management_keeps_same_read_keys ... ok
test view::tab::pane_transfer::tests::colliding_ids_show_enlarge_and_block_confirmation_but_allow_cancel ... ok
test view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys ... ok
test view::tab::pane_transfer::tests::confirmation_requires_one_fresh_key_and_rejects_paste ... ok
test view::tab::pane_transfer::tests::kind_transition_discards_tail_and_collision_ids_extend ... ok
test view::tab::pane_transfer::tests::five_rows_show_identity_before_long_names_and_cancel_survives_small_size ... ok
test view::tab::questions::form::tests::form_view_handles_conditions_other_comments_rank_table_and_paste ... ok
test view::tab::questions::form::tests::empty_optional_text_is_omitted_without_dropping_empty_edit_or_showing_condition ... ok
test view::tab::questions::form::tests::long_text_cursor_is_visible_after_edit_and_manual_scroll ... ok
test view::tab::questions::form::tests::focused_choice_rank_and_table_rows_follow_keyboard ... ok
test view::tab::questions::form::tests::optional_empty_multi_is_omitted_and_blank_other_is_rejected ... ok
test view::tab::questions::form::tests::same_read_edits_keep_draft_and_discard_decisions_without_validation ... ok
test view::tab::questions::form::tests::oversize_paste_does_not_modify_draft_and_sets_error ... ok
test view::tab::questions::tests::question_text_wraps_to_cells_and_only_prints_text ... ok
test view::tab::questions::form::tests::tiny_terminal_and_resize_preserve_draft_and_focus ... ok
test view::tab::schedule::tests::delayed_save_and_other_operations_do_not_close_a_new_draft ... ok
test view::tab::schedule::tests::multiline_body_wraps_and_keeps_the_cursor_line_visible ... ok
test view::tab::schedule::tests::delete_confirmation_is_bound_to_selected_id ... ok
test view::tab::schedule::tests::multiline_paste_and_escape_are_local_to_edit ... ok
test view::tab::schedule::tests::save_reply_cannot_close_a_draft_changed_while_saving ... ok
test view::tab::scrollback::tests::owner_distinguishes_realm_socket_scope_run_and_buffer ... ok
test view::tab::tab_management::draft::tests::unicode_editing_rejects_whole_invalid_insert ... ok
test view::tab::tab_management::tests::confirmation_is_explicit_and_labels_cannot_inject_terminal_commands ... ok
test view::tab::tests::ack_waits_for_the_cursor_tail_of_the_same_frame ... ok
test view::tab::tests::frame_queue_allows_another_pane_but_rejects_same_owner_or_pause ... ok
test view::tab::tests::graphics_frame_failure_or_signal_never_acknowledges ... ok
test tty::tests::mouse_interrupted_setting_keeps_restoration_ledger ... ok
test view::tab::tests::history_admission_rejects_queued_run_events ... ok
test view::tab::waiting::tests::same_rank_cannot_select_a_different_live_notice ... ok
test view::tab::workspace_management::tests::confirmation_shows_impact_and_sanitizes_label ... ok
test view::tab::workspace_management::tests::workspace_return_is_scoped_to_the_child_and_focus_races_fail ... ok
test view::tests::an_expired_projection_is_ready_before_the_timer_driver_ticks ... ok
test view::tests::heading_marks_use_the_filtered_visible_width ... ok
test view::tests::pre_ack_rejects_queued_and_unexpected_frames_before_following_invalidation ... ok
test view::tests::resize_during_ack_waits_for_the_same_send_once ... ok
test view::tab::machine::ownership_tests::overlay_return_republishes_current_owner_and_file_chord_reopens_after_input ... ok
test view::tab::machine::ownership_tests::file_reply_wakes_its_own_lane_and_unowned_reply_is_rejected ... ok
test view::tab::machine::ownership_tests::real_viewer_discards_browse_when_the_same_run_changes_buffer ... ok
test view::tab::machine::ownership_tests::real_viewer_preserves_same_read_key_and_mouse_order ... ok
test view::tab::machine::ownership_tests::file_open_witness_returns_after_background_pane_last_ack ... ok
test view::tab::machine::ownership_tests::remote_file_pipeline_waits_for_all_chunk_acks_before_one_commit ... ok
test view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input ... ok
test tty::tests::mouse_unanswered_queries_do_not_start_a_lease ... ok
test projection::tests::copy_and_search_stop_at_their_independent_budgets ... ok
test view::tab::machine::ownership_tests::failed_remote_source_cancels_old_stage_and_keeps_normal_input_usable ... ok
test tty::tests::osc_zero_byte_write_is_not_sent ... ok
test view::tab::tests::graphics_frame_writes_the_tty_tail_before_acknowledging ... ok
test view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output ... ok
test tty::tests::osc_partial_write_is_unknown_and_terminates_the_string ... ok
test view::tab::machine::ownership_tests::file_owner_switch_discards_old_queue_and_resumes_new_pane_input ... ok
test tty::tests::restores_the_actual_tty_after_a_blocked_draw ... ok

test result: ok. 387 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.44s


```

## t3-nc-adoption-v3

[evidence/t3-nc-adoption-v3.json](evidence/t3-nc-adoption-v3.json)、終了101、64.781秒。

```text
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

warning: type `editor::Editor` is more private than the item `view::tab::local_workspace::Draft::editor`
  --> crates/tui/src/view/tab/local_workspace.rs:30:5
   |
30 |     pub editor: Editor,
   |     ^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::Draft::editor` is reachable at visibility `pub(in crate::view::tab)`
   |
note: but type `editor::Editor` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
  --> crates/tui/src/view/tab/local_workspace/editor.rs:28:1
   |
28 | pub(super) struct Editor {
   | ^^^^^^^^^^^^^^^^^^^^^^^^
   = note: `#[warn(private_interfaces)]` on by default

warning: type `project::ProjectRecord` is more private than the item `view::tab::local_workspace::WorkspacePersistent::config`
   --> crates/tui/src/view/tab/local_workspace.rs:127:5
    |
127 |     pub config: Option<project::ProjectRecord>,
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::WorkspacePersistent::config` is reachable at visibility `pub(in crate::view::tab)`
    |
note: but type `project::ProjectRecord` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
   --> crates/tui/src/view/tab/local_workspace/project.rs:48:1
    |
 48 | pub(super) struct ProjectRecord {
    | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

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

warning: methods `project` and `path` are never used
   --> crates/tui/src/view/tab/local_workspace/ui.rs:120:12
    |
 90 | impl Ui {
    | ------- methods in this implementation
...
120 |     pub fn project(&self) -> Option<&str> {
    |            ^^^^^^^
...
123 |     pub fn path(&self) -> &f::RelativePath {
    |            ^^^^

warning: `sodashitsu-tui` (lib test) generated 15 warnings
    Finished `release` profile [optimized] target(s) in 1m 04s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/597e747ed394b600/out/sodashitsu_tui-597e747ed394b600)

running 1 test
test view::tab::local_workspace::tests::adoption_attempt_is_per_operation_and_rejects_old_completion ... FAILED

failures:

---- view::tab::local_workspace::tests::adoption_attempt_is_per_operation_and_rejects_old_completion stdout ----

thread 'view::tab::local_workspace::tests::adoption_attempt_is_per_operation_and_rejects_old_completion' (2808868) panicked at crates/tui/src/view/tab/local_workspace.rs:157:9:
assertion failed: tracker.begin(second)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::local_workspace::tests::adoption_attempt_is_per_operation_and_rejects_old_completion

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 386 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`

```

## t3-nc-adoption-v3-same-positive

[evidence/t3-nc-adoption-v3-same-positive.json](evidence/t3-nc-adoption-v3-same-positive.json)、終了0、0.003秒。

```text

running 1 test
test view::tab::local_workspace::tests::adoption_attempt_is_per_operation_and_rejects_old_completion ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 386 filtered out; finished in 0.00s


```

## t3-normal-build-v3

[evidence/t3-normal-build-v3.json](evidence/t3-normal-build-v3.json)、終了0、230.817秒。

```text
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

warning: type `editor::Editor` is more private than the item `view::tab::local_workspace::Draft::editor`
  --> crates/tui/src/view/tab/local_workspace.rs:30:5
   |
30 |     pub editor: Editor,
   |     ^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::Draft::editor` is reachable at visibility `pub(in crate::view::tab)`
   |
note: but type `editor::Editor` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
  --> crates/tui/src/view/tab/local_workspace/editor.rs:28:1
   |
28 | pub(super) struct Editor {
   | ^^^^^^^^^^^^^^^^^^^^^^^^
   = note: `#[warn(private_interfaces)]` on by default

warning: type `ProjectRecord` is more private than the item `WorkspacePersistent::config`
   --> crates/tui/src/view/tab/local_workspace.rs:127:5
    |
127 |     pub config: Option<project::ProjectRecord>,
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ field `WorkspacePersistent::config` is reachable at visibility `pub(in crate::view::tab)`
    |
note: but type `ProjectRecord` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
   --> crates/tui/src/view/tab/local_workspace/project.rs:48:1
    |
 48 | pub(super) struct ProjectRecord {
    | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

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

warning: function `write_frame` is never used
   --> crates/tui/src/file_source.rs:192:4
    |
192 | fn write_frame<T: Serialize>(out: &mut impl Write, value: &T) -> io::Result<()> {
    |    ^^^^^^^^^^^

warning: function `pane_body` is never used
   --> crates/tui/src/screen.rs:281:15
    |
281 | pub(crate) fn pane_body(
    |               ^^^^^^^^^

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

warning: method `cursor` is never used
  --> crates/tui/src/view/tab/local_workspace/editor.rs:55:19
   |
35 | impl Editor {
   | ----------- method in this implementation
...
55 |     pub(super) fn cursor(&self) -> usize {
   |                   ^^^^^^

warning: field `0` is never read
   --> crates/tui/src/view/tab/local_workspace/files.rs:202:14
    |
202 |     Rejected(String),
    |     -------- ^^^^^^
    |     |
    |     field in this variant
    |
    = note: `SaveFinish` has a derived impl for the trait `Debug`, but this is intentionally ignored during dead code analysis
help: consider changing the field to be of unit type to suppress this warning while preserving the field numbering, or remove the field
    |
202 -     Rejected(String),
202 +     Rejected(()),
    |

warning: methods `project` and `path` are never used
   --> crates/tui/src/view/tab/local_workspace/ui.rs:120:12
    |
 90 | impl Ui {
    | ------- methods in this implementation
...
120 |     pub fn project(&self) -> Option<&str> {
    |            ^^^^^^^
...
123 |     pub fn path(&self) -> &f::RelativePath {
    |            ^^^^

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
warning: unused import: `OriginHints`
 --> crates/server/src/runtime/panes/pane_management.rs:7:43
  |
7 |     CloseImpact, ClosePlan, DisplayedRun, OriginHints, PaneLabelCheck,
  |                                           ^^^^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-tui` (lib) generated 19 warnings
warning: use of deprecated method `std::sync::atomic::Atomic::<usize>::fetch_update`: renamed to `try_update` for consistency
   --> crates/server/src/runtime/terminal_files/opener.rs:117:14
    |
117 |             .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
    |              ^^^^^^^^^^^^
    |
    = note: `#[warn(deprecated)]` on by default
help: replace the use of the deprecated method
    |
117 -             .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
117 +             .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
    |

warning: method `stop` is never used
   --> crates/server/src/runtime/dropped_files/ingress.rs:293:31
    |
280 | impl StreamingSave {
    | ------------------ method in this implementation
...
293 |     pub(in crate::runtime) fn stop(&self) -> Stop {
    |                               ^^^^
    |
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: field `candidate` is never read
  --> crates/server/src/runtime/terminal_files/mod.rs:48:5
   |
45 | struct Record {
   |        ------ field in this struct
...
48 |     candidate: Candidate,
   |     ^^^^^^^^^

warning: `sodashitsu-server` (lib) generated 4 warnings (run `cargo fix --lib -p sodashitsu-server` to apply 2 suggestions)
    Finished `release` profile [optimized] target(s) in 3m 50s

```

## t3-actual-tui-basic-v4

[evidence/t3-actual-tui-basic-v4.json](evidence/t3-actual-tui-basic-v4.json)、終了0、7.939秒。

```text
READY initial pane_ack request {'pane_id': 'c86fb8f6-bda9-4720-9c40-f0ec9d3c11ab', 'run_id': 'c9bfdf94-525e-4be1-857e-750659424cf5', 'sequence': '1'}
READY raw PTY fence received GIT_READY_e170d59ba9a448a08d23cc82728a76fb baseline bytes 42
normal both TUI local files edit/save/records/PTY-return basics passed

```

## t3-actual-tui-project-v3

[evidence/t3-actual-tui-project-v3.json](evidence/t3-actual-tui-project-v3.json)、終了1、25.487秒。

```text
READY initial pane_ack request {'pane_id': 'f4f37707-1ae8-42a8-a053-37b6592c47c2', 'run_id': '385a05e5-1150-4afd-88c5-364eeadf6997', 'sequence': '1'}
READY raw PTY fence received GIT_READY_3fc67ffb539a40e1bc73e2a4aa44dcaa baseline bytes 42
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/tui-project-search-v2.py", line 43, in <module>
    if __name__=='__main__':run(str(Path(sys.argv[1]).resolve()),sys.argv[2])
                            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/tui-project-search-v2.py", line 38, in run
    offset=len(tty.data);send(tty,b'\x1b',log);normal(tty,pane,log,'normal-return',after=offset);fence(tty,receipt,log,'ready-return')
                                               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py", line 17, in normal
    return frame(tty, 'input ' + pane[:8], log, name, after=after,
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: normal-return: 'input f4f37707' absent from completed screen: ['Local workspace', '3c786520 3c786520-dcad-40ab-ada4-4f8d6366c475  | (no project) | ', '> sample.txt', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', 'Project confirmed', 'Enter open  / search  o path  p project  Esc back  Ctrl+R records']

```

## T3 v4 — 旧対象の一覧と戻り先の退役

PJ解除後に旧一覧へ戻る実TTY不具合を修正。read権限と同時にrows/各戻り先を退役する。T3 taskcheckは上限2回を実施済みであり、この差分はcrossとfresh finalへ引き継ぐ。1877入力のSHA/mode凍結は実TTY完了後も一致。`cargo fmt -- --check`終了0。

### t3-unit-v4

[evidence/t3-unit-v4.json](evidence/t3-unit-v4.json)、終了0、69.168秒。

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-tui --lib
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

warning: type `editor::Editor` is more private than the item `view::tab::local_workspace::Draft::editor`
  --> crates/tui/src/view/tab/local_workspace.rs:30:5
   |
30 |     pub editor: Editor,
   |     ^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::Draft::editor` is reachable at visibility `pub(in crate::view::tab)`
   |
note: but type `editor::Editor` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
  --> crates/tui/src/view/tab/local_workspace/editor.rs:28:1
   |
28 | pub(super) struct Editor {
   | ^^^^^^^^^^^^^^^^^^^^^^^^
   = note: `#[warn(private_interfaces)]` on by default

warning: type `project::ProjectRecord` is more private than the item `view::tab::local_workspace::WorkspacePersistent::config`
   --> crates/tui/src/view/tab/local_workspace.rs:127:5
    |
127 |     pub config: Option<project::ProjectRecord>,
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::WorkspacePersistent::config` is reachable at visibility `pub(in crate::view::tab)`
    |
note: but type `project::ProjectRecord` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
   --> crates/tui/src/view/tab/local_workspace/project.rs:48:1
    |
 48 | pub(super) struct ProjectRecord {
    | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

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

warning: `sodashitsu-tui` (lib test) generated 15 warnings
    Finished `release` profile [optimized] target(s) in 1m 06s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/597e747ed394b600/out/sodashitsu_tui-597e747ed394b600)

running 388 tests
test clipboard::tests::chooses_the_supported_mime_in_preference_order ... ok
test clipboard::tests::builds_the_wayland_commands_from_fixed_arguments ... ok
test clipboard::tests::requires_one_named_seat_from_the_compositor ... ok
test clipboard::tests::selects_the_declared_local_session_and_excludes_ssh_and_wsl ... ok
test connection::clipboard::tests::accepts_only_a_bounded_absolute_image_path_in_the_uploaded_format ... ok
test connection::dropped_file::tests::body_reports_premature_source_close_and_requires_credit ... ok
test connection::dropped_file::tests::lane_bounds_inflight_chunks_and_cancel ... ok
test connection::dropped_file::tests::retired_ids_are_consumed_without_reopening_lane_and_offsets_are_exact ... ok
test connection::dropped_file::tests::commit_receipt_loss_and_auth_change_keep_save_uncertain ... ok
test connection::dropped_file::tests::saved_path_requires_current_managed_directory_and_safe_name ... ok
test connection::git::tests::run_identity_and_unavailable_errors_fail_closed ... ok
test connection::git::tests::scoped_errors_distinguish_confirmed_loss_from_unavailable ... ok
test connection::git::tests::post_rejects_invalid_content_type_and_declared_oversize ... ok
test connection::local_workspace::tests::config_mismatched_operation_id_is_not_sent ... ok
test connection::git::tests::four_public_git_reads_send_scoped_correlated_bodies ... ok
test connection::git::tests::scoped_git_routes_pin_physical_connection_and_keep_body ... ok
test connection::local_workspace::tests::only_known_status_and_code_pairs_are_rejections ... ok
test connection::git::tests::scoped_status_checks_run_and_pane_identity ... ok
test connection::local_workspace::tests::response_headers_must_be_single_json_and_bounded ... ok
test connection::git::tests::status_404_is_not_a_stopped_pane_and_cancel_drops_the_socket ... ok
test connection::machine::tests::catalog_rejects_duplicate_rows_and_noncanonical_ids ... ok
test connection::machine::tests::only_enabled_online_rows_produce_expected_physical_binding ... ok
test connection::machine::tests::scope_rejects_each_changed_identity_and_invalid_capabilities ... ok
test connection::machine::tests::owned_http_body_limit_and_cancel_drop_the_unix_stream ... ok
test connection::git::tests::scoped_post_preserves_error_codes_and_bounds_streamed_body ... ok
test connection::pane_arrangement::tests::begin_checks_owner_and_stopped_selection_with_other_live_run ... ok
test connection::pane_management::tests::before_requires_the_original_layout_selection_and_runs ... ok
test connection::pane_management::tests::strict_status_shape_operation_and_timeout_classification ... ok
test connection::local_workspace::tests::numeric_loopback_uses_cookie_and_rejects_wrong_read_path_and_hash ... ok
test connection::local_workspace::tests::saved_receipt_must_match_document_and_sent_text ... ok
test connection::schedules::tests::revisions_reject_stale_snapshots_but_new_connections_start_fresh ... ok
test connection::pane_transfer::tests::begun_rejects_duplicate_workspaces_and_long_labels ... ok
test connection::tab::graph::tests::late_older_attempt_or_phase_cannot_replace_confirmed_receipt ... ok
test connection::git::tests::envelopes_and_payloads_are_correlated_and_bounded ... ok
test connection::pane_transfer::tests::malformed_and_wrong_operation_are_unknown ... ok
test connection::tab::questions::tests::replies_with_presentation_and_repeated_list_ids_are_rejected ... ok
test clipboard::tests::reaps_a_real_helper_before_returning_from_cancel ... ok
test connection::pane_arrangement::tests::prepare_checks_runs_no_change_and_replace_hidden_live ... ok
test connection::pane_arrangement::tests::rejects_wrong_status_operation_and_unsorted_runs ... ok
test connection::pane_transfer::tests::prepared_binds_owner_destination_reserved_and_selected_run ... ok
test connection::schedules::tests::only_a_valid_current_error_is_an_explicit_rejection ... ok
test connection::tab::graph::tests::timed_out_form_request_still_drains_its_late_reply ... ok
test connection::tab::graph::tests::watch_coalesces_and_discards_a_read_older_than_the_notification ... ok
test connection::tab::inbox::sort_tests::occurred_time_descending_then_uuid_and_unknown_last ... ok
test connection::tab::inbox::tests::closing_pending_then_reopening_ignores_both_old_replies_and_old_events ... ok
test connection::schedules::tests::timestamps_preserve_original_and_resolve_offsets_and_dst ... ok
test connection::tab::tests::an_exact_terminal_is_located_in_its_workspace_even_when_not_active ... ok
test connection::tab::inbox::tests::unsubscribe_ack_requires_exact_matching_watch_and_a_success_result ... ok
test connection::tab::tests::input_and_control_replies_do_not_consume_one_another ... ok
test connection::tab::inbox::tests::malformed_initial_and_active_events_are_not_empty_success ... ok
test connection::tab::tests::input_requires_the_acknowledged_target_and_run ... ok
test connection::tab::tests::label_metadata_does_not_change_selection_proof ... ok
test connection::tab::questions::tests::changes_during_a_read_refresh_the_list_before_presenting ... ok
test connection::tab::tests::restore_empty_and_changed_run_require_explicit_selection ... ok
test connection::tab::questions::tests::current_id_and_origin_are_required_and_response_is_sent_once ... ok
test connection::tab::tests::tab_selection_uses_the_current_workspaces_order_and_wraps ... ok
test connection::tab::tests::pane_candidate_does_not_replace_original_run_proof ... ok
test connection::tab::waiting::tests::waiting_subscribes_once_and_ignores_another_watch_and_older_snapshots ... ok
test connection::tab_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::tab_management::tests::response_requires_status_and_operation_to_match ... ok
test connection::tab::tests::one_packet_header_borrows_event_and_identity_without_choosing_a_frame_target_early ... ok
test connection::tab::tests::unrelated_tabs_do_not_rebind_the_selected_geometry ... ok
test connection::tab::tests::workspace_choices_use_the_rendered_order_and_keep_the_shown_identity ... ok
test connection::tab::waiting::decisions::tests::an_early_snapshot_after_timeout_cannot_release_the_write ... ok
test connection::tab::tests::arrangement_candidate_can_verify_before_paint_without_replacing_expected_run ... ok
test connection::tests::endpoint_accepts_only_a_numeric_loopback_origin_with_a_port ... ok
test connection::tab::waiting::decisions::tests::an_explicit_failure_waits_for_a_read_and_a_replacement_can_stay_blocked ... ok
test connection::tests::input_reply_requires_the_exact_request_and_accepted_bytes ... ok
test connection::tab::waiting::decisions::tests::receipt_and_publication_must_both_arrive_in_either_order ... ok
test connection::pane_management::tests::real_pane_http_preserves_grant_and_nullable_and_bounds_response ... ok
test connection::tests::response_requires_the_current_request_and_does_not_print_peer_messages ... ok
test connection::tab::waiting::tests::labels_cover_all_workspaces_and_track_membership_changes ... ok
test connection::tab::questions::tests::invalid_input_retains_current_question_and_unknown_outcome_clears_it ... ok
test connection::workspace_management::tests::strict_context_and_result_classification ... ok
test connection::tab::tests::retired_file_reply_does_not_steal_input_or_frames_on_real_socket ... ok
test file_source::tests::framed_protocol_handles_short_reads_and_limits ... ok
test connection::workspace_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test file_source::tests::invalid_start_does_not_occupy_source_slot ... ok
test connection::pane_arrangement::tests::http_accepts_large_valid_reply_and_rejects_above_128k ... ok
test graphics::tests::ancillary_and_indexed_transparency_are_decoded_without_metadata ... ok
test graphics::tests::charges_are_shared_and_released_with_last_owner ... ok
test graphics::tests::kitty_chunks_are_bounded_and_place_below_text ... ok
test graphics::tests::png_decode_rejects_trailing_bytes_and_preserves_alpha ... ok
test connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit ... ok
test graphics::tests::sixel_respects_pixel_bounds_and_transparency ... ok
test input::extended::tests::workspace_search_controls_match_plain_and_csi_u_keys ... ok
test file_source::tests::source_pins_inode_and_checks_empty_and_last_block ... ok
test input::scrollback::tests::sgr_is_bounded_and_retains_epoch ... ok
test input::scrollback::tests::encodes_only_supported_tracking_and_coordinate_ranges ... ok
test input::tests::a_local_prefix_has_a_deadline_even_without_another_key ... ok
test graphics::tests::sixel_work_limit_applies_across_images ... ok
test input::tests::all_lowercase_bracket_text_survives_a_stale_escape_probe ... ok
test input::tests::an_oversized_unconfirmed_string_releases_the_ordinary_bytes ... ok
test input::tests::an_unconfirmed_control_probe_releases_new_typing_and_keeps_local_quit ... ok
test input::tests::an_ambiguous_escape_probe_does_not_consume_new_bracket_text ... ok
test input::tests::another_typing_fragment_cannot_extend_the_ambiguous_control_deadline ... ok
test input::tests::a_split_paste_opener_or_utf8_key_is_unfinished_input ... ok
test input::tests::committed_text_control_keys_and_utf8_survive_split_reads ... ok
test input::tests::cycles_only_for_active_prefix_keys_and_discards_a_started_old_paste ... ok
test input::tests::an_incomplete_csi_from_before_activation_keeps_later_plain_text ... ok
test input::tests::each_partial_paste_start_remains_blocked_at_activation_even_after_timeout ... ok
test file_source::tests::source_recheck_rejects_change_and_non_regular ... ok
test input::tests::encoding_uses_the_committed_pane_modes_and_a_single_paste_request ... ok
test input::tests::delayed_reports_never_turn_into_pane_keys ... ok
test input::tests::delayed_paste_keeps_the_original_eligibility_and_its_body_boundary ... ok
test input::tests::extended_characters_started_before_activation_are_discarded_as_units ... ok
test input::tests::extended_characters_drop_invalid_formats_and_do_not_copy_response_bytes ... ok
test input::tests::even_the_two_byte_csi_introducer_can_hold_a_late_reply ... ok
test input::tests::fragmented_terminal_string_replies_are_consumed_through_the_terminator ... ok
test input::tests::graph_window_extended_commands_are_not_folded_into_terminal_keys ... ok
test input::tests::incomplete_keys_and_paste_from_before_the_first_paint_are_not_replayed ... ok
test input::tests::extended_characters_use_ordinary_terminal_bytes_at_every_split ... ok
test input::tests::split_malformed_extended_input_is_discarded_before_the_next_key ... ok
test input::tests::split_sgr_uses_the_epoch_at_its_first_escape ... ok
test input::tests::stale_escape_leaves_unrecognized_string_introducers_as_typing ... ok
test input::tests::extended_local_chords_use_the_original_modifiers_and_input_boundary ... ok
test input::tests::only_live_unwrapped_control_v_is_a_clipboard_request ... ok
test input::tests::string_reports_keep_every_split_across_activation ... ok
test input::tests::ordinary_cursor_and_status_reports_are_not_keys ... ok
test input::tests::tab_management_overlay_escape_and_paste_remain_distinct ... ok
test input::tests::overlong_terminal_replies_discard_their_tails_without_buffering ... ok
test input::tests::timing_out_an_activation_probe_preserves_a_split_utf8_character ... ok
test input::tests::waits_for_escape_and_sequences_then_routes_only_keys ... ok
test input::tests::oversized_paste_discards_the_entire_body_and_recovers_once ... ok
test input::tests::paste_is_literal_even_across_a_split_end_marker ... ok
test interactive::tests::a_painted_stopped_tab_enables_only_local_navigation ... ok
test input::tests::real_string_reports_can_still_complete_after_activation_in_separate_reads ... ok
test input::tests::malformed_paste_has_no_transferable_body ... ok
test interactive::tests::arrangement_chord_and_replace_confirmation_require_distinct_reads ... ok
test interactive::tests::an_unfinished_outer_paste_is_not_an_idle_input ... ok
test interactive::tests::file_ack_and_rejection_release_reservation_unknown_discards_old_queue ... ok
test interactive::tests::batch_preserves_key_mouse_and_release_order_and_old_mouse_bytes ... ok
test interactive::tests::file_chord_preserves_prior_read_and_reservation_orders_later_input ... ok
test interactive::tests::cancelling_reserved_file_preserves_only_queued_normal_input ... ok
test interactive::tests::fills_the_byte_limit_without_truncating_or_merging_pastes ... ok
test interactive::tests::focus_direction_requires_a_running_workspace_view_and_unmodified_keys ... ok
test interactive::tests::batch_keeps_first_boundary_candidates_in_order ... ok
test interactive::tests::fork_modal_consumes_only_a_fresh_confirm_or_cancel_and_never_pastes ... ok
test interactive::tests::git_overlay_quarantines_paste_mouse_and_preexisting_input ... ok
test interactive::tests::fixed_pane_chord_notifies_and_preserves_same_read_input ... ok
test interactive::tests::graph_extended_entry_and_tag_keys_preserve_modifiers ... ok
test interactive::tests::graph_overlay_quarantines_existing_input_and_routes_paste_locally ... ok
test interactive::tests::graph_window_keeps_split_paste_and_close_in_the_window_batch ... ok
test interactive::tests::clipboard_reserves_its_position_and_releases_unused_capacity ... ok
test interactive::tests::history_overlay_routes_keys_and_never_pastes_into_pane ... ok
test interactive::tests::local_workspace_open_and_modal_keys_are_isolated ... ok
test interactive::tests::machine_reopen_rejects_backlog_and_keeps_fresh_disconnected_controls ... ok
test interactive::tests::machine_open_discards_the_whole_read_and_partial_paste ... ok
test interactive::tests::machine_reopen_requires_both_chord_bytes_to_be_eligible ... ok
test interactive::tests::machine_picker_and_disconnected_keep_cancel_open_and_quit_local ... ok
test interactive::tests::mouse_budget_counts_in_flight_and_only_coalesces_adjacent_matching_moves ... ok
test interactive::tests::only_a_painted_workspace_tab_accepts_the_zoom_chord ... ok
test interactive::tests::graph_extended_printable_keys_are_local_form_input ... ok
test interactive::tests::only_enabled_ready_input_routes_unmodified_tab_navigation_keys ... ok
test interactive::tests::opening_gate_discards_keys_but_keeps_quit_and_cancel ... ok
test interactive::tests::ownership_switch_clears_opening_gate_and_new_input_works ... ok
test connection::tab::graph::tests::obsolete_large_read_results_are_evicted_before_mutation_results ... ok
test interactive::tests::machine_open_quarantines_partial_paste_and_utf8_across_reads ... ok
test interactive::tests::pane_chord_and_confirmation_batches_are_distinct ... ok
test interactive::tests::schedule_overlay_keeps_keys_and_multiline_paste_out_of_pane ... ok
test interactive::tests::selection_pause_preserves_working_capacity_and_discards_queued_input ... ok
test interactive::tests::question_form_batches_keys_and_pastes_and_drops_pre_paint_bytes ... ok
test interactive::tests::question_form_extended_text_and_edit_keys_are_delivered_without_alt_or_meta ... ok
test interactive::tests::splits_require_a_painted_workspace_tab_and_unmodified_direction_keys ... ok
test interactive::tests::question_form_redraw_preserves_edits_and_marks_old_decisions ... ok
test interactive::tests::tab_management_chords_reach_fixed_and_stopped_tabs ... ok
test interactive::tests::question_form_stale_escape_and_split_extended_key_stay_stale ... ok
test interactive::tests::question_keys_use_the_painted_overlay_and_reject_modified_enter ... ok
test interactive::tests::tab_management_overlays_consume_keys_pastes_and_cancel ... ok
test navigation::tests::directional_neighbours_use_the_closest_matching_split_and_first_running_leaf ... ok
test interactive::tests::question_form_long_utf8_paste_across_reads_is_bounded ... ok
test interactive::tests::waiting_list_uses_the_existing_hotkey_and_a_separate_input_boundary ... ok
test navigation::tests::uses_the_split_order_and_skips_apps_in_the_current_tab ... ok
test interactive::tests::queues_at_most_one_active_request_and_bounds_pending_jobs ... ok
test interactive::tests::worktree_branch_editor_preserves_key_order_and_consumes_bracketed_paste ... ok
test interactive::tests::workspace_picker_consumes_only_local_keys_after_it_is_displayed ... ok
test projection::tests::an_already_classified_frame_still_checks_its_tag_and_complete_transaction ... ok
test interactive::tests::local_workspace_split_paste_and_extended_keys_are_local_and_bounded ... ok
test projection::tests::graphics_plan_requires_complete_visible_cells_and_preserves_wide_text ... ok
test projection::tests::graphics_plan_uses_active_buffer_and_excludes_history ... ok
test projection::tests::copy_distinguishes_padding_real_space_and_combining_glyphs ... ok
test projection::tests::native_trailing_tab_is_trimmed_for_copy_search_and_line_end ... ok
test projection::tests::scrollback_selection_copy_wrap_unicode_search_and_stale_keys ... ok
test projection::tests::rejects_wrong_run_incomplete_and_unsafe_rows_before_publishing ... ok
test projection::tests::preserves_combining_marks_on_a_producer_tab_and_rejects_extra_base_glyphs ... ok
test projection::tests::commits_current_producer_rows_and_reuses_only_referenced_delta_rows ... ok
test projection::tests::current_row_metadata_is_required_and_consistent ... ok
test projection::tests::browse_geometry_uses_same_rows_for_hits_and_graphics ... ok
test projection::tests::metadata_exhaustion_keeps_text_and_later_graphics_recover ... ok
test file_source::tests::host_poll_reply_retains_partial_header_and_body_across_cancellation ... ok
test projection::tests::compact_row_keys_preserve_the_exact_spelling_and_support_other_text_keys ... ok
test projection::tests::native_commit_ignores_optional_graphics_and_paints_text ... ok
test projection::tests::search_repeats_in_both_directions_and_wraps ... ok
test projection::tests::search_wraps_back_to_a_single_match ... ok
test tab_layout::tests::splits_nested_axes_with_the_existing_rounding_and_keeps_one_global_header ... ok
test tab_layout::tests::zoom_uses_the_entire_grid_and_tiny_regions_never_underflow ... ok
test tty::tests::an_incomplete_cursor_reply_does_not_consume_the_quit_prefix ... ok
test tty::tests::capability_evidence_is_bounded_and_exact ... ok
test projection::tests::invalid_or_missing_graphics_does_not_discard_text_commit ... ok
test projection::tests::invalid_reused_width_and_repeated_keys_leave_the_previous_snapshot_available ... ok
test tty::tests::aborted_frame_ledger_retains_only_targeted_cleanup ... ok
test projection::tests::tab_cursor_maps_into_the_visible_region_and_respects_hidden_or_clipped_cells ... ok
test projection::tests::tab_pane_paints_only_its_assigned_cells_and_clips_a_wide_edge ... ok
test tty::tests::image_candidates_require_explicit_sixel_and_no_multiplexer ... ok
test tty::tests::kitty_probe_is_a_decodable_png ... ok
test tty::tests::mode_queries_ignore_partial_and_unrelated_input ... ok
test projection::tests::missing_graphics_clears_previously_drawable_image ... ok
test projection::tests::selection_rejects_changed_intermediate_row_and_clamps_top_after_resize ... ok
test projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe ... ok
test tty::tests::mouse_replies_keep_unsupported_and_permanent_states_distinct ... ok
test tty::tests::mouse_mismatched_verification_rolls_back_and_checks_previous_modes ... ok
test tty::tests::mouse_permanent_conflict_never_changes_the_terminal ... ok
test projection::tests::graphics_browse_horizontal_clip_uses_source_and_destination_columns ... ok
test tty::tests::contradictory_mouse_replies_fall_back_or_roll_back ... ok
test tty::tests::mouse_lease_restores_exclusive_tracking_and_encoding ... ok
test projection::tests::uses_the_active_buffer_and_keeps_the_cursor_in_a_short_viewport ... ok
test projection::tests::unchanged_graphics_reuses_current_asset_and_bad_png_keeps_only_marker ... ok
test tty::tests::osc_copy_survives_caller_cancellation_before_restore ... ok
test projection::tests::decodes_the_event_independently_of_order_without_relaxing_the_object_format ... ok
test tty::tests::pane_image_candidates_respect_other_panes_ownership ... ok
test tty::tests::resize_discards_stale_replies_even_if_grid_returns_and_timeout_is_final ... ok
test tty::tests::resize_reports_inside_a_paste_started_before_capability_are_ignored ... ok
test view::tab::agent_fork::notice::tests::notice_result_and_reason_precede_the_long_checkout_path ... ok
test view::tab::agent_fork::tests::exiting_retires_the_notice_before_waiting_for_the_clipboard ... ok
test view::tab::agent_fork::tests::leaving_before_a_fork_result_is_drawn_preserves_the_receipt ... ok
test view::tab::agent_fork::worktree::tests::path_on_exit_is_escaped_and_branch_view_does_not_split_a_character ... ok
test view::tab::file_transfer::tests::paste_keeps_complete_ordered_paths_and_quotes ... ok
test view::tab::file_transfer::tests::remote_hold_is_remaining_time_and_never_zero_or_late ... ok
test view::tab::agent_fork::branch::tests::branch_editing_preserves_unicode_boundaries_and_rejects_invalid_pastes ... ok
test view::tab::file_transfer::tests::sent_prefix_alone_gets_ack_or_unknown ... ok
test view::tab::git::tests::changing_mode_or_back_invalidates_all_older_reads ... ok
test view::tab::file_transfer::tests::editor_add_delete_and_inspect_boundaries ... ok
test view::tab::file_transfer::tests::confirmation_is_one_fresh_unmodified_key ... ok
test view::tab::git::tests::diff_scroll_and_control_characters_are_safe ... ok
test view::tab::file_transfer::tests::target_identity_allows_new_buffer_but_not_new_run_or_socket ... ok
test view::tab::git::tests::distinct_same_path_rows_and_navigation_are_preserved ... ok
test view::tab::git::tests::enter_then_escape_in_one_batch_clears_unsent_read ... ok
test view::tab::git::tests::history_pan_and_selection_survive_a_diff_round_trip ... ok
test view::tab::git::tests::local_project_invalidation_keeps_diff_back_then_close_and_notice ... ok
test view::tab::git::tests::remote_git_heading_identifies_the_selected_machine ... ok
test view::tab::git::tests::remote_refresh_keeps_the_same_diff_on_ordinary_failure_and_invalidates_on_owner_loss ... ok
test view::tab::git::tests::repository_disappearance_clears_all_cached_content ... ok
test view::tab::git::tests::switching_diff_never_displays_previous_patch_while_loading ... ok
test view::tab::graph::connection_render_tests::both_link_and_fork_connect_to_the_correct_side_after_nodes_are_drawn ... ok
test view::tab::graph::connection_render_tests::vertically_separated_nodes_keep_both_routes_visible_in_final_cells ... ok
test connection::git::tests::unsupported_remote_starts_no_git_or_status_or_project_connection ... ok
test view::tab::graph::connection_render_tests::visible_node_text_keeps_child_counts_and_distinguishes_apps ... ok
test view::tab::graph::forms::tests::add_requires_separate_review_and_freezes_payload ... ok
test view::tab::graph::forms::tests::app_only_tabs_remain_targets_but_apps_never_become_endpoint_choices ... ok
test view::tab::graph::forms::tests::conflict_reads_again_and_preserves_draft_without_resending ... ok
test view::tab::graph::forms::tests::escape_during_add_closes_without_losing_payload_or_late_receipt ... ok
test connection::machine::tests::remote_legacy_http_rejects_before_connecting_to_a ... ok
test view::tab::graph::forms::tests::late_update_reply_does_not_fence_current_form_input ... ok
test view::tab::graph::forms::tests::paste_only_edits_text_and_narrow_output_filters_controls ... ok
test view::tab::graph::forms::tests::review_transition_fences_the_tail_of_a_single_batch ... ok
test view::tab::graph::forms::tests::stale_graph_cannot_confirm_mutation ... ok
test view::tab::graph::forms::tests::text_cursor_edits_unicode_without_executing_pasted_enter ... ok
test view::tab::graph::forms::tests::unknown_never_continues_and_partial_requires_explicit_action ... ok
test view::tab::graph::layout::tests::labels_strip_terminal_and_direction_controls_and_clip_wide_characters ... ok
test view::tab::graph::layout::tests::node_and_background_drags_survive_own_redraw_and_never_click_after_motion ... ok
test view::tab::graph::layout::tests::resize_invalidates_gesture_and_extreme_segments_are_clipped ... ok
test view::tab::graph::tests::ids_names_keyboard_and_narrow_screen_are_visible_without_control_injection ... ok
test view::tab::graph::window::tests::mouse_coordinates_are_limited_to_the_window_and_exclude_history ... ok
test view::tab::graph::window::tests::queued_mouse_requires_a_sent_press_and_current_generation ... ok
test view::tab::history::tests::changed_project_cannot_be_restored_by_changing_it_back ... ok
test view::tab::history::tests::display_treats_session_fields_as_text ... ok
test view::tab::history::tests::focus_change_then_return_invalidates_the_original_selection ... ok
test view::tab::history::tests::path_pages_distinguish_equal_tails_and_return_to_tail ... ok
test view::tab::history::tests::child_focus_then_explicit_return_to_original_is_not_overwritten ... ok
test view::tab::history::tests::narrow_view_keeps_selected_title_path_tail_and_utc_time ... ok
test view::tab::history::tests::selection_is_cleared_after_connection_failure ... ok
test view::tab::inbox::tests::details_extend_collisions_ignore_duplicates_and_obey_width ... ok
test view::tab::inbox::tests::identity_reconciliation_retains_selection_across_reordering ... ok
test view::tab::inbox::tests::missing_and_future_occurrence_are_unknown ... ok
test view::tab::inbox::tests::moved_or_replaced_row_clears_selection_without_auto_selecting_another ... ok
test view::tab::inbox::tests::strips_terminal_controls_and_bidi_but_keeps_unicode ... ok
test view::tab::local_workspace::editor::tests::edits_cannot_leave_cursor_inside_new_crlf ... ok
test view::tab::local_workspace::editor::tests::preserves_mixed_line_endings_and_moves_crlf_atomically ... ok
test view::tab::local_workspace::editor::tests::paste_is_atomic_and_preserves_bytes ... ok
test view::tab::local_workspace::editor::tests::vertical_motion_retains_display_column_across_short_lines ... ok
test view::tab::local_workspace::editor::tests::visible_controls_and_bidi_use_the_rendered_cell_width ... ok
test view::tab::local_workspace::files::tests::definitely_not_sent_allows_same_draft_but_unknown_does_not ... ok
test view::tab::local_workspace::files::tests::fresh_read_keeps_original_and_uses_shorter_lease ... ok
test view::tab::local_workspace::files::tests::late_saved_updates_record_but_not_retired_or_changed_draft ... ok
test view::tab::local_workspace::files::tests::observed_status_never_moves_backwards_or_changes_document ... ok
test view::tab::local_workspace::files::tests::rejected_save_is_distinct_from_unknown_and_preserves_attempt ... ok
test projection::tests::enforces_frame_transaction_and_combined_retention_limits ... ok
test view::tab::local_workspace::files::tests::stale_read_error_cannot_retire_new_read ... ok
test view::tab::local_workspace::files::tests::unknown_save_requires_status_or_forget_and_never_reuses_document ... ok
test view::tab::local_workspace::project::tests::aba_and_owner_loss_are_permanent_but_old_journal_is_retained ... ok
test view::tab::local_workspace::project::tests::own_generation_change_and_matching_publication_can_be_adopted ... ok
test view::tab::local_workspace::project::tests::preflight_rejects_project_generation_or_connection_change ... ok
test view::tab::local_workspace::project::tests::uncertain_remains_unresolved_until_the_same_operation_settles ... ok
test view::tab::local_workspace::project::tests::unknown_does_not_repost_and_generation_fences_journal ... ok
test view::tab::local_workspace::render::tests::clipped_wide_and_tab_cells_keep_following_columns ... ok
test view::tab::local_workspace::render::tests::crlf_is_a_break_but_bare_carriage_return_is_visible ... ok
test view::tab::local_workspace::tests::adoption_attempt_is_per_operation_and_rejects_old_completion ... ok
test view::tab::local_workspace::ui::tests::dirty_quit_confirmation_remains_usable_during_mutation ... ok
test view::tab::local_workspace::tests::late_saved_does_not_clear_other_owner_or_edited_draft ... ok
test view::tab::local_workspace::ui::tests::empty_workspace_name_keeps_short_and_full_id_in_heading ... ok
test view::tab::local_workspace::files::tests::changed_run_is_rejected_before_scope_between_requests_and_after_reply ... ok
test view::tab::local_workspace::ui::tests::dirty_quit_and_discard_default_to_keep_editing ... ok
test view::tab::local_workspace::ui::tests::invalidation_retires_old_listing_and_project_return ... ok
test view::tab::local_workspace::ui::tests::project_confirmation_starts_with_continue_and_never_submits_on_enter ... ok
test view::tab::local_workspace::ui::tests::records_cancels_confirm_and_returns_to_stable_screen ... ok
test view::tab::local_workspace::ui::tests::search_mode_and_case_are_explicit_and_controls_are_not_query_text ... ok
test view::tab::local_workspace::ui::tests::status_and_forget_are_disabled_during_http_wait ... ok
test connection::pane_arrangement::tests::http_sends_once_and_preserves_grant ... ok
test view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key ... ok
test view::tab::machine::ownership_tests::real_viewer_quarantines_the_whole_browse_boundary_read ... ok
test view::tab::machine::ownership_tests::arrangement_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::ownership_tests::real_viewer_rail_drag_clamps_outside_and_does_not_mix_gestures ... ok
test view::tab::machine::ownership_tests::remote_git_capability_gates_open_before_input_is_suspended ... ok
test view::tab::machine::ownership_tests::redisplaying_same_tab_keeps_tab_return_but_changing_scope_clears_it ... ok
test view::tab::machine::ownership_tests::remote_unsupported_git_keeps_same_read_keys_for_the_current_pane ... ok
test tty::tests::mouse_interrupted_setting_keeps_restoration_ledger ... ok
test view::tab::machine::ownership_tests::managed_child_requires_exact_new_run_and_layout_before_display ... ok
test projection::tests::large_wire_with_many_valid_spans_draws_within_metadata_budget ... ok
test view::tab::machine::ownership_tests::tab_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::ownership_tests::real_viewer_cursor_respects_the_shared_body_and_rail ... ok
test view::tab::machine::ownership_tests::file_returning_reserves_only_after_restored_frame_ack_and_starts_recheck ... ok
test view::tab::machine::ownership_tests::file_switch_cancel_send_failure_preserves_typed_unknown_result ... ok
test view::tab::machine::ownership_tests::file_chunk_and_credit_events_only_write_when_heading_changes ... ok
test view::tab::machine::tests::catalog_failure_keeps_local_and_reconnect_distinguishes_offline_from_changed ... ok
test view::tab::machine::tests::cancelled_candidate_keeps_disconnected_origin_reason_and_target ... ok
test view::tab::machine::tests::list_follows_cursor_and_filters_control_characters ... ok
test view::tab::machine::tests::picker_transport_keeps_live_restorable_and_preserves_disconnected_reason ... ok
test view::tab::machine::tests::same_target_from_another_realm_is_not_the_same_clipboard_owner ... ok
test view::tab::machine::tests::unauthorized_while_picking_overrides_live_and_cancel_does_not_restore ... ok
test view::tab::machine::ownership_tests::workspace_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys ... ok
test view::tab::pane_arrangement::tests::frame_identifies_source_peer_edge_and_scrolls_to_last_of_64 ... ok
test view::tab::machine::ownership_tests::workspace_management_start_quarantines_same_read ... ok
test view::tab::machine::ownership_tests::transfer_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::pane_arrangement::tests::phase_transition_drops_same_read_and_replace_requires_single_y ... ok
test view::tab::pane_arrangement::tests::replace_n_cancels_even_when_read_contains_other_keys ... ok
test view::tab::pane_arrangement::tests::ratio_uses_nearest_axis_and_draft ... ok
test view::tab::pane_transfer::tests::colliding_ids_show_enlarge_and_block_confirmation_but_allow_cancel ... ok
test view::tab::pane_transfer::tests::confirmation_requires_one_fresh_key_and_rejects_paste ... ok
test view::tab::pane_transfer::tests::five_rows_show_identity_before_long_names_and_cancel_survives_small_size ... ok
test view::tab::questions::form::tests::empty_optional_text_is_omitted_without_dropping_empty_edit_or_showing_condition ... ok
test view::tab::machine::ownership_tests::unsupported_workspace_management_keeps_same_read_keys ... ok
test view::tab::pane_transfer::tests::kind_transition_discards_tail_and_collision_ids_extend ... ok
test view::tab::pane_management::tests::close_accepts_only_a_distinct_physical_y_read ... ok
test view::tab::questions::form::tests::long_text_cursor_is_visible_after_edit_and_manual_scroll ... ok
test view::tab::questions::form::tests::form_view_handles_conditions_other_comments_rank_table_and_paste ... ok
test view::tab::questions::form::tests::focused_choice_rank_and_table_rows_follow_keyboard ... ok
test view::tab::questions::form::tests::optional_empty_multi_is_omitted_and_blank_other_is_rejected ... ok
test view::tab::questions::form::tests::oversize_paste_does_not_modify_draft_and_sets_error ... ok
test view::tab::schedule::tests::delayed_save_and_other_operations_do_not_close_a_new_draft ... ok
test view::tab::schedule::tests::delete_confirmation_is_bound_to_selected_id ... ok
test view::tab::schedule::tests::multiline_body_wraps_and_keeps_the_cursor_line_visible ... ok
test view::tab::questions::form::tests::tiny_terminal_and_resize_preserve_draft_and_focus ... ok
test view::tab::questions::tests::question_text_wraps_to_cells_and_only_prints_text ... ok
test view::tab::schedule::tests::multiline_paste_and_escape_are_local_to_edit ... ok
test view::tab::questions::form::tests::same_read_edits_keep_draft_and_discard_decisions_without_validation ... ok
test view::tab::tab_management::draft::tests::unicode_editing_rejects_whole_invalid_insert ... ok
test view::tab::tab_management::tests::confirmation_is_explicit_and_labels_cannot_inject_terminal_commands ... ok
test view::tab::tests::ack_waits_for_the_cursor_tail_of_the_same_frame ... ok
test view::tab::tests::frame_queue_allows_another_pane_but_rejects_same_owner_or_pause ... ok
test view::tab::schedule::tests::save_reply_cannot_close_a_draft_changed_while_saving ... ok
test view::tab::tests::graphics_frame_failure_or_signal_never_acknowledges ... ok
test view::tab::waiting::tests::same_rank_cannot_select_a_different_live_notice ... ok
test view::tab::workspace_management::tests::confirmation_shows_impact_and_sanitizes_label ... ok
test view::tab::workspace_management::tests::workspace_return_is_scoped_to_the_child_and_focus_races_fail ... ok
test view::tests::heading_marks_use_the_filtered_visible_width ... ok
test view::tests::an_expired_projection_is_ready_before_the_timer_driver_ticks ... ok
test view::tab::scrollback::tests::owner_distinguishes_realm_socket_scope_run_and_buffer ... ok
test view::tests::pre_ack_rejects_queued_and_unexpected_frames_before_following_invalidation ... ok
test view::tests::resize_during_ack_waits_for_the_same_send_once ... ok
test view::tab::tests::history_admission_rejects_queued_run_events ... ok
test view::tab::machine::ownership_tests::file_reply_wakes_its_own_lane_and_unowned_reply_is_rejected ... ok
test view::tab::machine::ownership_tests::overlay_return_republishes_current_owner_and_file_chord_reopens_after_input ... ok
test view::tab::machine::ownership_tests::real_viewer_discards_browse_when_the_same_run_changes_buffer ... ok
test projection::tests::selection_limit_does_not_allow_a_partial_copy ... ok
test view::tab::machine::ownership_tests::remote_file_pipeline_waits_for_all_chunk_acks_before_one_commit ... ok
test view::tab::machine::ownership_tests::real_viewer_preserves_same_read_key_and_mouse_order ... ok
test view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input ... ok
test view::tab::machine::ownership_tests::file_open_witness_returns_after_background_pane_last_ack ... ok
test tty::tests::mouse_unanswered_queries_do_not_start_a_lease ... ok
test view::tab::machine::ownership_tests::failed_remote_source_cancels_old_stage_and_keeps_normal_input_usable ... ok
test tty::tests::osc_zero_byte_write_is_not_sent ... ok
test view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output ... ok
test view::tab::tests::graphics_frame_writes_the_tty_tail_before_acknowledging ... ok
test tty::tests::osc_partial_write_is_unknown_and_terminates_the_string ... ok
test projection::tests::copy_and_search_stop_at_their_independent_budgets ... ok
test view::tab::machine::ownership_tests::file_owner_switch_discards_old_queue_and_resumes_new_pane_input ... ok
test tty::tests::restores_the_actual_tty_after_a_blocked_draw ... ok

test result: ok. 388 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.45s


```

### t3-nc-navigation-v4

[evidence/t3-nc-navigation-v4.json](evidence/t3-nc-navigation-v4.json)、終了101、64.876秒。

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-tui --lib view::tab::local_workspace::ui::tests::invalidation_retires_old_listing_and_project_return -- --exact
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

warning: type `editor::Editor` is more private than the item `view::tab::local_workspace::Draft::editor`
  --> crates/tui/src/view/tab/local_workspace.rs:30:5
   |
30 |     pub editor: Editor,
   |     ^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::Draft::editor` is reachable at visibility `pub(in crate::view::tab)`
   |
note: but type `editor::Editor` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
  --> crates/tui/src/view/tab/local_workspace/editor.rs:28:1
   |
28 | pub(super) struct Editor {
   | ^^^^^^^^^^^^^^^^^^^^^^^^
   = note: `#[warn(private_interfaces)]` on by default

warning: type `project::ProjectRecord` is more private than the item `view::tab::local_workspace::WorkspacePersistent::config`
   --> crates/tui/src/view/tab/local_workspace.rs:127:5
    |
127 |     pub config: Option<project::ProjectRecord>,
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::WorkspacePersistent::config` is reachable at visibility `pub(in crate::view::tab)`
    |
note: but type `project::ProjectRecord` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
   --> crates/tui/src/view/tab/local_workspace/project.rs:48:1
    |
 48 | pub(super) struct ProjectRecord {
    | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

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

warning: `sodashitsu-tui` (lib test) generated 15 warnings
    Finished `release` profile [optimized] target(s) in 1m 04s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/597e747ed394b600/out/sodashitsu_tui-597e747ed394b600)

running 1 test
test view::tab::local_workspace::ui::tests::invalidation_retires_old_listing_and_project_return ... FAILED

failures:

---- view::tab::local_workspace::ui::tests::invalidation_retires_old_listing_and_project_return stdout ----

thread 'view::tab::local_workspace::ui::tests::invalidation_retires_old_listing_and_project_return' (2816418) panicked at crates/tui/src/view/tab/local_workspace/ui.rs:785:9:
assertion failed: ui.rows.is_empty()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::local_workspace::ui::tests::invalidation_retires_old_listing_and_project_return

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 387 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`

```

### t3-nc-navigation-v4-same-positive

[evidence/t3-nc-navigation-v4-same-positive.json](evidence/t3-nc-navigation-v4-same-positive.json)、終了0、0.003秒。

```text
$ /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/t3-positive-tests-v4/tui-tests view::tab::local_workspace::ui::tests::invalidation_retires_old_listing_and_project_return --exact

running 1 test
test view::tab::local_workspace::ui::tests::invalidation_retires_old_listing_and_project_return ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 387 filtered out; finished in 0.00s


```

### t3-normal-build-v4

[evidence/t3-normal-build-v4.json](evidence/t3-normal-build-v4.json)、終了0、230.341秒。

```text
$ /home/asaomaro/.cargo/bin/cargo build --release --locked -p sodashitsu-server -p sodactl --bin soda --bin sodactl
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

warning: type `editor::Editor` is more private than the item `view::tab::local_workspace::Draft::editor`
  --> crates/tui/src/view/tab/local_workspace.rs:30:5
   |
30 |     pub editor: Editor,
   |     ^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::Draft::editor` is reachable at visibility `pub(in crate::view::tab)`
   |
note: but type `editor::Editor` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
  --> crates/tui/src/view/tab/local_workspace/editor.rs:28:1
   |
28 | pub(super) struct Editor {
   | ^^^^^^^^^^^^^^^^^^^^^^^^
   = note: `#[warn(private_interfaces)]` on by default

warning: type `ProjectRecord` is more private than the item `WorkspacePersistent::config`
   --> crates/tui/src/view/tab/local_workspace.rs:127:5
    |
127 |     pub config: Option<project::ProjectRecord>,
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ field `WorkspacePersistent::config` is reachable at visibility `pub(in crate::view::tab)`
    |
note: but type `ProjectRecord` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
   --> crates/tui/src/view/tab/local_workspace/project.rs:48:1
    |
 48 | pub(super) struct ProjectRecord {
    | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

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

warning: function `write_frame` is never used
   --> crates/tui/src/file_source.rs:192:4
    |
192 | fn write_frame<T: Serialize>(out: &mut impl Write, value: &T) -> io::Result<()> {
    |    ^^^^^^^^^^^

warning: function `pane_body` is never used
   --> crates/tui/src/screen.rs:281:15
    |
281 | pub(crate) fn pane_body(
    |               ^^^^^^^^^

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

warning: method `cursor` is never used
  --> crates/tui/src/view/tab/local_workspace/editor.rs:55:19
   |
35 | impl Editor {
   | ----------- method in this implementation
...
55 |     pub(super) fn cursor(&self) -> usize {
   |                   ^^^^^^

warning: field `0` is never read
   --> crates/tui/src/view/tab/local_workspace/files.rs:202:14
    |
202 |     Rejected(String),
    |     -------- ^^^^^^
    |     |
    |     field in this variant
    |
    = note: `SaveFinish` has a derived impl for the trait `Debug`, but this is intentionally ignored during dead code analysis
help: consider changing the field to be of unit type to suppress this warning while preserving the field numbering, or remove the field
    |
202 -     Rejected(String),
202 +     Rejected(()),
    |

warning: methods `project` and `path` are never used
   --> crates/tui/src/view/tab/local_workspace/ui.rs:120:12
    |
 90 | impl Ui {
    | ------- methods in this implementation
...
120 |     pub fn project(&self) -> Option<&str> {
    |            ^^^^^^^
...
123 |     pub fn path(&self) -> &f::RelativePath {
    |            ^^^^

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
warning: unused import: `OriginHints`
 --> crates/server/src/runtime/panes/pane_management.rs:7:43
  |
7 |     CloseImpact, ClosePlan, DisplayedRun, OriginHints, PaneLabelCheck,
  |                                           ^^^^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-tui` (lib) generated 19 warnings
warning: use of deprecated method `std::sync::atomic::Atomic::<usize>::fetch_update`: renamed to `try_update` for consistency
   --> crates/server/src/runtime/terminal_files/opener.rs:117:14
    |
117 |             .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
    |              ^^^^^^^^^^^^
    |
    = note: `#[warn(deprecated)]` on by default
help: replace the use of the deprecated method
    |
117 -             .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
117 +             .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
    |

warning: method `stop` is never used
   --> crates/server/src/runtime/dropped_files/ingress.rs:293:31
    |
280 | impl StreamingSave {
    | ------------------ method in this implementation
...
293 |     pub(in crate::runtime) fn stop(&self) -> Stop {
    |                               ^^^^
    |
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: field `candidate` is never read
  --> crates/server/src/runtime/terminal_files/mod.rs:48:5
   |
45 | struct Record {
   |        ------ field in this struct
...
48 |     candidate: Candidate,
   |     ^^^^^^^^^

warning: `sodashitsu-server` (lib) generated 4 warnings (run `cargo fix --lib -p sodashitsu-server` to apply 2 suggestions)
    Finished `release` profile [optimized] target(s) in 3m 49s

```

### t3-actual-tui-basic-v5

[evidence/t3-actual-tui-basic-v5.json](evidence/t3-actual-tui-basic-v5.json)、終了0、8.138秒。

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/run-private-command-v1.py python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/tui-files-basic-v3.py .git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t3-normal-v4/soda .git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t3-normal-v4/sodactl .git/aidev-notification-fixtures/local-workspace-tools-primary/actual-tui-basic-v5
READY initial pane_ack request {'pane_id': '1556787d-10ca-496f-b580-0733c151521e', 'run_id': '6eb4b2b9-0847-4336-81ca-68f845739c29', 'sequence': '1'}
READY raw PTY fence received GIT_READY_b3cb0395a21342e181f7fd5a9aac04d0 baseline bytes 42
normal both TUI local files edit/save/records/PTY-return basics passed

```

### t3-actual-tui-project-v4

[evidence/t3-actual-tui-project-v4.json](evidence/t3-actual-tui-project-v4.json)、終了0、6.77秒。

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/run-private-command-v1.py python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/tui-project-search-v2.py .git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t3-normal-v4/soda .git/aidev-notification-fixtures/local-workspace-tools-primary/actual-tui-project-v4
READY initial pane_ack request {'pane_id': '53b9224c-a9c4-4ed9-823a-2eb0eba8f56d', 'run_id': 'b1faa7a8-0b81-47c7-b455-78756c93fe59', 'sequence': '1'}
READY raw PTY fence received GIT_READY_227fcd195005418798d71153260da49c baseline bytes 42
TUI PJ set/search/discard/clear and same PTY return passed

```

T3最新版のTUI単体は388 passed / 0 failed。navigation負対照は`ui.rows.is_empty()`のassertで終了101、元bytes/modeと全凍結を復元して同じ保存済み正例を再実行し終了0。通常配布pairで両入口の編集/保存/手動status/記録/元PTY復帰と、PJ設定/検索mode・case/行ジャンプ/dirty既定Continue・確認破棄/PJ解除/一回Escで端末復帰が通過。全workの正式受入はT4結合検証・cross・独立最終レビュー後。

## T4 初回結合検証と試験環境の修正

公開スモーク6ケース（basicは通常両入口）と38回のCLIが通過。応答喪失後は一回のsave POSTと同文書ID照会、Signal時は原終了と既知ID、PJ ABAでは旧readの非採用を実TTYで確認した。Git v1はrootless user namespace内でshell promptが`#`となり、従来fixtureの`$`待ちが失敗。v2はprivate fixtureのserver環境だけPS1=`$ `を明示し同じ試験が通過。Web v1はrootが実行cwdをrepo直下に誤指定しfixture entry解決で失敗（9 passed/1 failed/14 did not run）。web cwdへ訂正して再検証中。製品の修正はない。

### t4-public-v1

終了0、37.18秒。[receipt](evidence/t4-public-v1.json)

```text
$ python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/run-owned-git-command-v2.py t4-public-v1 python3 scripts/smoke_terminal_local_workspace.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t3-normal-v4/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t3-normal-v4/sodactl /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/t4-public-v1-output
READY initial pane_ack request {'pane_id': 'ce8a88cf-687d-4e01-a0b3-43da0c29f95d', 'run_id': 'a87b87ff-cc1a-44f1-a61c-ec465a3ee557', 'sequence': '1'}
READY raw PTY fence received GIT_READY_3acc3a166a2f4fee93753e6bc0c96000 baseline bytes 42
READY initial pane_ack request {'pane_id': '6dacc366-c63d-4a37-bd7b-150949ebd6b1', 'run_id': '8d8bdcdc-700b-41d8-9b12-307313830f89', 'sequence': '1'}
READY raw PTY fence received GIT_READY_4ebb297f63f7454cb46d56dd76b4b3de baseline bytes 42
TUI PJ set/search/discard/clear and same PTY return passed
normal workspace/PJ CLI smoke passed 16 commands
normal CLI files/Git smoke passed 22 commands
READY initial pane_ack request {'pane_id': 'd1c703e2-a20f-4670-acad-78eafb99f2c3', 'run_id': '03f602be-bf5e-42e2-8d43-e8da20b11ab2', 'sequence': '1'}
READY raw PTY fence received GIT_READY_83e7974ac5cc444c95a6ce402205a03c baseline bytes 42
READY initial pane_ack request {'pane_id': '9cb72a1b-1b7a-4055-99af-7db34c3340be', 'run_id': 'a8cfd5a3-fa08-4ff8-b600-244fe165d89a', 'sequence': '1'}
READY raw PTY fence received GIT_READY_7b51af3e450048cc84a2819a6b70e8bd baseline bytes 42
Selected local workspace cases completed: basic, project, cli-workspace, cli-files, edges, owner

```

### t4-tui-questions-v1

終了0、11.06秒。[receipt](evidence/t4-tui-questions-v1.json)

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/run-private-command-v1.py python3 scripts/smoke_terminal_questions.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t3-normal-v4/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t3-normal-v4/sodactl
ok real answer across the existing management socket, with blocked paint and input/paste fenced
ok narrow real terminal can scroll long Unicode choices and Esc cancels the original CLI
ok another screen's answer and a real deadline restored the same interactive tab
ok Ctrl+B q restored the outer terminal while the last question expired without a duplicate answer
ok fixed tabs do not register, a fresh default attachment does, and origin run stop closes the form

```

### t4-tui-git-v1

終了1、22.023秒。[receipt](evidence/t4-tui-git-v1.json)

```text
$ python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/run-owned-git-command-v2.py t4-tui-git-v1 env SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t3-normal-v4/soda python3 scripts/smoke_terminal_git.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t3-normal-v4/soda
READY initial pane_ack request {'pane_id': 'c307334a-5dd3-432c-9879-a34c6f800470', 'run_id': 'bcbaaa14-c068-4451-b103-41c169d76ee1', 'sequence': '1'}
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_git.py", line 46, in <module>
    tty,_=stack.enter_context(outer(soda,['--state-dir',str(root/'state')],root/'tui.pid',root,env,origin=url)); os.write(tty.fd,b'\n'); at=started(tty,b'$'); ready(tty,created['pane_id'],int(os.environ.get('SODA_GIT_TTY_COLS', '132')),int(os.environ.get('SODA_GIT_TTY_ROWS', '40')))
                                                                                                                                                               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/terminal_git_readiness.py", line 65, in ready
    tty.until(b'$', marker_end, timeout=20)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'$'

```

### t4-tui-git-v2

終了0、1.942秒。[receipt](evidence/t4-tui-git-v2.json)

```text
$ python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/run-owned-git-command-v2.py t4-tui-git-v2 python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/run-git-prompt-v1.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t3-normal-v4/soda
READY initial pane_ack request {'pane_id': '63e26487-31f1-4aad-aad8-6227029aa4dd', 'run_id': '563390d3-bc7b-41ce-bffe-70ac4b2b183e', 'sequence': '1'}
READY shell executed single fence e579be1e36b5479e9489d386d3e01916 and displayed a new prompt
PASS merge/parents, history selection, worktree diff, paste isolation, same pane restored

```

### t4-web-files-v1

終了1、28.899秒。[receipt](evidence/t4-web-files-v1.json)

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/run-private-command-v1.py env SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t3-normal-v4/soda /usr/bin/node web/node_modules/@playwright/test/cli.js test --config web/playwright.files.config.ts

Running 24 tests using 1 worker

[1/24] web/tests/files-family.spec.ts:8:1 › family unrelated workspace publication keeps the current PJ ticket focus terminal and real clipboard editing
[2/24] web/tests/files-family.spec.ts:14:1 › family normal native restart retains PJ and workspace UUIDs while volatile scope and receipts cannot restart a save
[3/24] web/tests/files-integration.spec.ts:10:1 › actual project file list search read edit save and fresh ticket stay inside the served native dialog
[4/24] web/tests/files-integration.spec.ts:13:1 › actual external conflict retains the draft and requires explicit reread before another save
[5/24] web/tests/files-integration.spec.ts:16:1 › lost actual save response stays unknown then manual status observes the original operation without replay
[6/24] web/tests/files-integration.spec.ts:23:1 › actual project ABA and loss retain old draft while browser publications invalidate its save target
[7/24] web/tests/files-integration.spec.ts:26:1 › actual delayed read after close never adopts a document or steals the current opener focus
[8/24] web/tests/files-integration.spec.ts:30:1 › dirty served editor prompts before page reload and cancellation preserves the actual draft
[9/24] web/tests/files-integration.spec.ts:33:1 › known real save result remains inspectable after an explicitly confirmed editor close
(node:33) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)

[10/24] web/tests/files-ui.spec.ts:19:1 › native file navigation and literal search keep content as text and preserve focus on async results
  1) web/tests/files-ui.spec.ts:19:1 › native file navigation and literal search keep content as text and preserve focus on async results 

    Error: Build failed with 1 error:

    [UNRESOLVED_ENTRY] Cannot resolve entry module tests/fixtures/files-ui.ts.


       7 | let code:string,css:string;
       8 | test.beforeAll(async()=>{
    >  9 |  const result=await build({configFile:false,logLevel:'silent',plugins:[vue()],define:{'process.env.NODE_ENV':'"production"'},build:{target:'es2022',lib:{entry:resolve('tests/fixtures/files-ui.ts'),name:'FilesUIFixture',formats:['iife']},write:false}});
         |               ^
      10 |  const outputs=(Array.isArray(result)?result:[result]).flatMap(r=>'output' in r?r.output:[]),chunks=outputs.filter(o=>o.type==='chunk');if(chunks.length!==1||chunks[0]?.type!=='chunk')throw Error('single fixture chunk required');code=chunks[0].code;css=outputs.filter(o=>o.type==='asset'&&o.fileName.endsWith('.css')).map(o=>o.type==='asset'?String(o.source):'').join('\n');
      11 | });
      12 | test.beforeEach(async({soda})=>{const home=join(soda.directory,'home');await mkdir(home,{mode:0o700});await soda.stop();await soda.start({HOME:home,PATH:'/usr/bin:/bin',LANG:'C.UTF-8',TMPDIR:soda.directory},soda.directory);});
        at aggregateBindingErrorsIntoJsError (/workspaces/sodashiitsu-rust/web/node_modules/.pnpm/rolldown@1.2.19/node_modules/rolldown/dist/shared/error-CLo6EJKG.mjs:50:18)
        at unwrapBindingResult (/workspaces/sodashiitsu-rust/web/node_modules/.pnpm/rolldown@1.2.19/node_modules/rolldown/dist/shared/error-CLo6EJKG.mjs:20:128)
        at RolldownBuild.#build (/workspaces/sodashiitsu-rust/web/node_modules/.pnpm/rolldown@1.2.19/node_modules/rolldown/dist/shared/rolldown-AohEFLrh.mjs:146:34)
        at buildEnvironment (/workspaces/sodashiitsu-rust/web/node_modules/.pnpm/vite@8.3.0_@types+node@24.13.5/node_modules/vite/dist/node/chunks/node.js:34082:66)
        at Object.build (/workspaces/sodashiitsu-rust/web/node_modules/.pnpm/vite@8.3.0_@types+node@24.13.5/node_modules/vite/dist/node/chunks/node.js:34503:19)
        at /workspaces/sodashiitsu-rust/web/tests/files-ui.spec.ts:9:15

    Error: [UNRESOLVED_ENTRY] Cannot resolve entry module tests/fixtures/files-ui.ts.


    Error Context: web/test-results/files-ui-native-file-navig-0803b-erve-focus-on-async-results/error-context.md


[11/24] web/tests/files-ui.spec.ts:22:1 › dirty read refresh and Escape require cancellation-first confirmation and keep the exact draft
[12/24] web/tests/files-ui.spec.ts:25:1 › ordinary newline selection paste keys and wheel remain inside the native dialog
[13/24] web/tests/files-ui.spec.ts:28:1 › save shortcut submits once freezes edits and manual status obtains a fresh document
[14/24] web/tests/files-ui.spec.ts:31:1 › unknown save retains its draft and ending observation requires explicit confirmation without replay
[15/24] web/tests/files-ui.spec.ts:34:1 › post-save external update preserves draft until an explicit user choice
[16/24] web/tests/files-ui.spec.ts:37:1 › current project change retains old draft and known status while refusing stale save
[17/24] web/tests/files-ui.spec.ts:40:1 › late read after close never reopens the editor or steals focus and a removed opener uses the live fallback
[18/24] web/tests/files-ui.spec.ts:43:1 › narrow file dialog keeps dirty confirmation reachable without horizontal overflow
[19/24] web/tests/files-ui.spec.ts:46:1 › served App missing-project dialog blocks PTY input and restores the file opener
[20/24] web/tests/files-ui.spec.ts:50:1 › IME composition never saves or exits the editor before committed input
[21/24] web/tests/files-ui.spec.ts:53:1 › selected content-search line is revealed without moving focus from the chosen result
[22/24] web/tests/files-ui.spec.ts:56:1 › uncertain save displays its exact known document ID for manual receipt lookup
[23/24] web/tests/files-ui.spec.ts:60:1 › aria-disabled navigation remains focusable but does not issue another directory request
[24/24] web/tests/files-ui.spec.ts:63:1 › unavailable refresh never opens a discard prompt for the preserved old draft
  1 failed
    web/tests/files-ui.spec.ts:19:1 › native file navigation and literal search keep content as text and preserve focus on async results 
  14 did not run
  9 passed (27.0s)

```

## T4 関連回帰・追加fixtureの調整

Web関連24件とtyped出口2件が通過。大容量SSH転送は新pairと受入済み旧v9 pairが同じboundary_caseの`Files: 2 saved`待ちで失敗し、今回の退行とは判定しない。通常両入口・256MiBローカル境界・権限拒否・入力予算は両pairで通過したが、SSH大容量は今回の環境では未確認として残す。追加private adversarialのv1は非採用後のnotice期待違い、v2は切断後の文書が編集不可であることに対して編集可能画面を期待したfixture誤り、v3はquit確認文言の大文字小文字の誤り。各生出力を保存しfixtureだけ訂正、製品差分なし。

### t4-web-files-v2

終了0、73.213秒。[receipt](evidence/t4-web-files-v2.json)

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc python3 /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/run-private-command-v1.py env SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t3-normal-v4/soda /usr/bin/node node_modules/@playwright/test/cli.js test --config playwright.files.config.ts

Running 24 tests using 1 worker

[1/24] tests/files-family.spec.ts:8:1 › family unrelated workspace publication keeps the current PJ ticket focus terminal and real clipboard editing
[2/24] tests/files-family.spec.ts:14:1 › family normal native restart retains PJ and workspace UUIDs while volatile scope and receipts cannot restart a save
[3/24] tests/files-integration.spec.ts:10:1 › actual project file list search read edit save and fresh ticket stay inside the served native dialog
[4/24] tests/files-integration.spec.ts:13:1 › actual external conflict retains the draft and requires explicit reread before another save
[5/24] tests/files-integration.spec.ts:16:1 › lost actual save response stays unknown then manual status observes the original operation without replay
[6/24] tests/files-integration.spec.ts:23:1 › actual project ABA and loss retain old draft while browser publications invalidate its save target
[7/24] tests/files-integration.spec.ts:26:1 › actual delayed read after close never adopts a document or steals the current opener focus
[8/24] tests/files-integration.spec.ts:30:1 › dirty served editor prompts before page reload and cancellation preserves the actual draft
[9/24] tests/files-integration.spec.ts:33:1 › known real save result remains inspectable after an explicitly confirmed editor close
(node:33) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)

[10/24] tests/files-ui.spec.ts:19:1 › native file navigation and literal search keep content as text and preserve focus on async results
[11/24] tests/files-ui.spec.ts:22:1 › dirty read refresh and Escape require cancellation-first confirmation and keep the exact draft
[12/24] tests/files-ui.spec.ts:25:1 › ordinary newline selection paste keys and wheel remain inside the native dialog
[13/24] tests/files-ui.spec.ts:28:1 › save shortcut submits once freezes edits and manual status obtains a fresh document
[14/24] tests/files-ui.spec.ts:31:1 › unknown save retains its draft and ending observation requires explicit confirmation without replay
[15/24] tests/files-ui.spec.ts:34:1 › post-save external update preserves draft until an explicit user choice
[16/24] tests/files-ui.spec.ts:37:1 › current project change retains old draft and known status while refusing stale save
[17/24] tests/files-ui.spec.ts:40:1 › late read after close never reopens the editor or steals focus and a removed opener uses the live fallback
[18/24] tests/files-ui.spec.ts:43:1 › narrow file dialog keeps dirty confirmation reachable without horizontal overflow
[19/24] tests/files-ui.spec.ts:46:1 › served App missing-project dialog blocks PTY input and restores the file opener
[20/24] tests/files-ui.spec.ts:50:1 › IME composition never saves or exits the editor before committed input
[21/24] tests/files-ui.spec.ts:53:1 › selected content-search line is revealed without moving focus from the chosen result
[22/24] tests/files-ui.spec.ts:56:1 › uncertain save displays its exact known document ID for manual receipt lookup
[23/24] tests/files-ui.spec.ts:60:1 › aria-disabled navigation remains focusable but does not issue another directory request
[24/24] tests/files-ui.spec.ts:63:1 › unavailable refresh never opens a discard prompt for the preserved old draft
  24 passed (1.2m)

```

### t4-tui-transfer-v1

終了1、96.631秒。[receipt](evidence/t4-tui-transfer-v1.json)

```text
$ python3 scripts/smoke_terminal_file_transfer.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t3-normal-v4/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t3-normal-v4/sodactl
ok ordinary entry, two saved files and same-run input
256 MiB transfer completed in 7.348 seconds
ok 256 MiB total boundary: two saved files matched size and streamed SHA-256
ok ordinary entry, two saved files and same-run input
ok unreadable regular file rejected before upload with DAC capabilities removed
ok 8192 byte input budget pasted only complete saved prefix
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 711, in <module>
    main(soda, cli)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 698, in main
    remote_entry(soda, remote)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 663, in remote_entry
    boundary_case(terminal, receipts / remote, bstate, burl, bcookie, remote, run, root)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 258, in boundary_case
    transfer(terminal, record, [large, one], expected, state, url, cookie, pane, run,
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 384, in transfer
    terminal.until(b'Files: 2 saved', after, timeout=25)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'Files: 2 saved'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 713, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t3-normal-v4/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t3-normal-v4/sodactl', '--isolated']' returned non-zero exit status 1.

```

### t4-transfer-base-v1

終了1、89.524秒。[receipt](evidence/t4-transfer-base-v1.json)

```text
$ python3 scripts/smoke_terminal_file_transfer.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v9/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v9/sodactl
ok ordinary entry, two saved files and same-run input
256 MiB transfer completed in 5.928 seconds
ok 256 MiB total boundary: two saved files matched size and streamed SHA-256
ok ordinary entry, two saved files and same-run input
ok unreadable regular file rejected before upload with DAC capabilities removed
ok 8192 byte input budget pasted only complete saved prefix
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 711, in <module>
    main(soda, cli)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 698, in main
    remote_entry(soda, remote)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 663, in remote_entry
    boundary_case(terminal, receipts / remote, bstate, burl, bcookie, remote, run, root)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 258, in boundary_case
    transfer(terminal, record, [large, one], expected, state, url, cookie, pane, run,
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 384, in transfer
    terminal.until(b'Files: 2 saved', after, timeout=25)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'Files: 2 saved'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 713, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v9/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v9/sodactl', '--isolated']' returned non-zero exit status 1.

```

### t4-server-exit-v1

終了0、170.645秒。[receipt](evidence/t4-server-exit-v1.json)

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-server --bin soda file_exit_tests
warning: unused import: `STANDARD`
 --> third_party/alacritty_terminal/src/term/kitty_graphics.rs:5:69
  |
5 |     engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
  |                                                                     ^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `alacritty_terminal` (lib) generated 1 warning (run `cargo fix --lib -p alacritty_terminal` to apply 1 suggestion)
   Compiling sodashitsu-management-client v0.1.0 (/workspaces/sodashiitsu-rust/crates/management-client)
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
   Compiling sodashitsu-tui v0.1.0 (/workspaces/sodashiitsu-rust/crates/tui)
   Compiling sodashitsu-preview-helper v0.1.0 (/workspaces/sodashiitsu-rust/crates/preview-helper)
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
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

warning: type `editor::Editor` is more private than the item `view::tab::local_workspace::Draft::editor`
  --> crates/tui/src/view/tab/local_workspace.rs:30:5
   |
30 |     pub editor: Editor,
   |     ^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::Draft::editor` is reachable at visibility `pub(in crate::view::tab)`
   |
note: but type `editor::Editor` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
  --> crates/tui/src/view/tab/local_workspace/editor.rs:28:1
   |
28 | pub(super) struct Editor {
   | ^^^^^^^^^^^^^^^^^^^^^^^^
   = note: `#[warn(private_interfaces)]` on by default

warning: type `ProjectRecord` is more private than the item `WorkspacePersistent::config`
   --> crates/tui/src/view/tab/local_workspace.rs:127:5
    |
127 |     pub config: Option<project::ProjectRecord>,
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ field `WorkspacePersistent::config` is reachable at visibility `pub(in crate::view::tab)`
    |
note: but type `ProjectRecord` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
   --> crates/tui/src/view/tab/local_workspace/project.rs:48:1
    |
 48 | pub(super) struct ProjectRecord {
    | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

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

warning: function `write_frame` is never used
   --> crates/tui/src/file_source.rs:192:4
    |
192 | fn write_frame<T: Serialize>(out: &mut impl Write, value: &T) -> io::Result<()> {
    |    ^^^^^^^^^^^

warning: function `pane_body` is never used
   --> crates/tui/src/screen.rs:281:15
    |
281 | pub(crate) fn pane_body(
    |               ^^^^^^^^^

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

warning: method `cursor` is never used
  --> crates/tui/src/view/tab/local_workspace/editor.rs:55:19
   |
35 | impl Editor {
   | ----------- method in this implementation
...
55 |     pub(super) fn cursor(&self) -> usize {
   |                   ^^^^^^

warning: field `0` is never read
   --> crates/tui/src/view/tab/local_workspace/files.rs:202:14
    |
202 |     Rejected(String),
    |     -------- ^^^^^^
    |     |
    |     field in this variant
    |
    = note: `SaveFinish` has a derived impl for the trait `Debug`, but this is intentionally ignored during dead code analysis
help: consider changing the field to be of unit type to suppress this warning while preserving the field numbering, or remove the field
    |
202 -     Rejected(String),
202 +     Rejected(()),
    |

warning: methods `project` and `path` are never used
   --> crates/tui/src/view/tab/local_workspace/ui.rs:120:12
    |
 90 | impl Ui {
    | ------- methods in this implementation
...
120 |     pub fn project(&self) -> Option<&str> {
    |            ^^^^^^^
...
123 |     pub fn path(&self) -> &f::RelativePath {
    |            ^^^^

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
warning: unused import: `OriginHints`
 --> crates/server/src/runtime/panes/pane_management.rs:7:43
  |
7 |     CloseImpact, ClosePlan, DisplayedRun, OriginHints, PaneLabelCheck,
  |                                           ^^^^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-tui` (lib) generated 19 warnings
warning: use of deprecated method `std::sync::atomic::Atomic::<usize>::fetch_update`: renamed to `try_update` for consistency
   --> crates/server/src/runtime/terminal_files/opener.rs:117:14
    |
117 |             .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
    |              ^^^^^^^^^^^^
    |
    = note: `#[warn(deprecated)]` on by default
help: replace the use of the deprecated method
    |
117 -             .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
117 +             .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
    |

warning: method `stop` is never used
   --> crates/server/src/runtime/dropped_files/ingress.rs:293:31
    |
280 | impl StreamingSave {
    | ------------------ method in this implementation
...
293 |     pub(in crate::runtime) fn stop(&self) -> Stop {
    |                               ^^^^
    |
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: field `candidate` is never read
  --> crates/server/src/runtime/terminal_files/mod.rs:48:5
   |
45 | struct Record {
   |        ------ field in this struct
...
48 |     candidate: Candidate,
   |     ^^^^^^^^^

warning: `sodashitsu-server` (lib) generated 4 warnings (run `cargo fix --lib -p sodashitsu-server` to apply 2 suggestions)
    Finished `release` profile [optimized] target(s) in 2m 50s
     Running unittests src/bin/soda.rs (target/release/build/sodashitsu-server/c0d5e31d9413e4b5/out/soda-c0d5e31d9413e4b5)

running 2 tests
test file_exit_tests::file_report_preserves_original_error_exit_code ... ok
test file_exit_tests::workspace_report_preserves_original_error_exit_code ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s


```

### t4-cli-build-v1

終了0、30.413秒。[receipt](evidence/t4-cli-build-v1.json)

```text
$ /home/asaomaro/.cargo/bin/cargo build --release --locked -p sodactl --bin sodactl
warning: unused import: `STANDARD`
 --> third_party/alacritty_terminal/src/term/kitty_graphics.rs:5:69
  |
5 |     engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
  |                                                                     ^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `alacritty_terminal` (lib) generated 1 warning (run `cargo fix --lib -p alacritty_terminal` to apply 1 suggestion)
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
    Finished `release` profile [optimized] target(s) in 30.24s

```

### t4-format-check-v1

終了0、11.691秒。[receipt](evidence/t4-format-check-v1.json)

```text
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check

```

### t4-private-adversarial-v1

終了1、24.752秒。[receipt](evidence/t4-private-adversarial-v1.json)

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/run-private-command-v1.py python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/draft-lw-owner-adversarial-v1.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t3-normal-v4/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t3-normal-v4/sodactl /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/t4-adversarial-v1-output
READY initial pane_ack request {'pane_id': 'd0b906ae-b3ae-4063-a2d9-34c37c5b6709', 'run_id': 'a34720a1-71cf-4f71-ad98-297f5c37dc04', 'sequence': '1'}
READY raw PTY fence received GIT_READY_db6d655b1b0c42b08f878687259773a9 baseline bytes 42
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/draft-lw-owner-adversarial-v1.py", line 130, in <module>
    if __name__=='__main__': main()
                             ^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/draft-lw-owner-adversarial-v1.py", line 128, in main
    for name in selected: {'aba':aba,'disconnect':disconnect,'run':run_change}[name](str(soda),str(cli),root/name,output/name)
                          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/draft-lw-owner-adversarial-v1.py", line 66, in aba
    offset=len(tty.data);send(tty,b'\x1b',log);frame(tty,'Target changed',log,'aba-invalid-return',after=offset)
                                               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: aba-invalid-return: 'Target changed' absent from completed screen: ['Local workspace', '4f55c907 4f55c907-2893-4310-bace-dc01c5414999  | /tmp/soda-owned-adversarial-y2etd8_j/aba/old | ', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', 'Project result recorded; confirm current target', 'Esc close  Ctrl+R records']

```

### t4-private-adversarial-v2

終了1、29.071秒。[receipt](evidence/t4-private-adversarial-v2.json)

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/run-private-command-v1.py python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/draft-lw-owner-adversarial-v2.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t3-normal-v4/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t3-normal-v4/sodactl /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/t4-adversarial-v2-output
READY initial pane_ack request {'pane_id': 'ea036a8f-4b0b-4e2b-b98d-70aeff4fea86', 'run_id': '28d922af-627d-45ad-8f02-144c203caca4', 'sequence': '1'}
READY raw PTY fence received GIT_READY_f1d36b315fb343dba54a643510742469 baseline bytes 42
READY initial pane_ack request {'pane_id': '0fedd3e0-9e1b-4a9a-a1e3-1b6451fea591', 'run_id': 'f84b1c77-a91d-4f2c-88ea-af048bb37a28', 'sequence': '1'}
READY raw PTY fence received GIT_READY_525646c8f55f4faf853d46de9b7a710a baseline bytes 42
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/draft-lw-owner-adversarial-v2.py", line 135, in <module>
    if __name__=='__main__': main()
                             ^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/draft-lw-owner-adversarial-v2.py", line 133, in main
    for name in selected: {'aba':aba,'disconnect':disconnect,'run':run_change}[name](str(soda),str(cli),root/name,output/name)
                          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/draft-lw-owner-adversarial-v2.py", line 93, in disconnect
    offset=len(tty.data);send(tty,b'e',log);frame(tty,'Ctrl+S',log,'disconnect-retired-edit',after=offset)
                                            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: disconnect-retired-edit: 'Ctrl+S' absent from completed screen: ['Local workspace', '64537fdc 64537fdc-17fd-424c-9c33-73c7a55cd612  | /tmp/soda-owned-adversarial-4rgbq8zv/disconnect/old | ', 'OLD_DOCUMENT-DRAFT', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', 'Document is not editable', 'e edit  R reload  Esc back  Ctrl+R records']

```

### t4-private-adversarial-v3

終了1、29.529秒。[receipt](evidence/t4-private-adversarial-v3.json)

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/run-private-command-v1.py python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/draft-lw-owner-adversarial-v3.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t3-normal-v4/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t4-normal-v1/sodactl /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/t4-adversarial-v3-output
READY initial pane_ack request {'pane_id': '0f495ca2-ce38-41d2-9aa5-09f9a43d8007', 'run_id': '9b37ac67-ed50-4308-be0a-28d408125de5', 'sequence': '1'}
READY raw PTY fence received GIT_READY_9954e2dbee1749feb71c69f8483309d6 baseline bytes 42
READY initial pane_ack request {'pane_id': 'a3bc9f22-78d1-4db4-ba40-47d6eb611f4c', 'run_id': '2be5e4c1-00fa-4ef0-b01f-b2738f7e990b', 'sequence': '1'}
READY raw PTY fence received GIT_READY_f79b825f285445cfa18d44def1b3cc1b baseline bytes 42
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/draft-lw-owner-adversarial-v3.py", line 135, in <module>
    if __name__=='__main__': main()
                             ^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/draft-lw-owner-adversarial-v3.py", line 133, in main
    for name in selected: {'aba':aba,'disconnect':disconnect,'run':run_change}[name](str(soda),str(cli),root/name,output/name)
                          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/draft-lw-owner-adversarial-v3.py", line 98, in disconnect
    offset=len(tty.data);send(tty,b'\x02q',log);frame(tty,'Quit',log,'disconnect-quit-confirm',after=offset)
                                                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: disconnect-quit-confirm: 'Quit' absent from completed screen: ['Local workspace', 'fa22c9c3 fa22c9c3-3a10-478a-8864-c9bf16b8ea73  | /tmp/soda-owned-adversarial-78xchqgo/disconnect/old | ', '  Discard changes and quit?', '  > Continue     Confirm', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', 'Draft workspace fa22c9c3-3a10-478a-8864-c9bf16b8ea73 / old-only.txt (unsaved)', 'Left/Right choose  Enter confirm  Esc continue']

```

## T4 run交代の実経路発見 — coding差戻し

遅延readの後に同paneをstop/startすると、run不一致をHTTP statusで観測してreadは拒否するが、通常のRead failedへ潰し旧一覧/戻り先の退役が行われない。設計113–115の「失効を観測したら対象変更画面へ」に未達。PJ ABAと物理切断時のdraft退避・編集禁止・同run ACK復帰・dirty確認quitは先に通過。run不一致の区別とUI退役を修正する。

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/run-private-command-v1.py python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/draft-lw-owner-adversarial-v4.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t4-normal-v1/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t4-normal-v1/sodactl /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/t4-adversarial-v4-output
READY initial pane_ack request {'pane_id': 'a7530387-b6f3-4a0e-ab77-54fa409944f3', 'run_id': '24c00448-dabd-4d6a-a757-f455d75103a5', 'sequence': '1'}
READY raw PTY fence received GIT_READY_ea22b67bb4da47febeac67c9c4be0fb8 baseline bytes 42
READY initial pane_ack request {'pane_id': '43bbd1f8-3a8c-4f27-8b2e-1dc13f8e2b1f', 'run_id': '0a813be3-5433-48a9-aae1-71cfc2018b69', 'sequence': '1'}
READY raw PTY fence received GIT_READY_9079fa73cb6243ebb24e0f2dfff827eb baseline bytes 42
READY initial pane_ack request {'pane_id': '8e5157a1-914b-4658-a2b6-5a6f2712e8c3', 'run_id': 'ca095e87-0f20-4a22-aedf-949d8f43ae95', 'sequence': '1'}
READY raw PTY fence received GIT_READY_dd0d367a2c294ad18dcd9acbec55825a baseline bytes 42
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/draft-lw-owner-adversarial-v4.py", line 138, in <module>
    if __name__=='__main__': main()
                             ^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/draft-lw-owner-adversarial-v4.py", line 136, in main
    for name in selected: {'aba':aba,'disconnect':disconnect,'run':run_change}[name](str(soda),str(cli),root/name,output/name)
                          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/draft-lw-owner-adversarial-v4.py", line 122, in run_change
    screen=frame(tty,'Target changed',log,'run-invalid',after=offset)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: run-invalid: 'Target changed' absent from completed screen: ['Local workspace', 'd11315b0 d11315b0-e6a7-474d-b76a-9e2cf4a06fcc  | /tmp/soda-owned-adversarial-v1fg6z90/run/old | ', '> old-only.txt', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', '', 'Read failed', 'Enter open  / search  o path  p project  Esc back  Ctrl+R records']

```

### t3-unit-v5

終了0、66.148秒。[receipt](evidence/t3-unit-v5.json)

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-tui --lib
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

warning: type `editor::Editor` is more private than the item `view::tab::local_workspace::Draft::editor`
  --> crates/tui/src/view/tab/local_workspace.rs:30:5
   |
30 |     pub editor: Editor,
   |     ^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::Draft::editor` is reachable at visibility `pub(in crate::view::tab)`
   |
note: but type `editor::Editor` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
  --> crates/tui/src/view/tab/local_workspace/editor.rs:28:1
   |
28 | pub(super) struct Editor {
   | ^^^^^^^^^^^^^^^^^^^^^^^^
   = note: `#[warn(private_interfaces)]` on by default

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

warning: `sodashitsu-tui` (lib test) generated 15 warnings
    Finished `release` profile [optimized] target(s) in 1m 03s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/597e747ed394b600/out/sodashitsu_tui-597e747ed394b600)

running 391 tests
test clipboard::tests::builds_the_wayland_commands_from_fixed_arguments ... ok
test clipboard::tests::requires_one_named_seat_from_the_compositor ... ok
test clipboard::tests::chooses_the_supported_mime_in_preference_order ... ok
test clipboard::tests::selects_the_declared_local_session_and_excludes_ssh_and_wsl ... ok
test connection::dropped_file::tests::body_reports_premature_source_close_and_requires_credit ... ok
test connection::dropped_file::tests::commit_receipt_loss_and_auth_change_keep_save_uncertain ... ok
test connection::dropped_file::tests::lane_bounds_inflight_chunks_and_cancel ... ok
test connection::dropped_file::tests::retired_ids_are_consumed_without_reopening_lane_and_offsets_are_exact ... ok
test connection::dropped_file::tests::saved_path_requires_current_managed_directory_and_safe_name ... ok
test connection::clipboard::tests::accepts_only_a_bounded_absolute_image_path_in_the_uploaded_format ... ok
test connection::git::tests::run_identity_and_unavailable_errors_fail_closed ... ok
test connection::git::tests::post_rejects_invalid_content_type_and_declared_oversize ... ok
test connection::git::tests::scoped_errors_distinguish_confirmed_loss_from_unavailable ... ok
test connection::git::tests::scoped_git_routes_pin_physical_connection_and_keep_body ... ok
test connection::git::tests::scoped_status_checks_run_and_pane_identity ... ok
test connection::git::tests::status_404_is_not_a_stopped_pane_and_cancel_drops_the_socket ... ok
test connection::local_workspace::tests::config_mismatched_operation_id_is_not_sent ... ok
test connection::local_workspace::tests::only_known_status_and_code_pairs_are_rejections ... ok
test connection::local_workspace::tests::response_headers_must_be_single_json_and_bounded ... ok
test connection::machine::tests::catalog_rejects_duplicate_rows_and_noncanonical_ids ... ok
test connection::machine::tests::only_enabled_online_rows_produce_expected_physical_binding ... ok
test connection::local_workspace::tests::numeric_loopback_uses_cookie_and_rejects_wrong_read_path_and_hash ... ok
test connection::machine::tests::owned_http_body_limit_and_cancel_drop_the_unix_stream ... ok
test connection::machine::tests::scope_rejects_each_changed_identity_and_invalid_capabilities ... ok
test connection::pane_arrangement::tests::begin_checks_owner_and_stopped_selection_with_other_live_run ... ok
test connection::local_workspace::tests::saved_receipt_must_match_document_and_sent_text ... ok
test connection::git::tests::envelopes_and_payloads_are_correlated_and_bounded ... ok
test connection::pane_transfer::tests::begun_rejects_duplicate_workspaces_and_long_labels ... ok
test connection::schedules::tests::revisions_reject_stale_snapshots_but_new_connections_start_fresh ... ok
test connection::tab::graph::tests::late_older_attempt_or_phase_cannot_replace_confirmed_receipt ... ok
test connection::pane_arrangement::tests::prepare_checks_runs_no_change_and_replace_hidden_live ... ok
test connection::pane_arrangement::tests::rejects_wrong_status_operation_and_unsorted_runs ... ok
test connection::pane_management::tests::before_requires_the_original_layout_selection_and_runs ... ok
test connection::git::tests::four_public_git_reads_send_scoped_correlated_bodies ... ok
test connection::pane_arrangement::tests::http_accepts_large_valid_reply_and_rejects_above_128k ... ok
test connection::pane_transfer::tests::malformed_and_wrong_operation_are_unknown ... ok
test connection::pane_management::tests::strict_status_shape_operation_and_timeout_classification ... ok
test clipboard::tests::reaps_a_real_helper_before_returning_from_cancel ... ok
test connection::schedules::tests::only_a_valid_current_error_is_an_explicit_rejection ... ok
test connection::pane_transfer::tests::prepared_binds_owner_destination_reserved_and_selected_run ... ok
test connection::tab::graph::tests::timed_out_form_request_still_drains_its_late_reply ... ok
test connection::tab::graph::tests::watch_coalesces_and_discards_a_read_older_than_the_notification ... ok
test connection::tab::inbox::sort_tests::occurred_time_descending_then_uuid_and_unknown_last ... ok
test connection::tab::inbox::tests::malformed_initial_and_active_events_are_not_empty_success ... ok
test connection::tab::inbox::tests::closing_pending_then_reopening_ignores_both_old_replies_and_old_events ... ok
test connection::tab::inbox::tests::unsubscribe_ack_requires_exact_matching_watch_and_a_success_result ... ok
test connection::tab::questions::tests::current_id_and_origin_are_required_and_response_is_sent_once ... ok
test connection::tab::tests::an_exact_terminal_is_located_in_its_workspace_even_when_not_active ... ok
test connection::git::tests::scoped_post_preserves_error_codes_and_bounds_streamed_body ... ok
test connection::tab::questions::tests::changes_during_a_read_refresh_the_list_before_presenting ... ok
test connection::tab::tests::input_and_control_replies_do_not_consume_one_another ... ok
test connection::tab::tests::input_requires_the_acknowledged_target_and_run ... ok
test connection::tab::questions::tests::replies_with_presentation_and_repeated_list_ids_are_rejected ... ok
test connection::tab::tests::label_metadata_does_not_change_selection_proof ... ok
test connection::tab::tests::restore_empty_and_changed_run_require_explicit_selection ... ok
test connection::tab::tests::arrangement_candidate_can_verify_before_paint_without_replacing_expected_run ... ok
test connection::tab::tests::one_packet_header_borrows_event_and_identity_without_choosing_a_frame_target_early ... ok
test connection::tab::tests::tab_selection_uses_the_current_workspaces_order_and_wraps ... ok
test connection::tab::tests::unrelated_tabs_do_not_rebind_the_selected_geometry ... ok
test connection::tab::tests::pane_candidate_does_not_replace_original_run_proof ... ok
test connection::tab::tests::workspace_choices_use_the_rendered_order_and_keep_the_shown_identity ... ok
test connection::tab::questions::tests::invalid_input_retains_current_question_and_unknown_outcome_clears_it ... ok
test connection::schedules::tests::timestamps_preserve_original_and_resolve_offsets_and_dst ... ok
test connection::tab::waiting::decisions::tests::an_explicit_failure_waits_for_a_read_and_a_replacement_can_stay_blocked ... ok
test connection::tab::waiting::decisions::tests::an_early_snapshot_after_timeout_cannot_release_the_write ... ok
test connection::tab::waiting::tests::waiting_subscribes_once_and_ignores_another_watch_and_older_snapshots ... ok
test connection::tab_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::tab::waiting::decisions::tests::receipt_and_publication_must_both_arrive_in_either_order ... ok
test connection::pane_management::tests::real_pane_http_preserves_grant_and_nullable_and_bounds_response ... ok
test connection::tests::response_requires_the_current_request_and_does_not_print_peer_messages ... ok
test connection::tab::waiting::tests::labels_cover_all_workspaces_and_track_membership_changes ... ok
test file_source::tests::framed_protocol_handles_short_reads_and_limits ... ok
test connection::workspace_management::tests::strict_context_and_result_classification ... ok
test connection::tab_management::tests::response_requires_status_and_operation_to_match ... ok
test file_source::tests::invalid_start_does_not_occupy_source_slot ... ok
test connection::tests::endpoint_accepts_only_a_numeric_loopback_origin_with_a_port ... ok
test connection::tests::input_reply_requires_the_exact_request_and_accepted_bytes ... ok
test graphics::tests::charges_are_shared_and_released_with_last_owner ... ok
test connection::workspace_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test graphics::tests::ancillary_and_indexed_transparency_are_decoded_without_metadata ... ok
test graphics::tests::kitty_chunks_are_bounded_and_place_below_text ... ok
test input::scrollback::tests::sgr_is_bounded_and_retains_epoch ... ok
test input::tests::a_local_prefix_has_a_deadline_even_without_another_key ... ok
test input::tests::a_split_paste_opener_or_utf8_key_is_unfinished_input ... ok
test input::extended::tests::workspace_search_controls_match_plain_and_csi_u_keys ... ok
test graphics::tests::sixel_respects_pixel_bounds_and_transparency ... ok
test input::tests::all_lowercase_bracket_text_survives_a_stale_escape_probe ... ok
test input::tests::an_unconfirmed_control_probe_releases_new_typing_and_keeps_local_quit ... ok
test input::tests::an_ambiguous_escape_probe_does_not_consume_new_bracket_text ... ok
test input::tests::another_typing_fragment_cannot_extend_the_ambiguous_control_deadline ... ok
test input::tests::committed_text_control_keys_and_utf8_survive_split_reads ... ok
test file_source::tests::source_pins_inode_and_checks_empty_and_last_block ... ok
test input::tests::cycles_only_for_active_prefix_keys_and_discards_a_started_old_paste ... ok
test file_source::tests::source_recheck_rejects_change_and_non_regular ... ok
test graphics::tests::sixel_work_limit_applies_across_images ... ok
test input::tests::an_incomplete_csi_from_before_activation_keeps_later_plain_text ... ok
test connection::tab::tests::retired_file_reply_does_not_steal_input_or_frames_on_real_socket ... ok
test input::tests::an_oversized_unconfirmed_string_releases_the_ordinary_bytes ... ok
test input::scrollback::tests::encodes_only_supported_tracking_and_coordinate_ranges ... ok
test graphics::tests::png_decode_rejects_trailing_bytes_and_preserves_alpha ... ok
test input::tests::delayed_paste_keeps_the_original_eligibility_and_its_body_boundary ... ok
test input::tests::delayed_reports_never_turn_into_pane_keys ... ok
test input::tests::each_partial_paste_start_remains_blocked_at_activation_even_after_timeout ... ok
test input::tests::encoding_uses_the_committed_pane_modes_and_a_single_paste_request ... ok
test input::tests::even_the_two_byte_csi_introducer_can_hold_a_late_reply ... ok
test input::tests::extended_characters_drop_invalid_formats_and_do_not_copy_response_bytes ... ok
test input::tests::extended_characters_started_before_activation_are_discarded_as_units ... ok
test input::tests::extended_characters_use_ordinary_terminal_bytes_at_every_split ... ok
test input::tests::extended_local_chords_use_the_original_modifiers_and_input_boundary ... ok
test input::tests::fragmented_terminal_string_replies_are_consumed_through_the_terminator ... ok
test input::tests::graph_window_extended_commands_are_not_folded_into_terminal_keys ... ok
test input::tests::incomplete_keys_and_paste_from_before_the_first_paint_are_not_replayed ... ok
test input::tests::malformed_paste_has_no_transferable_body ... ok
test input::tests::only_live_unwrapped_control_v_is_a_clipboard_request ... ok
test input::tests::ordinary_cursor_and_status_reports_are_not_keys ... ok
test input::tests::overlong_terminal_replies_discard_their_tails_without_buffering ... ok
test input::tests::oversized_paste_discards_the_entire_body_and_recovers_once ... ok
test input::tests::paste_is_literal_even_across_a_split_end_marker ... ok
test input::tests::real_string_reports_can_still_complete_after_activation_in_separate_reads ... ok
test input::tests::split_malformed_extended_input_is_discarded_before_the_next_key ... ok
test input::tests::split_sgr_uses_the_epoch_at_its_first_escape ... ok
test input::tests::stale_escape_leaves_unrecognized_string_introducers_as_typing ... ok
test input::tests::string_reports_keep_every_split_across_activation ... ok
test input::tests::tab_management_overlay_escape_and_paste_remain_distinct ... ok
test connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit ... ok
test input::tests::timing_out_an_activation_probe_preserves_a_split_utf8_character ... ok
test interactive::tests::a_painted_stopped_tab_enables_only_local_navigation ... ok
test input::tests::waits_for_escape_and_sequences_then_routes_only_keys ... ok
test interactive::tests::an_unfinished_outer_paste_is_not_an_idle_input ... ok
test interactive::tests::batch_keeps_first_boundary_candidates_in_order ... ok
test interactive::tests::cancelling_reserved_file_preserves_only_queued_normal_input ... ok
test interactive::tests::clipboard_reserves_its_position_and_releases_unused_capacity ... ok
test interactive::tests::batch_preserves_key_mouse_and_release_order_and_old_mouse_bytes ... ok
test interactive::tests::file_ack_and_rejection_release_reservation_unknown_discards_old_queue ... ok
test interactive::tests::arrangement_chord_and_replace_confirmation_require_distinct_reads ... ok
test interactive::tests::fixed_pane_chord_notifies_and_preserves_same_read_input ... ok
test interactive::tests::fork_modal_consumes_only_a_fresh_confirm_or_cancel_and_never_pastes ... ok
test interactive::tests::git_overlay_quarantines_paste_mouse_and_preexisting_input ... ok
test interactive::tests::graph_extended_entry_and_tag_keys_preserve_modifiers ... ok
test interactive::tests::graph_extended_printable_keys_are_local_form_input ... ok
test interactive::tests::focus_direction_requires_a_running_workspace_view_and_unmodified_keys ... ok
test interactive::tests::file_chord_preserves_prior_read_and_reservation_orders_later_input ... ok
test interactive::tests::graph_window_keeps_split_paste_and_close_in_the_window_batch ... ok
test interactive::tests::history_overlay_routes_keys_and_never_pastes_into_pane ... ok
test interactive::tests::machine_open_discards_the_whole_read_and_partial_paste ... ok
test interactive::tests::graph_overlay_quarantines_existing_input_and_routes_paste_locally ... ok
test interactive::tests::machine_open_quarantines_partial_paste_and_utf8_across_reads ... ok
test interactive::tests::mouse_budget_counts_in_flight_and_only_coalesces_adjacent_matching_moves ... ok
test interactive::tests::only_a_painted_workspace_tab_accepts_the_zoom_chord ... ok
test interactive::tests::only_enabled_ready_input_routes_unmodified_tab_navigation_keys ... ok
test interactive::tests::machine_picker_and_disconnected_keep_cancel_open_and_quit_local ... ok
test interactive::tests::opening_gate_discards_keys_but_keeps_quit_and_cancel ... ok
test interactive::tests::fills_the_byte_limit_without_truncating_or_merging_pastes ... ok
test interactive::tests::question_form_stale_escape_and_split_extended_key_stay_stale ... ok
test interactive::tests::schedule_overlay_keeps_keys_and_multiline_paste_out_of_pane ... ok
test interactive::tests::machine_reopen_requires_both_chord_bytes_to_be_eligible ... ok
test interactive::tests::selection_pause_preserves_working_capacity_and_discards_queued_input ... ok
test interactive::tests::local_workspace_open_and_modal_keys_are_isolated ... ok
test interactive::tests::splits_require_a_painted_workspace_tab_and_unmodified_direction_keys ... ok
test interactive::tests::tab_management_chords_reach_fixed_and_stopped_tabs ... ok
test interactive::tests::ownership_switch_clears_opening_gate_and_new_input_works ... ok
test interactive::tests::pane_chord_and_confirmation_batches_are_distinct ... ok
test interactive::tests::question_form_batches_keys_and_pastes_and_drops_pre_paint_bytes ... ok
test interactive::tests::question_form_extended_text_and_edit_keys_are_delivered_without_alt_or_meta ... ok
test interactive::tests::tab_management_overlays_consume_keys_pastes_and_cancel ... ok
test interactive::tests::question_form_redraw_preserves_edits_and_marks_old_decisions ... ok
test interactive::tests::machine_reopen_rejects_backlog_and_keeps_fresh_disconnected_controls ... ok
test interactive::tests::queues_at_most_one_active_request_and_bounds_pending_jobs ... ok
test interactive::tests::waiting_list_uses_the_existing_hotkey_and_a_separate_input_boundary ... ok
test interactive::tests::question_keys_use_the_painted_overlay_and_reject_modified_enter ... ok
test interactive::tests::question_form_long_utf8_paste_across_reads_is_bounded ... ok
test interactive::tests::workspace_picker_consumes_only_local_keys_after_it_is_displayed ... ok
test interactive::tests::worktree_branch_editor_preserves_key_order_and_consumes_bracketed_paste ... ok
test navigation::tests::directional_neighbours_use_the_closest_matching_split_and_first_running_leaf ... ok
test navigation::tests::uses_the_split_order_and_skips_apps_in_the_current_tab ... ok
test connection::tab::graph::tests::obsolete_large_read_results_are_evicted_before_mutation_results ... ok
test projection::tests::decodes_the_event_independently_of_order_without_relaxing_the_object_format ... ok
test projection::tests::current_row_metadata_is_required_and_consistent ... ok
test projection::tests::an_already_classified_frame_still_checks_its_tag_and_complete_transaction ... ok
test projection::tests::preserves_combining_marks_on_a_producer_tab_and_rejects_extra_base_glyphs ... ok
test projection::tests::native_trailing_tab_is_trimmed_for_copy_search_and_line_end ... ok
test projection::tests::graphics_browse_horizontal_clip_uses_source_and_destination_columns ... ok
test projection::tests::native_commit_ignores_optional_graphics_and_paints_text ... ok
test projection::tests::compact_row_keys_preserve_the_exact_spelling_and_support_other_text_keys ... ok
test projection::tests::browse_geometry_uses_same_rows_for_hits_and_graphics ... ok
test projection::tests::graphics_plan_uses_active_buffer_and_excludes_history ... ok
test projection::tests::search_repeats_in_both_directions_and_wraps ... ok
test projection::tests::scrollback_selection_copy_wrap_unicode_search_and_stale_keys ... ok
test projection::tests::invalid_reused_width_and_repeated_keys_leave_the_previous_snapshot_available ... ok
test projection::tests::search_wraps_back_to_a_single_match ... ok
test projection::tests::commits_current_producer_rows_and_reuses_only_referenced_delta_rows ... ok
test projection::tests::copy_distinguishes_padding_real_space_and_combining_glyphs ... ok
test projection::tests::rejects_wrong_run_incomplete_and_unsafe_rows_before_publishing ... ok
test projection::tests::graphics_plan_requires_complete_visible_cells_and_preserves_wide_text ... ok
test interactive::tests::local_workspace_split_paste_and_extended_keys_are_local_and_bounded ... ok
test projection::tests::selection_rejects_changed_intermediate_row_and_clamps_top_after_resize ... ok
test projection::tests::tab_pane_paints_only_its_assigned_cells_and_clips_a_wide_edge ... ok
test projection::tests::tab_cursor_maps_into_the_visible_region_and_respects_hidden_or_clipped_cells ... ok
test tab_layout::tests::splits_nested_axes_with_the_existing_rounding_and_keeps_one_global_header ... ok
test tab_layout::tests::zoom_uses_the_entire_grid_and_tiny_regions_never_underflow ... ok
test projection::tests::invalid_or_missing_graphics_does_not_discard_text_commit ... ok
test tty::tests::an_incomplete_cursor_reply_does_not_consume_the_quit_prefix ... ok
test tty::tests::capability_evidence_is_bounded_and_exact ... ok
test tty::tests::aborted_frame_ledger_retains_only_targeted_cleanup ... ok
test projection::tests::uses_the_active_buffer_and_keeps_the_cursor_in_a_short_viewport ... ok
test tty::tests::image_candidates_require_explicit_sixel_and_no_multiplexer ... ok
test tty::tests::kitty_probe_is_a_decodable_png ... ok
test tty::tests::mouse_replies_keep_unsupported_and_permanent_states_distinct ... ok
test tty::tests::contradictory_mouse_replies_fall_back_or_roll_back ... ok
test tty::tests::mouse_permanent_conflict_never_changes_the_terminal ... ok
test projection::tests::metadata_exhaustion_keeps_text_and_later_graphics_recover ... ok
test projection::tests::unchanged_graphics_reuses_current_asset_and_bad_png_keeps_only_marker ... ok
test tty::tests::mode_queries_ignore_partial_and_unrelated_input ... ok
test tty::tests::osc_copy_survives_caller_cancellation_before_restore ... ok
test projection::tests::missing_graphics_clears_previously_drawable_image ... ok
test tty::tests::mouse_mismatched_verification_rolls_back_and_checks_previous_modes ... ok
test file_source::tests::host_poll_reply_retains_partial_header_and_body_across_cancellation ... ok
test tty::tests::pane_image_candidates_respect_other_panes_ownership ... ok
test tty::tests::resize_discards_stale_replies_even_if_grid_returns_and_timeout_is_final ... ok
test tty::tests::resize_reports_inside_a_paste_started_before_capability_are_ignored ... ok
test view::tab::agent_fork::notice::tests::notice_result_and_reason_precede_the_long_checkout_path ... ok
test tty::tests::mouse_lease_restores_exclusive_tracking_and_encoding ... ok
test view::tab::agent_fork::tests::exiting_retires_the_notice_before_waiting_for_the_clipboard ... ok
test view::tab::agent_fork::tests::leaving_before_a_fork_result_is_drawn_preserves_the_receipt ... ok
test projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe ... ok
test view::tab::agent_fork::branch::tests::branch_editing_preserves_unicode_boundaries_and_rejects_invalid_pastes ... ok
test view::tab::agent_fork::worktree::tests::path_on_exit_is_escaped_and_branch_view_does_not_split_a_character ... ok
test view::tab::file_transfer::tests::editor_add_delete_and_inspect_boundaries ... ok
test view::tab::file_transfer::tests::paste_keeps_complete_ordered_paths_and_quotes ... ok
test view::tab::file_transfer::tests::confirmation_is_one_fresh_unmodified_key ... ok
test view::tab::file_transfer::tests::remote_hold_is_remaining_time_and_never_zero_or_late ... ok
test view::tab::file_transfer::tests::target_identity_allows_new_buffer_but_not_new_run_or_socket ... ok
test view::tab::git::tests::changing_mode_or_back_invalidates_all_older_reads ... ok
test view::tab::git::tests::distinct_same_path_rows_and_navigation_are_preserved ... ok
test view::tab::file_transfer::tests::sent_prefix_alone_gets_ack_or_unknown ... ok
test view::tab::git::tests::enter_then_escape_in_one_batch_clears_unsent_read ... ok
test view::tab::git::tests::history_pan_and_selection_survive_a_diff_round_trip ... ok
test view::tab::git::tests::local_project_invalidation_keeps_diff_back_then_close_and_notice ... ok
test view::tab::git::tests::remote_git_heading_identifies_the_selected_machine ... ok
test view::tab::git::tests::switching_diff_never_displays_previous_patch_while_loading ... ok
test view::tab::git::tests::remote_refresh_keeps_the_same_diff_on_ordinary_failure_and_invalidates_on_owner_loss ... ok
test view::tab::graph::connection_render_tests::both_link_and_fork_connect_to_the_correct_side_after_nodes_are_drawn ... ok
test view::tab::graph::connection_render_tests::vertically_separated_nodes_keep_both_routes_visible_in_final_cells ... ok
test view::tab::git::tests::repository_disappearance_clears_all_cached_content ... ok
test view::tab::graph::forms::tests::conflict_reads_again_and_preserves_draft_without_resending ... ok
test view::tab::git::tests::diff_scroll_and_control_characters_are_safe ... ok
test view::tab::graph::forms::tests::escape_during_add_closes_without_losing_payload_or_late_receipt ... ok
test view::tab::graph::forms::tests::late_update_reply_does_not_fence_current_form_input ... ok
test view::tab::graph::connection_render_tests::visible_node_text_keeps_child_counts_and_distinguishes_apps ... ok
test view::tab::graph::forms::tests::paste_only_edits_text_and_narrow_output_filters_controls ... ok
test view::tab::graph::forms::tests::review_transition_fences_the_tail_of_a_single_batch ... ok
test view::tab::graph::forms::tests::stale_graph_cannot_confirm_mutation ... ok
test view::tab::graph::forms::tests::add_requires_separate_review_and_freezes_payload ... ok
test view::tab::graph::forms::tests::text_cursor_edits_unicode_without_executing_pasted_enter ... ok
test view::tab::graph::forms::tests::app_only_tabs_remain_targets_but_apps_never_become_endpoint_choices ... ok
test view::tab::graph::forms::tests::unknown_never_continues_and_partial_requires_explicit_action ... ok
test view::tab::graph::layout::tests::labels_strip_terminal_and_direction_controls_and_clip_wide_characters ... ok
test view::tab::graph::layout::tests::node_and_background_drags_survive_own_redraw_and_never_click_after_motion ... ok
test view::tab::graph::layout::tests::resize_invalidates_gesture_and_extreme_segments_are_clipped ... ok
test view::tab::graph::tests::ids_names_keyboard_and_narrow_screen_are_visible_without_control_injection ... ok
test view::tab::graph::window::tests::mouse_coordinates_are_limited_to_the_window_and_exclude_history ... ok
test view::tab::graph::window::tests::queued_mouse_requires_a_sent_press_and_current_generation ... ok
test view::tab::history::tests::changed_project_cannot_be_restored_by_changing_it_back ... ok
test view::tab::history::tests::child_focus_then_explicit_return_to_original_is_not_overwritten ... ok
test view::tab::history::tests::display_treats_session_fields_as_text ... ok
test view::tab::history::tests::focus_change_then_return_invalidates_the_original_selection ... ok
test view::tab::history::tests::narrow_view_keeps_selected_title_path_tail_and_utc_time ... ok
test view::tab::history::tests::path_pages_distinguish_equal_tails_and_return_to_tail ... ok
test view::tab::history::tests::selection_is_cleared_after_connection_failure ... ok
test view::tab::inbox::tests::details_extend_collisions_ignore_duplicates_and_obey_width ... ok
test view::tab::inbox::tests::identity_reconciliation_retains_selection_across_reordering ... ok
test view::tab::inbox::tests::missing_and_future_occurrence_are_unknown ... ok
test view::tab::inbox::tests::moved_or_replaced_row_clears_selection_without_auto_selecting_another ... ok
test view::tab::inbox::tests::strips_terminal_controls_and_bidi_but_keeps_unicode ... ok
test view::tab::local_workspace::editor::tests::edits_cannot_leave_cursor_inside_new_crlf ... ok
test view::tab::local_workspace::editor::tests::preserves_mixed_line_endings_and_moves_crlf_atomically ... ok
test view::tab::local_workspace::editor::tests::vertical_motion_retains_display_column_across_short_lines ... ok
test view::tab::local_workspace::editor::tests::visible_controls_and_bidi_use_the_rendered_cell_width ... ok
test view::tab::local_workspace::files::tests::fresh_read_keeps_original_and_uses_shorter_lease ... ok
test view::tab::local_workspace::files::tests::late_saved_updates_record_but_not_retired_or_changed_draft ... ok
test view::tab::local_workspace::files::tests::observed_run_loss_is_distinct_from_transport_failure ... ok
test view::tab::local_workspace::files::tests::observed_status_never_moves_backwards_or_changes_document ... ok
test view::tab::local_workspace::files::tests::rejected_save_is_distinct_from_unknown_and_preserves_attempt ... ok
test view::tab::local_workspace::files::tests::retiring_reads_keeps_pending_save_record_observable ... ok
test view::tab::local_workspace::files::tests::definitely_not_sent_allows_same_draft_but_unknown_does_not ... ok
test view::tab::local_workspace::project::tests::aba_and_owner_loss_are_permanent_but_old_journal_is_retained ... ok
test view::tab::local_workspace::editor::tests::paste_is_atomic_and_preserves_bytes ... ok
test view::tab::local_workspace::files::tests::unknown_save_requires_status_or_forget_and_never_reuses_document ... ok
test view::tab::local_workspace::files::tests::stale_read_error_cannot_retire_new_read ... ok
test view::tab::local_workspace::project::tests::uncertain_remains_unresolved_until_the_same_operation_settles ... ok
test view::tab::local_workspace::project::tests::unknown_does_not_repost_and_generation_fences_journal ... ok
test view::tab::local_workspace::project::tests::own_generation_change_and_matching_publication_can_be_adopted ... ok
test view::tab::local_workspace::render::tests::crlf_is_a_break_but_bare_carriage_return_is_visible ... ok
test view::tab::local_workspace::project::tests::preflight_rejects_project_generation_or_connection_change ... ok
test view::tab::local_workspace::tests::adoption_attempt_is_per_operation_and_rejects_old_completion ... ok
test view::tab::local_workspace::tests::confirmed_run_loss_retires_screen_and_authority_but_keeps_records ... ok
test view::tab::local_workspace::tests::late_saved_does_not_clear_other_owner_or_edited_draft ... ok
test view::tab::local_workspace::ui::tests::dirty_quit_and_discard_default_to_keep_editing ... ok
test view::tab::local_workspace::ui::tests::dirty_quit_confirmation_remains_usable_during_mutation ... ok
test view::tab::local_workspace::render::tests::clipped_wide_and_tab_cells_keep_following_columns ... ok
test view::tab::local_workspace::ui::tests::empty_workspace_name_keeps_short_and_full_id_in_heading ... ok
test view::tab::local_workspace::ui::tests::project_confirmation_starts_with_continue_and_never_submits_on_enter ... ok
test view::tab::local_workspace::ui::tests::invalidation_retires_old_listing_and_project_return ... ok
test view::tab::local_workspace::ui::tests::records_cancels_confirm_and_returns_to_stable_screen ... ok
test view::tab::local_workspace::ui::tests::search_mode_and_case_are_explicit_and_controls_are_not_query_text ... ok
test view::tab::local_workspace::ui::tests::status_and_forget_are_disabled_during_http_wait ... ok
test projection::tests::enforces_frame_transaction_and_combined_retention_limits ... ok
test connection::git::tests::unsupported_remote_starts_no_git_or_status_or_project_connection ... ok
test connection::machine::tests::remote_legacy_http_rejects_before_connecting_to_a ... ok
test projection::tests::large_wire_with_many_valid_spans_draws_within_metadata_budget ... ok
test view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key ... ok
test projection::tests::selection_limit_does_not_allow_a_partial_copy ... ok
test connection::pane_arrangement::tests::http_sends_once_and_preserves_grant ... ok
test view::tab::local_workspace::files::tests::changed_run_is_rejected_before_scope_between_requests_and_after_reply ... ok
test view::tab::machine::ownership_tests::file_switch_cancel_send_failure_preserves_typed_unknown_result ... ok
test view::tab::machine::ownership_tests::managed_child_requires_exact_new_run_and_layout_before_display ... ok
test view::tab::machine::ownership_tests::real_viewer_quarantines_the_whole_browse_boundary_read ... ok
test view::tab::machine::ownership_tests::file_returning_reserves_only_after_restored_frame_ack_and_starts_recheck ... ok
test view::tab::machine::ownership_tests::file_chunk_and_credit_events_only_write_when_heading_changes ... ok
test view::tab::machine::ownership_tests::remote_git_capability_gates_open_before_input_is_suspended ... ok
test view::tab::machine::ownership_tests::arrangement_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::ownership_tests::redisplaying_same_tab_keeps_tab_return_but_changing_scope_clears_it ... ok
test view::tab::machine::ownership_tests::tab_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::ownership_tests::remote_unsupported_git_keeps_same_read_keys_for_the_current_pane ... ok
test view::tab::machine::tests::cancelled_candidate_keeps_disconnected_origin_reason_and_target ... ok
test view::tab::machine::ownership_tests::workspace_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys ... ok
test view::tab::machine::tests::list_follows_cursor_and_filters_control_characters ... ok
test view::tab::machine::tests::catalog_failure_keeps_local_and_reconnect_distinguishes_offline_from_changed ... ok
test view::tab::machine::ownership_tests::real_viewer_cursor_respects_the_shared_body_and_rail ... ok
test view::tab::machine::tests::picker_transport_keeps_live_restorable_and_preserves_disconnected_reason ... ok
test view::tab::machine::ownership_tests::transfer_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::ownership_tests::workspace_management_start_quarantines_same_read ... ok
test view::tab::machine::ownership_tests::unsupported_workspace_management_keeps_same_read_keys ... ok
test view::tab::machine::tests::unauthorized_while_picking_overrides_live_and_cancel_does_not_restore ... ok
test view::tab::machine::ownership_tests::real_viewer_rail_drag_clamps_outside_and_does_not_mix_gestures ... ok
test view::tab::machine::tests::same_target_from_another_realm_is_not_the_same_clipboard_owner ... ok
test view::tab::pane_arrangement::tests::frame_identifies_source_peer_edge_and_scrolls_to_last_of_64 ... ok
test view::tab::pane_arrangement::tests::phase_transition_drops_same_read_and_replace_requires_single_y ... ok
test view::tab::pane_arrangement::tests::ratio_uses_nearest_axis_and_draft ... ok
test view::tab::pane_arrangement::tests::replace_n_cancels_even_when_read_contains_other_keys ... ok
test view::tab::pane_management::tests::close_accepts_only_a_distinct_physical_y_read ... ok
test view::tab::pane_transfer::tests::colliding_ids_show_enlarge_and_block_confirmation_but_allow_cancel ... ok
test view::tab::pane_transfer::tests::confirmation_requires_one_fresh_key_and_rejects_paste ... ok
test view::tab::pane_transfer::tests::five_rows_show_identity_before_long_names_and_cancel_survives_small_size ... ok
test view::tab::pane_transfer::tests::kind_transition_discards_tail_and_collision_ids_extend ... ok
test view::tab::questions::form::tests::empty_optional_text_is_omitted_without_dropping_empty_edit_or_showing_condition ... ok
test view::tab::questions::form::tests::focused_choice_rank_and_table_rows_follow_keyboard ... ok
test view::tab::questions::form::tests::long_text_cursor_is_visible_after_edit_and_manual_scroll ... ok
test view::tab::questions::form::tests::form_view_handles_conditions_other_comments_rank_table_and_paste ... ok
test view::tab::questions::form::tests::optional_empty_multi_is_omitted_and_blank_other_is_rejected ... ok
test view::tab::questions::form::tests::same_read_edits_keep_draft_and_discard_decisions_without_validation ... ok
test view::tab::questions::tests::question_text_wraps_to_cells_and_only_prints_text ... ok
test view::tab::schedule::tests::delayed_save_and_other_operations_do_not_close_a_new_draft ... ok
test view::tab::questions::form::tests::tiny_terminal_and_resize_preserve_draft_and_focus ... ok
test view::tab::questions::form::tests::oversize_paste_does_not_modify_draft_and_sets_error ... ok
test view::tab::schedule::tests::multiline_paste_and_escape_are_local_to_edit ... ok
test view::tab::schedule::tests::multiline_body_wraps_and_keeps_the_cursor_line_visible ... ok
test view::tab::schedule::tests::delete_confirmation_is_bound_to_selected_id ... ok
test view::tab::schedule::tests::save_reply_cannot_close_a_draft_changed_while_saving ... ok
test view::tab::scrollback::tests::owner_distinguishes_realm_socket_scope_run_and_buffer ... ok
test view::tab::tab_management::draft::tests::unicode_editing_rejects_whole_invalid_insert ... ok
test view::tab::tab_management::tests::confirmation_is_explicit_and_labels_cannot_inject_terminal_commands ... ok
test view::tab::tests::ack_waits_for_the_cursor_tail_of_the_same_frame ... ok
test view::tab::tests::frame_queue_allows_another_pane_but_rejects_same_owner_or_pause ... ok
test view::tab::tests::graphics_frame_failure_or_signal_never_acknowledges ... ok
test tty::tests::mouse_interrupted_setting_keeps_restoration_ledger ... ok
test view::tab::tests::history_admission_rejects_queued_run_events ... ok
test view::tab::waiting::tests::same_rank_cannot_select_a_different_live_notice ... ok
test view::tab::workspace_management::tests::workspace_return_is_scoped_to_the_child_and_focus_races_fail ... ok
test view::tab::workspace_management::tests::confirmation_shows_impact_and_sanitizes_label ... ok
test view::tests::an_expired_projection_is_ready_before_the_timer_driver_ticks ... ok
test view::tests::heading_marks_use_the_filtered_visible_width ... ok
test view::tests::resize_during_ack_waits_for_the_same_send_once ... ok
test view::tests::pre_ack_rejects_queued_and_unexpected_frames_before_following_invalidation ... ok
test view::tab::machine::ownership_tests::file_reply_wakes_its_own_lane_and_unowned_reply_is_rejected ... ok
test view::tab::machine::ownership_tests::overlay_return_republishes_current_owner_and_file_chord_reopens_after_input ... ok
test view::tab::machine::ownership_tests::real_viewer_discards_browse_when_the_same_run_changes_buffer ... ok
test view::tab::machine::ownership_tests::real_viewer_preserves_same_read_key_and_mouse_order ... ok
test view::tab::machine::ownership_tests::file_open_witness_returns_after_background_pane_last_ack ... ok
test view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input ... ok
test view::tab::machine::ownership_tests::failed_remote_source_cancels_old_stage_and_keeps_normal_input_usable ... ok
test view::tab::machine::ownership_tests::remote_file_pipeline_waits_for_all_chunk_acks_before_one_commit ... ok
test tty::tests::mouse_unanswered_queries_do_not_start_a_lease ... ok
test projection::tests::copy_and_search_stop_at_their_independent_budgets ... ok
test tty::tests::osc_zero_byte_write_is_not_sent ... ok
test view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output ... ok
test view::tab::tests::graphics_frame_writes_the_tty_tail_before_acknowledging ... ok
test tty::tests::osc_partial_write_is_unknown_and_terminates_the_string ... ok
test view::tab::machine::ownership_tests::file_owner_switch_discards_old_queue_and_resumes_new_pane_input ... ok
test tty::tests::restores_the_actual_tty_after_a_blocked_draw ... ok

test result: ok. 391 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.44s


```

### t4-editor-fixture-v1

終了0、7.195秒。[receipt](evidence/t4-editor-fixture-v1.json)

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/run-private-command-v1.py python3 scripts/smoke_terminal_local_workspace.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t4-normal-v1/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t4-normal-v1/sodactl /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/t4-editor-v1-output editor
READY initial pane_ack request {'pane_id': '1255d55c-bf64-4b3f-8d79-bf08f90ee5bd', 'run_id': 'a12b8c2e-bd66-46de-bb98-dc763216fd25', 'sequence': '1'}
READY raw PTY fence received GIT_READY_d57e342fbc98480995d073d50be0134f baseline bytes 42
Selected local workspace cases completed: editor

```

### t3-nc-run-loss-v5

終了101、68.627秒。[receipt](evidence/t3-nc-run-loss-v5.json)

```text
$ /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-tui --lib view::tab::local_workspace::files::tests::observed_run_loss_is_distinct_from_transport_failure -- --exact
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

warning: type `editor::Editor` is more private than the item `view::tab::local_workspace::Draft::editor`
  --> crates/tui/src/view/tab/local_workspace.rs:30:5
   |
30 |     pub editor: Editor,
   |     ^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::Draft::editor` is reachable at visibility `pub(in crate::view::tab)`
   |
note: but type `editor::Editor` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
  --> crates/tui/src/view/tab/local_workspace/editor.rs:28:1
   |
28 | pub(super) struct Editor {
   | ^^^^^^^^^^^^^^^^^^^^^^^^
   = note: `#[warn(private_interfaces)]` on by default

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

warning: `sodashitsu-tui` (lib test) generated 15 warnings
    Finished `release` profile [optimized] target(s) in 1m 08s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/597e747ed394b600/out/sodashitsu_tui-597e747ed394b600)

running 1 test
test view::tab::local_workspace::files::tests::observed_run_loss_is_distinct_from_transport_failure ... FAILED

failures:

---- view::tab::local_workspace::files::tests::observed_run_loss_is_distinct_from_transport_failure stdout ----

thread 'view::tab::local_workspace::files::tests::observed_run_loss_is_distinct_from_transport_failure' (2841392) panicked at crates/tui/src/view/tab/local_workspace/files.rs:513:9:
assertion failed: matches!(classify_run(Ok(false)), Err(WorkspaceError::TargetChanged))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::local_workspace::files::tests::observed_run_loss_is_distinct_from_transport_failure

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 390 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`

```

### t3-nc-run-loss-v5-same-positive

終了0、0.003秒。[receipt](evidence/t3-nc-run-loss-v5-same-positive.json)

```text
$ /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/t3-positive-tests-v5/tui-tests view::tab::local_workspace::files::tests::observed_run_loss_is_distinct_from_transport_failure --exact

running 1 test
test view::tab::local_workspace::files::tests::observed_run_loss_is_distinct_from_transport_failure ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 390 filtered out; finished in 0.00s


```

run lossの判定だけをUnknownへ戻す負対照は意図したmatches assertで終了101。元bytes/modeと全1878入力の凍結一致を復元し、同じ保存済み正例c27882e5...の同試験が再通過。TUIテスト共有target内のlibtestは負対照なので以後は保存済み正例またはcargo再ビルドを使う。

### t3-normal-build-v5

終了0、241.058秒。[receipt](evidence/t3-normal-build-v5.json)

```text
$ /home/asaomaro/.cargo/bin/cargo build --release --locked -p sodashitsu-server --bin soda
warning: unused import: `STANDARD`
 --> third_party/alacritty_terminal/src/term/kitty_graphics.rs:5:69
  |
5 |     engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
  |                                                                     ^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

   Compiling sodashitsu-management-client v0.1.0 (/workspaces/sodashiitsu-rust/crates/management-client)
warning: `alacritty_terminal` (lib) generated 1 warning (run `cargo fix --lib -p alacritty_terminal` to apply 1 suggestion)
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
   Compiling sodashitsu-tui v0.1.0 (/workspaces/sodashiitsu-rust/crates/tui)
   Compiling sodashitsu-preview-helper v0.1.0 (/workspaces/sodashiitsu-rust/crates/preview-helper)
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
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

warning: type `editor::Editor` is more private than the item `view::tab::local_workspace::Draft::editor`
  --> crates/tui/src/view/tab/local_workspace.rs:30:5
   |
30 |     pub editor: Editor,
   |     ^^^^^^^^^^^^^^^^^^ field `view::tab::local_workspace::Draft::editor` is reachable at visibility `pub(in crate::view::tab)`
   |
note: but type `editor::Editor` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
  --> crates/tui/src/view/tab/local_workspace/editor.rs:28:1
   |
28 | pub(super) struct Editor {
   | ^^^^^^^^^^^^^^^^^^^^^^^^
   = note: `#[warn(private_interfaces)]` on by default

warning: type `ProjectRecord` is more private than the item `WorkspacePersistent::config`
   --> crates/tui/src/view/tab/local_workspace.rs:127:5
    |
127 |     pub config: Option<project::ProjectRecord>,
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ field `WorkspacePersistent::config` is reachable at visibility `pub(in crate::view::tab)`
    |
note: but type `ProjectRecord` is only usable at visibility `pub(in crate::view::tab::local_workspace)`
   --> crates/tui/src/view/tab/local_workspace/project.rs:48:1
    |
 48 | pub(super) struct ProjectRecord {
    | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^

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

warning: function `write_frame` is never used
   --> crates/tui/src/file_source.rs:192:4
    |
192 | fn write_frame<T: Serialize>(out: &mut impl Write, value: &T) -> io::Result<()> {
    |    ^^^^^^^^^^^

warning: function `pane_body` is never used
   --> crates/tui/src/screen.rs:281:15
    |
281 | pub(crate) fn pane_body(
    |               ^^^^^^^^^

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

warning: method `cursor` is never used
  --> crates/tui/src/view/tab/local_workspace/editor.rs:55:19
   |
35 | impl Editor {
   | ----------- method in this implementation
...
55 |     pub(super) fn cursor(&self) -> usize {
   |                   ^^^^^^

warning: field `0` is never read
   --> crates/tui/src/view/tab/local_workspace/files.rs:204:14
    |
204 |     Rejected(String),
    |     -------- ^^^^^^
    |     |
    |     field in this variant
    |
    = note: `SaveFinish` has a derived impl for the trait `Debug`, but this is intentionally ignored during dead code analysis
help: consider changing the field to be of unit type to suppress this warning while preserving the field numbering, or remove the field
    |
204 -     Rejected(String),
204 +     Rejected(()),
    |

warning: methods `project` and `path` are never used
   --> crates/tui/src/view/tab/local_workspace/ui.rs:120:12
    |
 90 | impl Ui {
    | ------- methods in this implementation
...
120 |     pub fn project(&self) -> Option<&str> {
    |            ^^^^^^^
...
123 |     pub fn path(&self) -> &f::RelativePath {
    |            ^^^^

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
warning: unused import: `OriginHints`
 --> crates/server/src/runtime/panes/pane_management.rs:7:43
  |
7 |     CloseImpact, ClosePlan, DisplayedRun, OriginHints, PaneLabelCheck,
  |                                           ^^^^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-tui` (lib) generated 19 warnings
warning: use of deprecated method `std::sync::atomic::Atomic::<usize>::fetch_update`: renamed to `try_update` for consistency
   --> crates/server/src/runtime/terminal_files/opener.rs:117:14
    |
117 |             .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
    |              ^^^^^^^^^^^^
    |
    = note: `#[warn(deprecated)]` on by default
help: replace the use of the deprecated method
    |
117 -             .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
117 +             .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
    |

warning: method `stop` is never used
   --> crates/server/src/runtime/dropped_files/ingress.rs:293:31
    |
280 | impl StreamingSave {
    | ------------------ method in this implementation
...
293 |     pub(in crate::runtime) fn stop(&self) -> Stop {
    |                               ^^^^
    |
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: field `candidate` is never read
  --> crates/server/src/runtime/terminal_files/mod.rs:48:5
   |
45 | struct Record {
   |        ------ field in this struct
...
48 |     candidate: Candidate,
   |     ^^^^^^^^^

warning: `sodashitsu-server` (lib) generated 4 warnings (run `cargo fix --lib -p sodashitsu-server` to apply 2 suggestions)
    Finished `release` profile [optimized] target(s) in 4m 00s

```

通常serverのbuildはt3-v5全凍結が前後一致。配布pair v2へ保存後、実TTY run復帰fixtureを設計115の明示再選択へ訂正し、Pythonだけの差分をt4-v2として再凍結した。Rust/Cargo/web資産は同一であり製品再ビルドは不要。各pairと両freezeの関係はmanifest/evidenceへ記録する。

## T4 public v2 — 確認済みrun退役の通過と再選択fixture調整

run交代のTarget changed/旧rows退役まで通過し、通常PJ・応答喪失・ABA・物理切断も通過。元run消失後の「新しい入力を選ぶ」画面で、非選択の通常文字と直後のprefixを別writeで送ったため同じreadに併合され、移行時の入力隔離でprefixごと破棄された。非選択文字をone_outer_readで明示的に消費してから、新しい操作readで選択するfixtureへ訂正する。旧入力を通す製品修正はしない。

```text
$ python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/run-owned-git-command-v2.py t4-public-v2 python3 scripts/smoke_terminal_local_workspace.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t4-normal-v2/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t4-normal-v2/sodactl /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/t4-public-v2-output
READY initial pane_ack request {'pane_id': '39011af8-641e-4937-8de6-315c9c816ca1', 'run_id': '80521a1d-100d-415b-a8bb-05f6f6b14ca5', 'sequence': '1'}
READY raw PTY fence received GIT_READY_4ff4f52cc7f94522a73b0841624ef830 baseline bytes 42
READY initial pane_ack request {'pane_id': 'cc431492-3323-402e-8cc9-b1d91776fae4', 'run_id': '8acaa828-afa1-4e6a-8620-87faa76c6263', 'sequence': '1'}
READY raw PTY fence received GIT_READY_a5e5d9b07c9042b9ba548e31251859cd baseline bytes 42
TUI PJ set/search/discard/clear and same PTY return passed
normal workspace/PJ CLI smoke passed 16 commands
normal CLI files/Git smoke passed 22 commands
READY initial pane_ack request {'pane_id': 'ce612963-7c40-46f2-b564-6a4f59796a09', 'run_id': '21cea11d-281b-40c9-b620-40da2895733d', 'sequence': '1'}
READY raw PTY fence received GIT_READY_1ab623d08ee34a1bbb37b3234aa39a40 baseline bytes 42
READY initial pane_ack request {'pane_id': 'fbfc68ea-6e3e-48e3-9cd7-83a96af1dbb3', 'run_id': 'f3a5ea16-005c-439d-9b5b-41dc221d8b52', 'sequence': '1'}
READY raw PTY fence received GIT_READY_869396a3a03c41498b6e6eafae58235d baseline bytes 42
READY initial pane_ack request {'pane_id': '026f993a-a232-4f4f-9bea-075aa0d48b37', 'run_id': '41bcca6b-e5c2-4d4c-b78e-430042311dd1', 'sequence': '1'}
READY raw PTY fence received GIT_READY_bb16a77e84e145f4aa0a677281539057 baseline bytes 42
READY initial pane_ack request {'pane_id': '2552f5bc-c211-4d6f-8802-c5fedd878c35', 'run_id': 'd6dbbb44-d6ff-4f1e-8e6f-ee33b5b46cb2', 'sequence': '1'}
READY raw PTY fence received GIT_READY_f0b12ea6baef4289bd780b2459a56071 baseline bytes 42
READY initial pane_ack request {'pane_id': 'a26b39be-9e8b-46d9-9ad2-32f43adf4e10', 'run_id': '7a9e7d1f-2a73-4cc9-8fa7-ad05c56f9dca', 'sequence': '1'}
READY raw PTY fence received GIT_READY_1c557207da9349bdba20f736791dd791 baseline bytes 42
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_local_workspace.py", line 591, in <module>
    if __name__ == '__main__':main()
                              ^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_local_workspace.py", line 587, in main
    if name in selected: {'aba':aba,'disconnect':disconnect,'run':run_change}[name](str(soda),str(cli),root/name,output/name)
                         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_local_workspace.py", line 516, in run_change
    offset=len(tty.data);send(tty,b'\x02\t',log);normal(tty,pane,log,'run-normal',after=offset)
                                                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py", line 17, in normal
    return frame(tty, 'input ' + pane[:8], log, name, after=after,
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: run-normal: 'input a26b39be' absent from completed screen: ['Ctrl+B f: files / Local / Ctrl+B m / Ctrl+B Tab / Sodashitsu tab 7befe111 / view', 'a26b39be terminal', 'CHILD_2500                                                                                                                          ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ']

```

### t4-run-return-v1 — 再選択の準備時点を追加観測

非選択入力を別readにしても一度の再選択が通らなかった。元run失効画面の退役は通過。再選択画面の描画が入力準備完了より先である可能性を、実ACKと有界な新しい選択操作で切り分ける。製品不具合かfixture時点の問題かはこの段階で未確定。

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/run-private-command-v1.py python3 scripts/smoke_terminal_local_workspace.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t4-normal-v2/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t4-normal-v2/sodactl /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/t4-run-return-v1-output run
READY initial pane_ack request {'pane_id': 'beec1275-732d-48f3-ba35-601e569ed2da', 'run_id': '9064749b-59eb-4ff8-91b5-c513adee4d2e', 'sequence': '1'}
READY raw PTY fence received GIT_READY_c0c55994b2644028ae251034ed62aedc baseline bytes 42
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_local_workspace.py", line 591, in <module>
    if __name__ == '__main__':main()
                              ^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_local_workspace.py", line 587, in main
    if name in selected: {'aba':aba,'disconnect':disconnect,'run':run_change}[name](str(soda),str(cli),root/name,output/name)
                         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_local_workspace.py", line 516, in run_change
    offset=len(tty.data);send(tty,b'\x02\t',log);normal(tty,pane,log,'run-normal',after=offset)
                                                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_workspace_management.py", line 17, in normal
    return frame(tty, 'input ' + pane[:8], log, name, after=after,
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_tab_management.py", line 58, in frame
    assert remaining > 0, f'{name}: {text!r} absent from completed screen: {current["lines"]!r}'
           ^^^^^^^^^^^^^
AssertionError: run-normal: 'input beec1275' absent from completed screen: ['Ctrl+B f: files / Local / Ctrl+B m / Ctrl+B Tab / Sodashitsu tab 742a69cd / view', 'beec1275 terminal', 'CHILD_94                                                                                                                            ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ', '                                                                                                                                    ']

```

### t4-run-return-v2

終了0、3.753秒。[receipt](evidence/t4-run-return-v2.json)

```text
$ unshare --user --map-root-user --mount --propagation private --net --pid --fork --kill-child --mount-proc python3 .git/aidev-notification-fixtures/local-workspace-tools-primary/run-private-command-v1.py python3 scripts/smoke_terminal_local_workspace.py /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t4-normal-v2/soda /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/candidate-t4-normal-v2/sodactl /workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/local-workspace-tools-primary/t4-run-return-v2-output run
READY initial pane_ack request {'pane_id': '88690794-ce3f-417b-948a-ee5503108d54', 'run_id': 'dbadca03-0f37-46f5-9944-a1c2b98e1eae', 'sequence': '1'}
READY raw PTY fence received GIT_READY_ea688948f025476291f0371b9472fe0f baseline bytes 42
Selected local workspace cases completed: run

```

### t4-format-check-v2

終了0、6.08秒。[receipt](evidence/t4-format-check-v2.json)

```text
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check

```

run復帰v2は実際の新しい選択操作を描画で観測するまで有界に試し、3.753秒で通過。新runのpane_ack、別PIDのreceiptファイル、新runへのfence、旧receipt不変更、未選択中の文字が新runへ漏れないこと、外側TTYの正常復元を確認した。製品入力の隔離を変更せず、t4-v4としてPythonを再凍結。

## 起動確認（smoke）— コミット済み別worktree

固定HEAD69d99b3d、source1878件、runtime469件、normal pairのSHA/mode、両HEADが前後一致。private namespaceだけでloaderの同byteコピーをbindし、host loaderのbytes/metadataは前後一致。root configは専用入口へ一時限定しfinallyで元bytes/modeへexact復元。11利用シナリオ（basic両入口を別々に計上、CLIは16+22コマンドの2フロー）を全数通過。rootは実行主体、作者は実行していない。[正式receipt](evidence/t4-formal-worktree-v1.json)

```text
smoke: 20261204-native-local-workspace-tools
$ cd /tmp/sodashitsu-local-workspace-smoke-dec04 && ./scripts/smoke --tui-local-workspace
READY initial pane_ack request {'pane_id': 'cdabf8de-4616-418b-8784-d642c6db871a', 'run_id': 'cffdf9ac-342f-427b-bdc3-ceeb1c2de411', 'sequence': '1'}
READY raw PTY fence received GIT_READY_d93d644fa7ba49ed8f647035cb3cab86 baseline bytes 42
READY initial pane_ack request {'pane_id': 'c2107a62-e2c0-48cf-aa7a-201b9811e20b', 'run_id': 'a6d91238-f62a-4227-a36a-1e323574f45b', 'sequence': '1'}
READY raw PTY fence received GIT_READY_04d6a75d194f4accb03370b10857f702 baseline bytes 42
TUI PJ set/search/discard/clear and same PTY return passed
normal workspace/PJ CLI smoke passed 16 commands
normal CLI files/Git smoke passed 22 commands
READY initial pane_ack request {'pane_id': '76b96467-208a-40e8-9a48-647416f91fb7', 'run_id': 'ebdab88a-88af-47f0-9b1a-f24c17b6a39a', 'sequence': '1'}
READY raw PTY fence received GIT_READY_3bafc84252eb41fe9492f1ba00c7e910 baseline bytes 42
READY initial pane_ack request {'pane_id': '48c19f97-b7a4-4d63-8cf8-4b18c1b47d72', 'run_id': '60847fa6-5d48-4a2b-a3a1-538e63d1b22b', 'sequence': '1'}
READY raw PTY fence received GIT_READY_8bbbc3b3e0854f2ebd67729c2d139c45 baseline bytes 42
READY initial pane_ack request {'pane_id': 'f3968450-b473-46af-8a6f-4b76d4f3d10d', 'run_id': 'a2a5fca7-d377-4acf-a661-81cb21f0bb27', 'sequence': '1'}
READY raw PTY fence received GIT_READY_7bac4602e7ef43f68b1ac0bbdac0d003 baseline bytes 42
READY initial pane_ack request {'pane_id': 'abef21c9-650b-4d53-b792-435c674d77c3', 'run_id': '852dd1a7-c12a-482c-9468-21ac5983d824', 'sequence': '1'}
READY raw PTY fence received GIT_READY_3b7e4d4645b14eb09b680c54d07413db baseline bytes 42
READY initial pane_ack request {'pane_id': '76bda656-5f3b-47a0-8689-472b9473c18e', 'run_id': '6c825442-16f4-46f5-b455-8b4e02239e18', 'sequence': '1'}
READY raw PTY fence received GIT_READY_0b58bbcc1b6f475bbc2c9551d0f60cf9 baseline bytes 42
READY initial pane_ack request {'pane_id': '61acb4fa-d299-417a-8fc2-b10a6a57420b', 'run_id': '3a6e9ccc-6bba-4b35-b8f5-93ba91008708', 'sequence': '1'}
READY raw PTY fence received GIT_READY_dad7286bca5b4fb7912df7d6ee07e8c9 baseline bytes 42
Selected local workspace cases completed: basic, project, cli-workspace, cli-files, edges, owner, aba, disconnect, run, editor
smoke: pass (exit 0)

```

## 受け入れ基準ごとの最終判定

- AC1: pass — CLI16操作、通常TUI PJ set/clear/確認、CLI正常再起動保持。旧revision/対象不一致は型とHTTP fixtureで拒否。
- AC2: pass — 通常TUIとCLIの一覧/名前・本文検索/case/一致行/読込、relative path・folderのUI/controllerと型の限定試験。PJ境界は既存core/HTTPを再利用、Vue24件でfolder実経路も回帰確認。
- AC3: pass — 混在CRLF/LF/TAB/日本語を実bytesで確認、一文書一回/外部競合/版・lease・owner拒否を391unitとCLI実ファイルで確認。
- AC4: pass — save初回応答を失い、同文書IDのstatusだけでSavedを確認。閉鎖/再接続で記録を保持し、Signalも既知IDを表示。一回POSTを実要求で観測。
- AC5: pass — PJ ABA・遅延publication・物理管理切断・同pane run交代の実TTY、late owner/hash/version等の限定試験。未保存draftは元対象へ保持し、run消失時は再選択/新run ACK/別PID receiptへ進む。
- AC6: pass — 通常CLI Git四読取りを実Gitで確認。定形結果/auth/TLS/有限codeはCLI138と共有61unit。担当用work CLIの変更はない。
- AC7: pass — 固定配布pair、両通常入口/実PTY/CLI/Git、Vue24/旧Git/質問/ローカル転送、実負対照・同正例再通過、committed外部worktreeの正式smoke。cross/fresh finalはこのtestの後に実施する。
- AC-I1: pass — 専用キー/対象ID/階層Esc/既定Continue/dirty quit/TTY復元を実TTY。
- AC-I2: pass — PJ確認、clear、保存、破棄とnested Ctrl+R、同read末尾の隔離を実TTY。Enter/CRLF編集の意味はeditor限定試験。
- AC-I3: pass — 実検索行とUnicode/TAB長行、40x8→132x43のカーソル可視性、ページ、分割Unicode paste、raw保存を実TTY。
- AC-I4: pass — 既存元runまたは明示再選択した新runの描画/ACK、receipt fence。旧PID receiptと新PID receiptを分けて未選択入力の非配送を確認。
- AC-I5: pass — 開閉/確定同read、paste/UTF8/prefix/mouseの隔離、旧Git/質問/ファイル送信の回帰。SSH大容量の既存失敗を除く。

## 合計と未検証の穴

Rustの重複を除いた現在の対象はCLI138、共通apps/management-client61、TUI391、soda出口2の592件。Web24件で616件。正式11利用シナリオ、既存TUI Git/質問プログラムは別枠で通過し、反復実行やCLI38呼出しをunitへ足していない。負対照の意図した失敗は通常正例のfailedへ混ぜない。

今回の限定範囲の未解決不具合はない。非Linux・SSH新機能・固定表示・会話bindingは対象外。既存SSH256MiB転送は新pair/受入済み旧pairとも同じ25秒の観測待ちで失敗し、今回の環境では未検証として残す（正例として加算しない）。normal両入口/ローカル256MiB/権限拒否/入力予算の先行部分は両pairで通過した。

## 最終点検と進捗台帳

cross R1、新しい独立最終R1はいずれも0件。coverageは12/12、構造/被覆gap0。strict verifyが通過。進捗は固定baseline2026-11-29-v2、全ID/重み/accepted集合を維持し、T9.04.workspaceへ今回の部分受入証拠を追記。前回JSONと510509/9240の受入重みが一致し、82.4625250371519%、完全45/67、140/225を維持。独立した会話固定/メモ等が残るため今回だけで段階全体を完了としない。[比較](evidence/progress-comparison.json)
