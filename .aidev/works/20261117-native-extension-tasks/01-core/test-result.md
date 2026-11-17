# 検証結果: task Core slice

## T1: current値とargv
`cargo test --offline -p sodashitsu-tasks`: unique 10 passed/0 failed（primary.log）。clippy all-targets -D warnings、cargo fmt -- --check成功。正規のCLI実起動/実agent/modelは無し。

負対照は t1/negative.json と各raw log。exact key拒否、64KiB prompt上限、cancel_allowed整合検査を一保護ずつ外し、毎回実cargo rebuildから指定named testがFAILEDになることを確認。finallyでsourceをbyte完全復元しSHA記録、全変異終了後にcurrent primaryとclippyを再実行。変異中に他の編集/build/review無し。

実Controller/Source/権限/保存/process/作者UIの全結合は02/03と親testへ残る。10件を別実行や後続に重複加算しない。

## T2: pinned snapshotとowned IO
新規task lib17と既存task values10、既存artifact lib23+values13が全件成功。新taskとしてunique27（T1の10を重複加算しない）、artifact36は回帰。clippy両crate/all-targets -D warningsとfmt成功。t2/primary.log/clippy.log。

重要負対照6: snapshotとpinned cwdのroot identity、UTF8、directory CLOEXEC、caller取消、active2上限、shutdown actual join。各raw logとnegative.jsonに実named FAILED/exit/SHA復元を記録。cwd-cloexecの最初の案は対象platformに無いAPIでcompile失敗し、負対照件数に含めない（cwd-cloexec-compile-attempt.log）。同保護だけを安全APIでCLOEXEC解除して実named failureを確認した。

primary初回はlate directory testが準備直後のactive counterを実blocking entryと誤認して失敗（primary-initial.log）。testの実closure入口に観測barrierを設け、実作業が開始したことを待ってからcaller取消するよう修正。その後全scoped suite成功。製品処理は変更しない。単なる再実行の成功を根拠にせず観測条件を直した。late resultでは実directory payloadのweakが開始済みIO中に生存し、終了後に消えることを確認。

実native PTY probeは親research-probesへ記録済み。T2のprocess確認は隔離CommandによるcwdとCLOEXECだけで、actual Controller/Hub/保存/PTYの統合を代弁しない。

## T1 follow-up: 更新無しでもcleanup失敗を報告
rootがpersist/src/operation.rs:94 settlement と panic_and_cleanup_preserve_target_effect を直読し、cleanup flagとtarget effectが独立であることを確認。新しいprecommit_cleanup_failure_is_reportable_without_target_replacementテストが修正前に実named FAILED（t1/cleanup-effect-before.log）、修正後にvalues unique11 passed/0fail（cleanup-effect-current.log）、clippy成功。新規1件を含むtask全体のuniqueは28（lib17+values11）、artifact回帰36は別。旧guardによる実失敗を証拠にし、compile失敗で代替しない。

## T3: 背景pane pure plan
新task_operations8 passed/0fail、doc compile-fail2 passed（既存AppEdit1+新TaskPane1）。既存domain30（7+6+7+10）は初回実行で全件成功し、製品source変更無しのため繰り返さない。新規受入は8+TaskPane doc1=9、既存30+doc1は回帰。現在domain union40/0fail、clippy all-targets -D warningsとglobal fmt成功。

初回の新depth testはroot nodeをdepth0と想定してfixture自体を範囲外に構築し失敗（primary-initial.log）。既存validate::layoutの呼出とsession::layout_depth_boundaryの一次sourceを照合し、root depth1である実際の定義に合わせ、最大有効depthのfixtureを作るよう1行修正。productを緩めず、実行すべき新case8とdoc2だけを再検証（primary.log/docs.log）。

負対照4はbackground focusの変更、project一致検査の無効化、zoom解除の欠落、Domain検証の迂回。各実named FAILED、byte完全復元とSHAはt3/negative.json/raw logs。変異中に他編集/build/review無し。

Core sliceの新規unique合計37 = task lib17+values11+domain task8+新compile-fail1。回帰はartifact36+domain既存31、再実行/compile-attempt/skipは加算しない。実server/権限/保存/process/SDK/UIは未結合。

## 実行したもの / 現在の集計
root primaryのscoped unionと独立committed外部targetで各104 unique passed/0 failed/0 skipped。再実行を足さず、受入集計は104一回分（新規37＋既存回帰67）。内訳: task28、artifact36、domain40。clippy各all-targets -D warnings、global fmt成功。商品serverの起動やLLM実行の成功数ではない。

## 受け入れ基準ごとの判定（この子のscopeのみ）
- AC2: Core pass — actual FSの通常file、parent/leaf symlink/FIFO/size/UTF8/NUL、root交換、snapshot/cwd identity、directory CLOEXEC。actual serverの現在権限と起動commitは未結合。
- AC3: Core pass — queued/active caller取消、late owned directory、actual blocking join、取消可能shutdown waiterのjoin保持。Controller失効・保存・spawnは02/親へ残す。
- AC4: Core contract pass — strict task IDs/status/cancel、impossible success拒否、cleanup/effect独立。record duplicate/expiry/lost replyのactual runtimeは02へ残す。
- AC5: Core pass —5kind argv、64KiB、IO2/queue8、bounded PATH/相対cwd探索無し、background plan/通常/bin/sh保存、paneとlayout上限。実CLI依存/認証/モデル、実Hub保存/通常Startは未結合。
- AC7: Core pass —14重要負対照/actual before-fix失敗、各task独立点検、cross、committed外部targetを確認。fresh finalはreviewへ引き継ぐ。
- AC-I4: pure plan pass —現在focus/active workspace/tab/local focus維持、対象zoom解除。実画面/late responseは03へ残す。
- AC1/AC6/AC-I1/AC-I2/AC-I3/AC-I5: この子の担当外で未結合。親で閉じるまで上位ACを受入済みにしない。

## 失敗の証跡
実commandとraw出力はt1/cleanup-effect-before.log、t2/primary-initial.log、t3/primary-initial.log、および各negative*.jsonが指すraw logへ保存した。cwd-cloexec-compile-attempt.logは失敗した変異案で合格負対照から除外。失敗出力を後の成功logで上書きしていない。test正式工程のexternal実行では新規失敗なし。

## 起動確認（smoke）
この子はpure値/FS/IO/domainで製品の新しい起動入口を提供しない。`aidev smoke`は独立committed source f0d5592、独立release targetでCore104を実行するscopeへ一時限定した。実server/PTY/author/browserの起動確認は親へ残す。permanent24入口のconfigはfinallyでbyte完全復元、SHA256 83e43ac1d4619a8fde4564355d537d4c9d0f8fc0296e7a3be1150bea0d223ca5。

原出力全文: external-core-smoke.log。
```
smoke: 20261117-native-extension-tasks/01-core
note: 起動確認は work 全体の性質なので、記録は親 20261117-native-extension-tasks に刻みます
$ /home/asaomaro/.cargo/bin/cargo test --release --locked --manifest-path /tmp/soda-native-live-external-omw5fkrr/worktree/Cargo.toml --target-dir /tmp/soda-native-live-external-omw5fkrr/worktree/target -p sodashitsu-tasks -p sodashitsu-domain -p sodashitsu-artifacts
   Compiling nix v0.31.3
   Compiling sodashitsu-domain v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/domain)
   Compiling sodashitsu-artifacts v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/artifacts)
   Compiling sodashitsu-tasks v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/tasks)
    Finished `release` profile [optimized] target(s) in 16.99s
     Running unittests src/lib.rs (/tmp/soda-native-live-external-omw5fkrr/worktree/target/release/build/sodashitsu-artifacts/0ea5b99165b436e6/out/sodashitsu_artifacts-0ea5b99165b436e6)

running 23 tests
test file::linux::tests::cancellation_and_deadline_are_checked_before_and_after_selection ... ok
test file::linux::tests::rejects_file_or_parent_replacement_after_selection ... ok
test file::linux::tests::rejects_project_root_replacement_after_selection ... ok
test file::linux::tests::exact_maximum_size_can_be_selected_without_reading_the_whole_file ... ok
test file::linux::tests::rejects_selected_directory_and_an_oversized_sparse_file ... ok
test file::linux::tests::selected_debug_and_failures_redact_private_paths ... ok
test file::linux::tests::empty_files_are_regular_and_do_not_underflow_the_last_byte ... ok
test file::linux::tests::rejects_stale_stamps_and_same_size_content_changes ... ok
test file::linux::tests::streams_bounded_chunks_at_independent_offsets_without_shared_seek ... ok
test file::linux::tests::rejects_parent_moved_outside_project_during_open ... ok
test file::linux::tests::rejects_external_and_internal_symlinks_in_every_relative_component ... ok
test io::tests::dropped_active_caller_cancels_but_keeps_started_work_owned_until_settled ... ok
test io::tests::active_four_queue_eight_and_busy_does_not_start_an_extra_job ... ok
test io::tests::cancelled_shutdown_waiter_does_not_detach_the_manager_or_lose_join ... ok
test io::tests::actual_open_stat_and_independent_reads_use_the_owned_worker ... ok
test file::linux::tests::ctime_detects_write_even_if_size_and_mtime_are_restored ... ok
test io::tests::dropped_queued_caller_is_never_executed_and_releases_its_slot ... ok
test io::tests::late_opened_file_is_dropped_when_its_caller_has_gone ... ok
test io::tests::worker_panic_faults_owner_and_joins_other_started_jobs ... ok
test io::tests::shutdown_rejects_queued_and_new_calls_but_waits_for_started_syscalls ... ok
test file::linux::tests::deep_paths_retain_only_root_and_file_descriptors ... ok
test file::linux::tests::refuses_fifo_swapped_immediately_before_open_without_waiting_for_a_writer ... ok
test io::tests::deadline_returns_to_caller_without_claiming_started_work_has_finished ... ok

test result: ok. 23 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.01s

     Running tests/values.rs (/tmp/soda-native-live-external-omw5fkrr/worktree/target/release/build/sodashitsu-artifacts/20af81da6a15eb54/out/values-20af81da6a15eb54)

running 13 tests
test current_open_has_exact_required_fields_and_no_old_aliases ... ok
test duplicate_decoded_keys_bad_utf8_and_deep_values_are_rejected ... ok
test close_is_strict_and_unknown_token_ownership_is_left_to_the_runtime ... ok
test errors_and_debug_do_not_expose_paths_tokens_or_author_content ... ok
test exact_stamp_roundtrips_large_integers_and_signed_time ... ok
test filesystem_signed_seconds_and_nanos_have_exact_ranges ... ok
test file_size_budget_is_inclusive_and_independent_from_integer_range ... ok
test filesystem_unsigned_integers_require_canonical_exact_decimal_strings ... ok
test kind_is_fixed_and_not_a_caller_controlled_mime_header ... ok
test pane_and_instance_ids_are_canonical_nonnil_full_uuids ... ok
test paths_use_utf8_byte_and_literal_component_budgets ... ok
test relative_paths_reject_normalization_traversal_and_platform_prefixes ... ok
test token_is_csprng_256_bits_and_has_strict_url_shape ... ok

test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/lib.rs (/tmp/soda-native-live-external-omw5fkrr/worktree/target/release/build/sodashitsu-domain/3842cb32b664aa5c/out/sodashitsu_domain-3842cb32b664aa5c)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/app_operations.rs (/tmp/soda-native-live-external-omw5fkrr/worktree/target/release/build/sodashitsu-domain/478659a81f162f69/out/app_operations-478659a81f162f69)

running 7 tests
test app_plan_creates_only_a_new_app_tab_and_never_a_fake_terminal ... ok
test distinct_view_instances_move_and_remove_without_changing_panes_or_identity ... ok
test closing_anchor_drops_pane_views_but_reanchors_same_tab_views_without_new_ids ... ok
test ordinary_wire_edits_cannot_bypass_app_admission ... ok
test project_planning_is_explicit_nullable_and_rejects_invalid_paths_non_destructively ... ok
test invalid_or_cross_tab_targets_and_invalid_keys_do_not_modify_the_document ... ok
test pure_plan_enforces_limits_before_returning_effects ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/app_values.rs (/tmp/soda-native-live-external-omw5fkrr/worktree/target/release/build/sodashitsu-domain/eaa56b0655f1e3ae/out/app_values-eaa56b0655f1e3ae)

running 6 tests
test instances_share_global_uuid_uniqueness_and_require_a_real_same_tab_anchor ... ok
test project_key_and_declaration_bounds_are_validated_without_granting_authority ... ok
test binding_debug_does_not_disclose_author_key_or_view_name ... ok
test app_wire_requires_every_current_field_and_rejects_unknown_or_old_pane_shape ... ok
test current_content_project_and_all_placements_roundtrip_without_reassigning_ids ... ok
test total_panes_and_per_tab_and_total_views_have_distinct_budgets ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/operations.rs (/tmp/soda-native-live-external-omw5fkrr/worktree/target/release/build/sodashitsu-domain/1c598af7c47189bb/out/operations-1c598af7c47189bb)

running 7 tests
test cascade_closes_exact_process_set_without_recreating_workspace ... ok
test close_wire_requires_explicit_nullable_expectation_and_strict_ids ... ok
test invalid_edits_never_change_source_or_bypass_domain_budgets ... ok
test conditional_close_requires_the_exact_confirmed_set_before_deletion ... ok
test focus_zoom_names_ratio_and_relative_order_are_current_intents ... ok
test wire_requires_exact_fields_and_canonical_identifiers ... ok
test nested_close_preserves_sibling_identity_and_background_focus ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/session.rs (/tmp/soda-native-live-external-omw5fkrr/worktree/target/release/build/sodashitsu-domain/f7731cf477ec9c74/out/session-f7731cf477ec9c74)

running 10 tests
test dangling_and_cross_scope_references_are_rejected ... ok
test ids_are_globally_unique_and_non_nil ... ok
test layout_requires_exact_pane_set_and_finite_ratio ... ok
test layout_depth_boundary ... ok
test malformed_json_and_nul_errors_do_not_expose_input ... ok
test multiple_workspaces_and_tabs_preserve_local_focus ... ok
test native_creation_uuid_and_roundtrip_preserve_state ... ok
test nullable_current_fields_are_required_even_when_empty ... ok
test required_fields_unknown_fields_and_types_are_rejected ... ok
test byte_text_entity_and_json_depth_limits ... ok

test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests/task_operations.rs (/tmp/soda-native-live-external-omw5fkrr/worktree/target/release/build/sodashitsu-domain/0ca624029802410f/out/task_operations-0ca624029802410f)

running 8 tests
test app_anchor_can_get_a_terminal_sibling_without_changing_app_binding ... ok
test background_task_keeps_other_workspace_focus_and_target_tab_focus ... ok
test background_task_does_not_switch_active_tab_or_sibling_pane_focus ... ok
test layout_depth_limit_rejects_task_without_mutating_deep_valid_document ... ok
test public_edit_does_not_accept_task_intent_or_internal_launch_parameters ... ok
test wrong_workspace_tab_project_or_missing_anchor_rejects_without_mutation ... ok
test task_pane_is_adjacent_new_uuid_and_original_document_unchanged ... ok
test pane_limit_rejects_65th_task_and_keeps_existing_topology ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/lib.rs (/tmp/soda-native-live-external-omw5fkrr/worktree/target/release/build/sodashitsu-tasks/0710716b44e61226/out/sodashitsu_tasks-0710716b44e61226)

running 17 tests
test file::linux::tests::cancellation_prevents_selection_and_root_relative_input_is_invalid ... ok
test file::linux::tests::kind_presence_is_fixed_bounded_and_never_searches_current_directory ... ok
test file::linux::tests::captures_checked_utf8_once_and_does_not_reread_mutable_task_path ... ok
test file::linux::tests::rejects_symlink_parent_leaf_and_fifo_without_reading_outside_or_hanging ... ok
test file::linux::tests::revalidation_rejects_project_replacement_and_kind_resolution_changes ... ok
test file::linux::tests::enforces_64k_bytes_utf8_nul_and_nonempty_before_launch ... ok
test file::linux::tests::snapshot_project_identity_is_bound_to_the_pinned_cwd_even_with_root_aba ... ok
test io::tests::cancelled_shutdown_waiter_keeps_join_for_next_waiter ... ok
test file::linux::tests::root_replacement_between_pin_and_selected_file_is_rejected ... ok
test io::tests::active_two_queue_eight_and_busy_never_runs_extra_work ... ok
test io::tests::actual_prepare_revalidate_and_kinds_flow_through_owned_io ... ok
test io::tests::queued_caller_drop_cancels_before_side_effect ... ok
test io::tests::late_owned_directory_is_retained_until_actual_work_finishes_then_dropped ... ok
test io::tests::worker_panic_closes_owner_and_joins_other_actual_work ... ok
test io::tests::shutdown_rejects_queue_and_new_calls_but_joins_actual_blocking_jobs ... ok
test file::linux::tests::held_launch_cwd_cannot_follow_replacement_and_closes_descriptor_on_exec ... ok
test io::tests::deadline_does_not_claim_started_syscall_has_ended ... ok

test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.01s

     Running tests/values.rs (/tmp/soda-native-live-external-omw5fkrr/worktree/target/release/build/sodashitsu-tasks/4f3631f00362fd20/out/values-4f3631f00362fd20)

running 11 tests
test current_requests_have_exact_keys_and_no_owner_program_or_alias ... ok
test diagnostics_redact_path_and_only_fixed_errors_exist ... ok
test failed_cancelled_unknown_remain_distinct_with_actual_save_effect ... ok
test ids_are_full_canonical_nonnil_and_not_request_numbers ... ok
test kinds_response_has_exact_order_boolean_and_no_paths ... ok
test kinds_use_documented_interactive_flags_and_literal_prompt ... ok
test parser_rejects_duplicate_keys_and_oversized_input ... ok
test paths_are_relative_bounded_and_not_legacy_shell_strings ... ok
test prompt_bytes_are_task_bounded_and_empty_nul_rejected ... ok
test precommit_cleanup_failure_is_reportable_without_target_replacement ... ok
test status_is_exact_nullable_and_never_fabricates_success ... ok

test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests sodashitsu_artifacts

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests sodashitsu_domain

running 2 tests
test crates/domain/src/task_operations.rs - operations::tasks::TaskPane (line 6) - compile fail ... ok
test crates/domain/src/app_operations.rs - operations::apps::AppEdit (line 7) - compile fail ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

   Doc-tests sodashitsu_tasks

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

smoke: pass (exit 0)
```

## 未検証の穴（skip / 環境不足）
1. actual RunContext/AgentStart/main・view/Source ownership ABAと5methods告知/認可。02と親で閉じる。
2. prepare/start journalのcurrent guard、bounded records/expiry/duplicate/lost reply/status/cancel。02と親で閉じる。
3. Hub typed job、未起動save/publish、保存effect/失効後の非起動、current activation、actual PTYとStateFiles/reap/shutdown。02と親で閉じる。
4. current Rust/Node SDKと実作者form、current GUI grant、served Vueキーボード/focus/late reply/既存PTY入力遮断。03と親で閉じる。
5. 上位T7 operator/task.prompt/desktop接続、他上位task、他OS、正式PSS/CPU/性能、配布/update。上位native workに残る。この子の104をそれらの合格根拠に使わない。
