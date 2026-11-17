# Core検証（進行中）

## T1: strict DTOとmetadata
- `cargo test -p sodashitsu-work-inspection --lib`: 13 unique tests pass（t1-positive.log）。fmt check pass（t1-fmt.log）。fixture文字列だけ、実HOME/config/資格情報/プロセスを読まない。
- 重要guardのlogical negative 9件。t1-negative.logの8件はprimitive型/duplicate YAML/node budget/skill bytes/ancestor bound/actual hash/unknown field/duplicate-safe JSON parser、t1-uuid-negative.logはreview修正の異なる実体ID衝突。全てactual compiled、対応named FAILED、source exact bytes/SHA復元。変更中は別編集/build/review無し。負対照のfiltered testsはuniqueへ加算しない。
- 初期compile/test仮定の失敗はt1-initial.log/t1-tag-assumption.log/t1-frontmatter-assumption.logに保持し、負対照へ加算しない。T2/T3、actual認証/HTTP/served Vue、全体smokeは未実施。

## T2: fixed sources/readonly catalogue（独立再点検中）
- `cargo test -p sodashitsu-work-inspection --lib`: 32 unique pass（既存T1 13+新19、t2-positive.log）。`--doc`: Catalogue非Deserializeのcompile-fail 1 pass（t2-doc.log）。`cargo test -p sodashitsu-workspace-files --lib`: related16 pass（t2-related.log）。fmt check pass。
- t2-negative.logの最初10 variantとt2-negative-followup.logの2 variantはactual compile/named FAILED/exact source restoration。12 mutation variants / 11 logical policies（Codex/Claudeのno-fallbackは同じpolicyの2分岐）。lowered descriptor cap、no-fallback、physical PJ identity、parent chain、file metadata、rule priority、Git boundary、dedupe、logical retained byte cap、soft cutoff、no-follow NotADirectory分類を確認。
- 初回soft-cutoff変異はsurvivor（exit0）で負対照に加算しない。directory列挙側のcutoffでもskills空になったため、固定規約もfixtureへ入れてrules空をassertし、規約読取に対するsoft guardを観測するtestへ補強。followupではactual named failure、exact復元、その後32件pass。
- 初回のsource alias診断分類（Linux ENOTDIR）とexplicit invalid engineがdefaultへfallbackするcaseは実失敗を保持（t2-initial.log/t2-invalid-engine-before.log）。対応guard/分岐だけを戻した負対照にも失敗が出ることを確認。
- FSはprivate PJ/HOME/engine/admin fixtureだけ。configured root alias許容/child alias拒否、同名併存/物理dedupe、Claude/Codex/ancestor priority、inert command/resource、UTF8/hardlink、不正metadata、サイズ/列挙/depth/保持上限、取消、source/PJ/nearestGit/priority変更を確認。T3とactual auth/HTTP/UI/最終smokeは未実施。
- R1修正後: 通常33 unique pass（T1 13+T2 20）、compile-fail1/related16は変更無し。相対path順とquota採用の実fixtureを追加し、修正前のcompiled/named failureとguard-only negative/exact復元をt2-order-before.log/t2-order-negative.logに保持。T2累計13 mutation variants /12 logical policies。重複再実行や初回survivorは加算しない。

## T3: selected body/resource
- `cargo test -p sodashitsu-work-inspection`:43 unit+1 compile-fail pass（t3-positive.log）、fmt pass（t3-fmt.log）。新10 testsはlisted ID/固定rule/body/resource/hash、境界/link/hardlink/UTF8/NUL/byte/empty、読取後のPJ/優先/skill変更とold ID、正当なresource更新をprivate FSで確認。
- t3-negative.log:5 guard negativesはactual compile/named FAILED/exact bytes+SHA復元。最後のphysical currentness、listed SKILL actual hash、ruleのresource拒否、skill内relative containment、listed UUIDのみ。復元後43+1 pass、warning無し。T3 R1独立taskcheck0。
- Core全体は43 unit+compile-fail1+related workspace-files lib16=60 unique。logical negativesはT1 9+T2 12+T3 5=26（T2のCodex/Claude二分岐を含むmutation variantsは計27）。cross/正式外部smoke/fresh finalをこれから確定する。

## Cross修正: 空/不存在の規約snapshot
- 実regressionはcross-rule-before.log（compiled/named FAILED）。新規約が現れた場合に既存skill readもchangedにする。catalogue保持と検査へ空/不存在probesを接続し、固定候補の存在は本文を読まないmetadata観測で確認する。
- cross-positive.log:44 unit+1 compile-fail pass。追加1 test内の5入力はCodex不存在/空、user engine directory後出現、Claude project/user後出現。記録されたabsenceへの後出しfile/非空化を拒否し、初期読取は正常。
- cross-rule-negative.log:保持guardだけを外してactual build/named failure、exact bytes/SHA復元。関連16は未変更のため重複実行しない。Core合計61 unique（44+1+16）、27 logical negatives /28 mutation variants。cross再点検/正式外部smoke/fresh finalはこれから確定。
- Cross R2修正: cross-quota-before.logの実compiled failureを修正し、45 unit+1 compile-fail pass（cross-positive.log）、fmt pass。private long ancestor rootの9長さを1 testで入力し、sourceのrule guard予約→unused返却でfinite partialと最終課金のroot文字列下限を確認。予約guardのみのcompiled negative/exact復元はcross-quota-negative.log。Core現在62 unique=45+1+related16、28 logical negatives/29 mutation variants。cross 2巡の指摘は最終fresh reviewで解消確認する。

## 正式test: 子scopeの受け入れ基準
- AC2: pass（Core slice）— private実FSのfixed roots/aliases/metadata/invalid UTF8/hardlink/byte/partial、同名と物理dedupe。特殊file/no-follow primitiveは関連workspace-files lib回帰にも依拠。
- AC3: pass（Core slice）— kind別規約/metadata、選択SKILL/relative resource、actual hash/版/優先/nearestGit/実体変更、inert content。実CLIでのenabled/実行権限は作らない。
- AC4: pass（Core slice）— visits/depth/metadata/text/logical bytes/soft cutoff/actual Context取消、長いrootのrule guard予約と部分結果。actual service queue/admission/namespace lease/PTY/stopは02-runtime/親へ残す。
- AC5: pass（Core slice）— strict current DTO、型/duplicate/unknown/UUID/role/ancestor/hash、非Deserialize catalogueと有限固定error。actual auth/失効/HTTPは02-runtime/親へ残す。
- AC7: pass（Core slice）— 重要taskcheck/crossは実施・指摘修正と負対照、committed外部release smokeを確認。crossは2巡上限のためR2修正の解消をこれからfresh finalで確認する。

## 失敗の証跡
正式testでは失敗無し。coding時のtaskcheck/cross修正は上のraw logへ保存し、before/fixed-only-negative/exact restorationを区別している。直近のcross修正前の生出力を抜粋する（全文は各log）。

```text
$ /home/asaomaro/.cargo/bin/cargo test -p sodashitsu-work-inspection --lib read::tests::a_new_rule_after_an_empty_rule_snapshot_invalidates_skill_reads -- --exact
running 1 test
test read::tests::a_new_rule_after_an_empty_rule_snapshot_invalidates_skill_reads ... FAILED

failures:

---- read::tests::a_new_rule_after_an_empty_rule_snapshot_invalidates_skill_reads stdout ----

thread 'tokio-rt-worker' (3447409) panicked at crates/work-inspection/src/read/tests.rs:351:42:
called `Result::unwrap_err()` on an `Ok` value: ReadReply { catalogue_id: 00000000-0000-4000-8000-000000000001, item_id: 232d60f8-f3ef-4673-b1a7-ce62f8342f9f, path: None, version: Version { bytes: 64 }, text: Text { bytes: 39 } }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'read::tests::a_new_rule_after_an_empty_rule_snapshot_invalidates_skill_reads' (3447408) panicked at crates/work-inspection/src/catalogue/tests.rs:61:18:
owned operation: Finished(Err)


failures:
    read::tests::a_new_rule_after_an_empty_rule_snapshot_invalidates_skill_reads

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 43 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-work-inspection --lib`

$ /home/asaomaro/.cargo/bin/cargo test -p sodashitsu-work-inspection --lib catalogue::tests::long_ancestor_roots_reserve_rule_guards_and_return_finite_partial -- --exact
running 1 test
test catalogue::tests::long_ancestor_roots_reserve_rule_guards_and_return_finite_partial ... FAILED

failures:

---- catalogue::tests::long_ancestor_roots_reserve_rule_guards_and_return_finite_partial stdout ----

thread 'catalogue::tests::long_ancestor_roots_reserve_rule_guards_and_return_finite_partial' (3485130) panicked at crates/work-inspection/src/catalogue/tests.rs:690:9:
long private PJ width 239 must yield bounded partial, not a quota error
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    catalogue::tests::long_ancestor_roots_reserve_rule_guards_and_return_finite_partial

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 44 filtered out; finished in 0.05s

error: test failed, to rerun pass `-p sodashitsu-work-inspection --lib`

```

## 起動確認（smoke）
この子はpure libraryで製品のHTTP/CLI/GUI入口をまだ追加しないため、恒久smoke入口は02-runtime/03-uiのactual接続で追加する。今回の正式aidev smokeはcommitted独立worktree/独立release targetでCore45 unit+1 compile-failと関連workspace-files lib16を検証した。製品API/GUIの起動証拠とは区別する。元の26本configはfinallyでexact bytes/SHA復元済み。

```text
smoke: 20261117-native-work-inspection/01-core
note: 起動確認は work 全体の性質なので、記録は親 20261117-native-work-inspection に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-work-inspection
   Compiling serde_core v1.0.229
   Compiling rustversion v1.0.23
   Compiling multiversion_no_op v1.0.0
   Compiling simdutf8 v0.1.5
   Compiling core_detect v1.0.0
   Compiling arraydeque v0.5.1
   Compiling num-traits v0.2.19
   Compiling anstyle v1.0.14
   Compiling smallvec v1.16.5
   Compiling annotate-snippets v0.12.18
   Compiling granit-parser v2.2.0
   Compiling encoding_rs v0.8.44
   Compiling encoding_rs_io v0.1.8
   Compiling serde_json v1.0.154
   Compiling serde v1.0.229
   Compiling uuid v1.29.2
   Compiling serde-saphyr v2.1.1
   Compiling sodashitsu-protocol v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/protocol)
   Compiling sodashitsu-domain v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/domain)
   Compiling sodashitsu-workspace-files v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/workspace-files)
   Compiling sodashitsu-work-inspection v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/work-inspection)
    Finished `release` profile [optimized] target(s) in 13.25s
     Running unittests src/lib.rs (target/release/build/sodashitsu-work-inspection/cab373242d791188/out/sodashitsu_work_inspection-cab373242d791188)

running 45 tests
test contract::tests::read_reply_requires_actual_hash_and_literal_resource_path ... ok
test contract::tests::catalogue_and_workspace_ids_cannot_name_the_same_entity ... ok
test contract::tests::catalogue_identity_diagnostics_flags_and_limits_are_checked ... ok
test contract::tests::source_role_ancestor_and_null_presence_are_exact ... ok
test contract::tests::strict_requests_reject_unknown_duplicate_missing_and_wrong_shapes ... ok
test metadata::tests::claude_defaults_are_current_optional_fields_only ... ok
test metadata::tests::duplicates_tags_aliases_merges_and_documents_are_rejected ... ok
test metadata::tests::folded_crlf_and_inert_command_content_are_data ... ok
test metadata::tests::header_document_and_unicode_field_limits_are_enforced ... ok
test metadata::tests::standard_string_tags_are_inert_and_preserve_explicit_types ... ok
test metadata::tests::ignored_fields_have_depth_event_and_node_budgets ... ok
test metadata::tests::string_controls_are_rejected_without_diagnostic_snippets ... ok
test catalogue::tests::lowered_read_budget_rejects_before_loading_and_keeps_normal_read ... ok
test catalogue::tests::captured_root_source_skill_and_priority_changes_are_detected ... ok
test catalogue::tests::a_new_git_boundary_does_not_keep_ancestor_authority ... ok
test contract::tests::request_and_reply_byte_and_depth_limits_are_real ... ok
test catalogue::tests::configured_root_alias_is_pinned_but_child_alias_is_not_followed ... ok
test catalogue::tests::soft_cutoff_is_partial_but_actual_cancellation_is_not_success ... ok
test catalogue::tests::claude_uses_its_fixed_roots_rules_and_optional_metadata ... ok
test catalogue::tests::explicit_engine_admin_and_invalid_source_are_not_request_paths ... ok
test catalogue::tests::global_only_catalogue_still_rejects_physical_pj_replacement ... ok
test catalogue::tests::duplicate_physical_candidates_do_not_hide_distinct_names ... ok
test catalogue::tests::metadata_content_does_not_execute_script_or_import_resources ... ok
test catalogue::tests::large_body_is_not_retained_and_oversized_metadata_is_skipped ... ok
test catalogue::tests::invalid_explicit_engine_root_never_falls_back_to_another_root ... ok
test catalogue::tests::source_alias_and_bad_metadata_are_explicit_partial_results ... ok
test catalogue::tests::fixed_sources_keep_same_names_with_provenance_and_no_write_documents ... ok
test read::tests::rule_priority_change_after_the_actual_read_requires_a_new_catalogue ... ok
test catalogue::tests::special_invalid_utf8_and_hardlinked_skill_files_are_not_loaded ... ok
test catalogue::tests::source_directory_replacement_cannot_rebind_the_same_skill_inode ... ok
test read::tests::old_skill_id_cannot_be_rebound_to_a_replacement_directory ... ok
test read::tests::stored_skill_hash_is_checked_against_actual_bytes_before_resource_use ... ok
test read::tests::unknown_items_and_unlisted_absolute_or_parent_paths_cannot_read ... ok
test read::tests::resource_changes_get_their_own_current_hash_without_changing_skill_identity ... ok
test catalogue::tests::nearest_git_ancestors_rules_order_and_override_are_explicit ... ok
test read::tests::global_resource_still_checks_physical_pj_after_the_actual_read ... ok
test read::tests::listed_skill_rule_and_literal_resource_return_actual_text_hashes ... ok
test read::tests::skill_version_change_after_resource_read_never_returns_a_mixed_result ... ok
test read::tests::resources_cannot_follow_links_or_read_hardlinks ... ok
test read::tests::resource_utf8_nul_size_and_empty_rules_are_explicit ... ok
test read::tests::a_new_rule_after_an_empty_rule_snapshot_invalidates_skill_reads ... ok
test catalogue::tests::full_relative_path_order_controls_quota_admission ... ok
test catalogue::tests::catalogue_byte_item_and_depth_limits_remain_partial ... ok
test catalogue::tests::long_ancestor_roots_reserve_rule_guards_and_return_finite_partial ... ok
test catalogue::tests::bounded_name_enumeration_and_missing_roots_are_explicit ... ok

test result: ok. 45 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.90s

   Doc-tests sodashitsu_work_inspection

running 1 test
test crates/work-inspection/src/catalogue.rs - catalogue::Catalogue (line 45) - compile fail ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-workspace-files --lib
   Compiling sodashitsu-workspace-files v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/workspace-files)
    Finished `release` profile [optimized] target(s) in 5.09s
     Running unittests src/lib.rs (target/release/build/sodashitsu-workspace-files/2bbac72e2f442783/out/sodashitsu_workspace_files-2bbac72e2f442783)

running 16 tests
test fs::tests::configured_git_root_and_relative_directory_links_are_rejected ... ok
test fs::tests::elapsed_soft_cutoff_returns_verified_partial_results ... ok
test fs::tests::listing_reports_skips_and_orders_native_literal_entries ... ok
test fs::tests::metadata_scan_stops_at_soft_cutoff_before_spending_verification_budget ... ok
test fs::tests::root_replacement_invalidates_read_list_and_search ... ok
test fs::tests::read_rejects_invalid_utf8_nul_excess_bytes_links_and_fifo ... ok
test fs::write::tests::actual_replace_preserves_mode_and_reports_real_effect ... ok
test fs::write::tests::cleanup_failure_is_not_confused_with_absent_replacement ... ok
test fs::tests::stable_read_keeps_bom_crlf_empty_text_and_original_metadata ... ok
test fs::tests::literal_name_and_text_search_obey_case_line_and_utf8_snippet ... ok
test fs::tests::text_search_skips_binary_large_dependency_and_management_entries ... ok
test fs::write::tests::current_predicate_rejection_preserves_original_bytes_and_mode ... ok
test fs::write::tests::final_file_recheck_rejects_a_change_after_temp_preparation ... ok
test fs::write::tests::special_mode_is_readable_but_never_a_writable_ticket ... ok
test fs::write::tests::external_content_change_and_same_content_inode_replacement_never_overwrite ... ok
test fs::tests::search_result_and_depth_limits_are_explicit ... ok

test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

smoke: pass (exit 0, 2 本)
```

外部head:31aab02812e1656322c0b27441a8b94d25fa6f3c、detached/clean、private HOME/TMPDIR、toolcacheだけ共有。詳細はexternal-core-env.json。release再実行も同じ62 uniqueに重複加算しない。現在のCore合計45unit+1doc+related16=62 unique、28 logical negatives/29 mutation variants（初回survivor/compile/test仮定失敗は加算しない）。

## 未検証の穴
子のscope外なのでactual CallerGrant/Source epoch/owner/TTL/admission/accepted IO/StateFiles lease/停止/HTTPは02-runtime、strict Vue/controller/modal/実browser focus/IME/PTYは03-ui、actual全結合/恒久smoke/family cross/fresh finalは親へ引き継ぐ。上位T7/T8全体・CLI/TUI・desktop/operator/remote/残Vue・他OS/正式性能は未完了。実HOMEや実資格情報、既存稼働server/PTYを検証に使っていない。rootと外部の新コードのFS検証はLinux local filesystemのみ。

## Review R1差戻し修正
- 明示configured root自体が未作成のcaseを追加。Codex/Claudeの2入力を新1 testで確認し、初期skill readは正常、directory/規約出現後はchanged。
- review-missing-root-before.log: actual compile/named failure、review-missing-root-negative.log:保持guardだけのactual compile/named failure/exact SHA復元。review-root-positive.log:46 unit+1doc pass、fmt pass。関連16はproduct未変更。
- 現在63 unique=46+1+16、29 logical negatives/30 mutation variants。正式test/fresh finalを差戻し手順どおりやり直す。上の31aab/62外部smokeは修正前の履歴として残し、最新外部headと再判定を後記する。

## 正式test R2（review修正後）
- 外部head94d33c0c83bd7701c58d062a9e2bbc1271f41615、detached clean/independent release target/privateHOMEでaidev smoke pass。Core46 unit+1 compile-fail、related16、合計63 unique。旧62に足し合わせない。configの26本設定はexact bytes/SHA復元済み。最新のexternal-core-env.json/external-core-smoke.logはこのheadの記録。
- 正式test R2で失敗無し。review再現の実コマンドとraw出力は以下（guard-only negative/exact復元は別log）。

```text
$ /home/asaomaro/.cargo/bin/cargo test -p sodashitsu-work-inspection --lib read::tests::an_explicit_missing_engine_root_cannot_appear_without_invalidating_the_snapshot -- --exact
running 1 test
test read::tests::an_explicit_missing_engine_root_cannot_appear_without_invalidating_the_snapshot ... FAILED

failures:

---- read::tests::an_explicit_missing_engine_root_cannot_appear_without_invalidating_the_snapshot stdout ----

thread 'tokio-rt-worker' (3503995) panicked at crates/work-inspection/src/read/tests.rs:395:42:
called `Result::unwrap_err()` on an `Ok` value: ReadReply { catalogue_id: 00000000-0000-4000-8000-000000000001, item_id: a520fb88-619d-4fe4-ad7f-acade900145a, path: None, version: Version { bytes: 64 }, text: Text { bytes: 39 } }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'read::tests::an_explicit_missing_engine_root_cannot_appear_without_invalidating_the_snapshot' (3503994) panicked at crates/work-inspection/src/catalogue/tests.rs:61:18:
owned operation: Finished(Err)


failures:
    read::tests::an_explicit_missing_engine_root_cannot_appear_without_invalidating_the_snapshot

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 45 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-work-inspection --lib`
```

### R2 外部smoke生出力
```text
smoke: 20261117-native-work-inspection/01-core
note: 起動確認は work 全体の性質なので、記録は親 20261117-native-work-inspection に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-work-inspection
   Compiling sodashitsu-work-inspection v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/work-inspection)
    Finished `release` profile [optimized] target(s) in 7.58s
     Running unittests src/lib.rs (target/release/build/sodashitsu-work-inspection/cab373242d791188/out/sodashitsu_work_inspection-cab373242d791188)

running 46 tests
test contract::tests::catalogue_and_workspace_ids_cannot_name_the_same_entity ... ok
test contract::tests::read_reply_requires_actual_hash_and_literal_resource_path ... ok
test contract::tests::catalogue_identity_diagnostics_flags_and_limits_are_checked ... ok
test contract::tests::source_role_ancestor_and_null_presence_are_exact ... ok
test contract::tests::strict_requests_reject_unknown_duplicate_missing_and_wrong_shapes ... ok
test metadata::tests::claude_defaults_are_current_optional_fields_only ... ok
test metadata::tests::duplicates_tags_aliases_merges_and_documents_are_rejected ... ok
test metadata::tests::folded_crlf_and_inert_command_content_are_data ... ok
test metadata::tests::header_document_and_unicode_field_limits_are_enforced ... ok
test metadata::tests::standard_string_tags_are_inert_and_preserve_explicit_types ... ok
test metadata::tests::ignored_fields_have_depth_event_and_node_budgets ... ok
test metadata::tests::string_controls_are_rejected_without_diagnostic_snippets ... ok
test contract::tests::request_and_reply_byte_and_depth_limits_are_real ... ok
test catalogue::tests::captured_root_source_skill_and_priority_changes_are_detected ... ok
test catalogue::tests::claude_uses_its_fixed_roots_rules_and_optional_metadata ... ok
test catalogue::tests::explicit_engine_admin_and_invalid_source_are_not_request_paths ... ok
test catalogue::tests::lowered_read_budget_rejects_before_loading_and_keeps_normal_read ... ok
test catalogue::tests::a_new_git_boundary_does_not_keep_ancestor_authority ... ok
test catalogue::tests::duplicate_physical_candidates_do_not_hide_distinct_names ... ok
test catalogue::tests::invalid_explicit_engine_root_never_falls_back_to_another_root ... ok
test catalogue::tests::configured_root_alias_is_pinned_but_child_alias_is_not_followed ... ok
test catalogue::tests::global_only_catalogue_still_rejects_physical_pj_replacement ... ok
test catalogue::tests::soft_cutoff_is_partial_but_actual_cancellation_is_not_success ... ok
test catalogue::tests::large_body_is_not_retained_and_oversized_metadata_is_skipped ... ok
test catalogue::tests::metadata_content_does_not_execute_script_or_import_resources ... ok
test catalogue::tests::source_directory_replacement_cannot_rebind_the_same_skill_inode ... ok
test catalogue::tests::source_alias_and_bad_metadata_are_explicit_partial_results ... ok
test catalogue::tests::special_invalid_utf8_and_hardlinked_skill_files_are_not_loaded ... ok
test read::tests::rule_priority_change_after_the_actual_read_requires_a_new_catalogue ... ok
test read::tests::old_skill_id_cannot_be_rebound_to_a_replacement_directory ... ok
test catalogue::tests::fixed_sources_keep_same_names_with_provenance_and_no_write_documents ... ok
test read::tests::skill_version_change_after_resource_read_never_returns_a_mixed_result ... ok
test catalogue::tests::nearest_git_ancestors_rules_order_and_override_are_explicit ... ok
test read::tests::unknown_items_and_unlisted_absolute_or_parent_paths_cannot_read ... ok
test read::tests::stored_skill_hash_is_checked_against_actual_bytes_before_resource_use ... ok
test read::tests::resource_changes_get_their_own_current_hash_without_changing_skill_identity ... ok
test read::tests::global_resource_still_checks_physical_pj_after_the_actual_read ... ok
test read::tests::listed_skill_rule_and_literal_resource_return_actual_text_hashes ... ok
test read::tests::an_explicit_missing_engine_root_cannot_appear_without_invalidating_the_snapshot ... ok
test read::tests::resources_cannot_follow_links_or_read_hardlinks ... ok
test read::tests::resource_utf8_nul_size_and_empty_rules_are_explicit ... ok
test read::tests::a_new_rule_after_an_empty_rule_snapshot_invalidates_skill_reads ... ok
test catalogue::tests::full_relative_path_order_controls_quota_admission ... ok
test catalogue::tests::catalogue_byte_item_and_depth_limits_remain_partial ... ok
test catalogue::tests::long_ancestor_roots_reserve_rule_guards_and_return_finite_partial ... ok
test catalogue::tests::bounded_name_enumeration_and_missing_roots_are_explicit ... ok

test result: ok. 46 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.85s

   Doc-tests sodashitsu_work_inspection

running 1 test
test crates/work-inspection/src/catalogue.rs - catalogue::Catalogue (line 45) - compile fail ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-workspace-files --lib
    Finished `release` profile [optimized] target(s) in 0.04s
     Running unittests src/lib.rs (target/release/build/sodashitsu-workspace-files/2bbac72e2f442783/out/sodashitsu_workspace_files-2bbac72e2f442783)

running 16 tests
test fs::tests::elapsed_soft_cutoff_returns_verified_partial_results ... ok
test fs::tests::literal_name_and_text_search_obey_case_line_and_utf8_snippet ... ok
test fs::tests::configured_git_root_and_relative_directory_links_are_rejected ... ok
test fs::tests::metadata_scan_stops_at_soft_cutoff_before_spending_verification_budget ... ok
test fs::tests::read_rejects_invalid_utf8_nul_excess_bytes_links_and_fifo ... ok
test fs::tests::stable_read_keeps_bom_crlf_empty_text_and_original_metadata ... ok
test fs::write::tests::special_mode_is_readable_but_never_a_writable_ticket ... ok
test fs::write::tests::actual_replace_preserves_mode_and_reports_real_effect ... ok
test fs::tests::listing_reports_skips_and_orders_native_literal_entries ... ok
test fs::tests::root_replacement_invalidates_read_list_and_search ... ok
test fs::write::tests::current_predicate_rejection_preserves_original_bytes_and_mode ... ok
test fs::write::tests::cleanup_failure_is_not_confused_with_absent_replacement ... ok
test fs::tests::text_search_skips_binary_large_dependency_and_management_entries ... ok
test fs::write::tests::external_content_change_and_same_content_inode_replacement_never_overwrite ... ok
test fs::write::tests::final_file_recheck_rejects_a_change_after_temp_preparation ... ok
test fs::tests::search_result_and_depth_limits_are_explicit ... ok

test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

smoke: pass (exit 0, 2 本)
```
未検証の穴は前記と同じ（02-runtime/03-ui/親の実結合、他OS/正式性能）。最終review R2では修正差分とR1指摘の解消を確認する。
