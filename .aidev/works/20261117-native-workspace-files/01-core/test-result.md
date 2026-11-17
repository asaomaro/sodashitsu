# テスト結果: current PJ file Core

## T1: project directory policy / same-descriptor names / nlink
`cargo test --locked -p sodashitsu-persist --features test-support` は62 unique passed/0failed/0ignored（既存56＋新6、unit26/integration34/doc2、t1/primary.log）。復元後はnew6だけを実rebuildしてpass（restored.log）、all-targets clippy -D warningsとglobal fmt成功。再実行や各guard変異を62へ重複加算しない。

private default/currentUID/forbidden022、project opt-inによる0770 directoryの非chmod、child policy継承とcurrent mode再検査、owner/invalidpolicy、literal非UTF8名保持・件数/bytes/softcutoff・独立listing位置、NOFOLLOW link/FIFO metadata・hardlink2、root置換後のstale parent拒否をactual FS/Contextで確認。名前から内容を読む権限を作らず、Context-borrowed handle/rawFD非公開/new unsafe無し。

8論理保護の負対照をt1/negative.jsonと各rawへ保存: private mode default、child policy継承、明示owner、metadata NOFOLLOW、listing count、softcutoff、links値、current parent identity。各一箇所変更ごとactual Cargo rebuild→対象named FAILED/nonzero→finally source byte/SHA完全復元。変異中の他edit/build/review無し。最後に正常sourceから再buildし6caseを再確認。compile失敗は有効負対照に数えない。

初回にDirectoryPolicy.checkのprivate範囲と未作成tests moduleでcompile/fmt失敗（initial.logはtoolからの抜粋で完全rawではない）。その後Metadata.links追加でlock.rs内の既存test fixtureの欠落がcompilerにより判明し、singlelink値1を明示した（compile-metadata.logにraw）。どちらも機能合格/有効negativeへ加算しない。private parentや既存atomicモードの契約を緩めていない。

## 未検証の穴
T2元mode atomic prepare/T3 DTO/T4 actual Core FSは未実装。actual auth/Source PJepoch/owned scheduler/HTTP/served Vueは02/03/親へ残す。このT1だけで親ACを受入しない。Git/remote/operator/desktop/上位全機能、他OS/正式性能は未完了。

## T2: explicit ordinary file mode
全persist65 unique passed/0failed/0ignored（T1の62＋新project_atomic3、t2/primary.log）。復元後new3を正常sourceから再buildしてpass、all-targets clippy -D warnings/global fmt/全workspace all-targets consumer compile成功（restored.log/clippy.log/consumers.log）。既存62の再実行を65へ別加算しない。

private prepare0600、explicit0755をactual rename後も維持、0770 parent非chmod、特殊/未知bitsをtemp作成前に拒否、predicate拒否時の元bytes/mode/no replacement/cleanupを確認。ordinary mode指定は認可/owned file判定ではなく、T4/02で対象を確認する。

3論理負対照（default0600 forwarding/explicit chmod/special-bit guard）はactual rebuild/named FAILED/nonzeroとsource byte/SHA完全復元をt2/negative.json/rawへ記録。変異中の他edit/build/review無し。T1と合わせ11論理保護。新規失敗やskipは無し。

## T3: current file values / strict DTO / opaque ticket
最終sourceはvalues16＋非Deserialize compile-fail2＝18 unique passed/0failed/0ignored（t3/shape-r2.log）。all-targets clippy -D warnings/global fmt成功。source不変更のpersist65はT2結果を利用、現01 unionは83。旧14/16や修正再実行を別加算しない。small16KiB/large3MiB+16KiBで4096quote pathと512KiBの6倍escape本文を実encode/parseした（親D3）。

6request/strict unknown・missing・duplicate/UUID/rootとfile path/管理領域/UTF8 byte・NUL/expiry/nullable/state/effect/cleanup/version、read text SHA対応、有限ordered unique一覧/検索match/paired nullable、redacted debug、opaque ProjectSpec/ReadTicketのDeserialize禁止を確認。新crateは認証/実FS実装/作用を持たず、T4と02/03/親に未結合を残す。

8論理変異はt3/negative.jsonと各rawにactual Cargo rebuild/named FAILED/nonzero/byte・SHA完全復元。duplicate parser、mandatory nullable、管理path、NUL text、saved version、cleanup独立、read text/version、escape envelope。変異中の他edit/build/review無し。

R1点検must2: serde deriveがRaw配列/enum外部tag objectを受理していた。追加regressionの修正前named FAILEDをobject-shape-before.log/enum-shape-before.logへ保存してから、全DTOをdeserialize_map限定Visitor→strict Rawにし、全5wire enumをString限定の手動literal decodeへ変更。書き直した規則全体をR2zeroで再点検。追加2論理保護によりT3は10、現01全体はT1 8＋T2 3＋T3 10＝21有効負対照。最終review件数へtaskcheck must2を混ぜない。

最初のtest生成PythonがRust Unicode escapeでSyntaxErrorとなり、filesを書かずに終わった（test-generation-initial.logは抜粋）。続いた旧values-only0case実行はvalues-only-initial.logへ退避しT3合格数にしない。RawVisitor初回compileのtrait解決13件はshape-current.log/shape-clippy.logへ保持してfully-qualified callへ修正。shape-r2が現在の成功。未使用workspace dependency aliasのmanifest警告はconsumer追加の02までalias宣言を遅らせて除去し、member自体を維持した。どのcompile失敗/0case/warning修正も合格やnegative数へ混ぜない。

## T4: actual Context FS producer
現在Core34 unique＝FS16＋不変更values16/doc2、persist65を再利用し現01 union99 passed/0failed/0ignored。FS currentはmetadata-current.log、values/docはT3 shape-r2.log、clippy/globalfmtはmetadata-clippyと実CLI成功、全consumer compileはconsumers.log。旧15/33や復元後/各変異を別加算しない。

actual stable BOM/CRLF/empty read、UTF8/NUL/size/FIFO/symlink/singlelink/root identity/管理root/relative chain、listのorder/skip/partial、literal name/text/case/line/UTF8 snippet/100結果/24深さ/検索除外、metadata/hash/同内容別inode/元mode→private temp→最終file再検査→current predicate→actual renameを確認。predicateはこの子では同期fixtureで、実Authority/PJepochの証明ではない。mode特殊bitはread-only ticket。

10一箇所負対照のactual rebuild/named FAILED/nonzero/source byte・SHA完全復元をnegative.json/rawに保持: projectidentity/singlelink/specialmode/ticketmetadata/finalread/currentpredicate/originalmode/search result/depth/dependency除外。変異中の別edit/build/review無し。復元後FS15を再build確認してからR1へ進んだ。

R1must1: list metadata走査でsoft cutoffを使っていなかった。private単調clock接点だけの旧behaviorに実FSregressionを加え、metadata-cutoff-before.logで3件対1件のnamed FAILEDを保存後にloop cutoff→limited partial→最終parent検査へ修正。public clockはInstant::now、test clockは決定的な経過だけを与え実FS/Contextを使用する。R2で新しいlist期限規則全体を点検してzero。追加1論理保護でT4は11、現01全体は8＋3＋10＋11＝32有効負対照。

primary-initial.logのcleanup失敗testは、Contextが実cleanup errorをouter Outcome::Finished(Err)へmergeするのをhelperが誤ってpanicしたfixture前提の失敗。helperをouter error＋actual monitor effect/cleanupへ修正し、置換あり/回収不明を確認した。product処理はこのため変更していない。fixture FIFOは最初の外部mkfifo helperから既存nix0.31.3のsafe test syscallへ替え、Linux dev dependencyだけを追加した（fixture-current.log）。実model/credentials/稼働server/元repo/固定参照は不変更。

## 最新の未検証の穴
この子はpure値/operation-bound FSであり、actual current session/PJepoch/受付journal/重複save/status/owned scheduler/StateFiles lease/shutdown/HTTPは02、served Vue/実keyboard/focus/PTY非漏洩は03/親へ残す。外部committed Core smoke/cross/fresh finalは後工程。外部writerの最終検査→rename間の完全CAS、ACL/xattrs/fsync耐久性、他OS/正式性能/残Git・remote/operator/desktop/T8〜T13は受入していない。

## 受け入れ基準ごとの判定（01のscope）
- AC2: pass（Core）— strict path/管理領域/root・親・leaf identity/特殊file/リンク/UTF8/NUL/512KiB/metadata/普通mode。actual callerは02へ。
- AC3: pass（Core）— finite names/search/skip/depth/結果/soft partial/Context。existing PTY非停止と実owned schedulerは02/親へ。
- AC4: pass（Core）— metadata/hash/同内容別inode/temp後再検査/current predicate/real rename/effect/cleanup。knownID一回/lookup/lost networkは02へ。
- AC5: pass（Core）— Context-bound FD/actual settled effectとcleanup/固定error/redacted types。actualsession/PJ ABA/StateFiles namespace/shutdownは02/親へ。
- AC7: 各task/cross/32有効negative/exact復元はpass、正式外部Core smoke/fresh finalはこの後確定。
- AC1/AC6/AC-I1〜I5: 01のscope外、actual service/served UIを02/03/親へ残す。親checkboxを付けない。

## 失敗の証跡
rawはt1 compile-metadata、t3 object-shape-before/enum-shape-before/shape-current、t4 primary-initial/metadata-cutoff-beforeおよび各negative*.jsonが指すlogへ保存。initial抜粋/無効compile/0caseはその旨を明記した。正常logで失敗を上書きしていない。

## 起動確認（smoke）
この子はlibrary/primitiveで製品の新API/実行入口をまだ公開しないため、恒久入口追加は02の実APIと03 consumerで行う。正式testのaidev smokeをcommitted外部497417f/独立release targetのpersist+Coreへ一時限定してpass（exit0）。実server/API/GUIの起動証拠と混同しない。25本configはfinallyで元byteへ戻す。

### 正式外部smoke生出力（全文）
```text
smoke: 20261117-native-workspace-files/01-core
note: 起動確認は work 全体の性質なので、記録は親 20261117-native-workspace-files に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --offline --locked -p sodashitsu-persist -p sodashitsu-workspace-files --features sodashitsu-persist/test-support
   Compiling nix v0.31.3
   Compiling sodashitsu-persist v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/persist)
   Compiling sodashitsu-workspace-files v0.1.0 (/tmp/soda-native-live-external-omw5fkrr/worktree/crates/workspace-files)
    Finished `release` profile [optimized] target(s) in 19.62s
     Running unittests src/lib.rs (target/release/build/sodashitsu-persist/5c8b1ecdee5d8904/out/sodashitsu_persist-5c8b1ecdee5d8904)

running 26 tests
test artifact::tests::caller_drop_retains_worker_and_real_open_file_until_cancel_cleanup ... ok
test file::directory::tests::explicit_directory_owner_and_invalid_policy_are_not_ignored ... ok
test file::directory::tests::metadata_never_follows_links_or_blocks_on_fifo_and_includes_hardlink_count ... ok
test file::directory::tests::pinned_names_are_independent_bounded_and_keep_literal_non_utf8_names ... ok
test artifact::tests::foreign_target_after_open_is_preserved_and_cleanup_is_incomplete ... ok
test file::tests::canceled_after_open_does_not_begin_stat ... ok
test artifact::tests::cancelled_later_operation_keeps_completed_artifact_without_a_public_effect ... ok
test file::directory::tests::private_default_rejects_shared_parent_but_project_policy_keeps_its_mode ... ok
test lock::linux::tests::owner_loss_is_rejected_even_with_unchanged_identity_and_times ... ok
test operation::tests::claim_rechecks_deadline_inside_serialized_transition ... ok
test file::tests::short_reads_interrupts_and_growth_limit ... ok
test file::directory::tests::directory_policy_is_inherited_and_rechecked_after_mode_change ... ok
test file::directory::tests::root_replacement_rejects_names_and_metadata_from_a_stale_parent ... ok
test operation::tests::cancellation_retains_slot_and_busy_until_actual_completion ... ok
test file::tests::child_publication_keeps_its_original_descriptor_after_name_replacement ... ok
test operation::tests::commit_wins_deadline_and_explicit_cancel ... ok
test atomic::linux::tests::real_rename_started_commit_survives_deadline ... ok
test file::tests::child_publication_does_not_replace_a_competing_empty_directory ... ok
test operation::tests::drop_cancels_and_wakes_retry_wait ... ok
test operation::tests::stopped_runtime_discards_callback_and_releases_guards_before_start ... ok
test artifact::tests::parent_replacement_cleans_only_the_original_pinned_directory ... ok
test operation::tests::validates_admission_without_leaking_writer ... ok
test file::tests::stable_read_rejects_a_file_changed_after_its_bytes_were_read ... ok
test operation::tests::deadline_prevents_late_commit_and_retains_slot ... ok
test operation::tests::panic_and_cleanup_preserve_target_effect ... ok
test operation::tests::success_and_invalid_timeout ... ok

test result: ok. 26 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running unittests src/bin/fixture.rs (target/release/build/sodashitsu-persist/d7fddc638bac3216/out/soda_persist_fixture-d7fddc638bac3216)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/artifacts.rs (target/release/build/sodashitsu-persist/9b6d22b131bd852b/out/artifacts-9b6d22b131bd852b)

running 5 tests
test artifacts_never_overwrite_existing_files_links_or_special_entries ... ok
test prepared_artifacts_are_private_and_do_not_consume_the_registration_commit ... ok
test literal_listing_includes_special_and_non_utf8_names_without_opening_them ... ok
test artifact_size_and_directory_privacy_are_enforced_before_creating_a_file ... ok
test bounded_directory_names_are_complete_independent_and_do_not_follow_entries ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

     Running tests/atomic.rs (target/release/build/sodashitsu-persist/8519d90cd92518e1/out/atomic-8519d90cd92518e1)

running 9 tests
test cleanup_error_after_rename_keeps_replaced_effect_and_foreign_entry ... ok
test rejects_replaced_parent_before_rename_and_cleans_owned_temp ... ok
test cancelled_after_prepare_cannot_replace_target ... ok
test guarded_commit_preserves_a_manually_changed_target_on_condition_failure ... ok
test create_only_publishes_private_bytes_and_never_replaces_a_late_foreign_file ... ok
test guarded_commit_rechecks_a_lease_after_a_blocking_predicate ... ok
test replaced_temp_data_is_preserved_and_reported ... ok
test rename_failure_is_unknown_and_existing_symlink_is_replaced ... ok
test replaces_whole_bytes_with_private_mode_and_cleans_temp ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/files.rs (target/release/build/sodashitsu-persist/a2b17c5725713197/out/files-a2b17c5725713197)

running 9 tests
test cancellation_before_pinned_child_create_stops_filesystem_effects ... ok
test cancellation_stops_new_file_io ... ok
test missing_file_preserves_errno_without_path ... ok
test pinned_child_initialization_preserves_existing_modes_and_reports_its_creator ... ok
test parent_creation_modes_and_identity_are_checked ... ok
test same_descriptor_survives_path_replacement_and_limits ... ok
test rejects_symlink_fifo_directory_owner_and_writable_file ... ok
test pinned_child_rejects_links_files_permissions_and_replaced_names ... ok
test stable_read_accepts_unchanged_bytes_and_rejects_changed_open_metadata ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/lock_process.rs (target/release/build/sodashitsu-persist/10c56048276b035a/out/lock_process-10c56048276b035a)

running 2 tests
test crashed_process_leaves_recoverable_lock ... ok
test two_processes_preserve_every_read_modify_write ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

     Running tests/locks.rs (target/release/build/sodashitsu-persist/0232d4cad2ab7eed/out/locks-0232d4cad2ab7eed)

running 9 tests
test cancellation_releases_owned_lease_when_worker_returns ... ok
test replacement_inode_is_not_removed_even_with_same_mark ... ok
test foreign_mark_is_not_removed_and_cannot_authorize_commit ... ok
test lost_lock_permissions_preserve_lock_and_refuse_commit ... ok
test stale_abandoned_lock_recovered_but_symlink_and_large_lock_rejected ... ok
test wrong_target_lease_refuses_before_rename ... ok
test lease_covers_read_modify_replace_and_releases ... ok
test wrong_parent_lease_and_invalid_retry_refuse ... ok
test active_flock_is_not_stolen_even_when_stale_threshold_zero ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s

     Running tests/project_atomic.rs (target/release/build/sodashitsu-persist/4314702f6347b624/out/project_atomic-4314702f6347b624)

running 3 tests
test special_or_unknown_mode_bits_fail_before_creating_temporary_entries ... ok
test explicit_mode_still_obeys_current_predicate_and_reports_no_replacement ... ok
test explicit_mode_keeps_executable_bits_without_changing_project_directory ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src/lib.rs (target/release/build/sodashitsu-workspace-files/2772de1b744b2aca/out/sodashitsu_workspace_files-2772de1b744b2aca)

running 16 tests
test fs::tests::elapsed_soft_cutoff_returns_verified_partial_results ... ok
test fs::tests::configured_git_root_and_relative_directory_links_are_rejected ... ok
test fs::tests::metadata_scan_stops_at_soft_cutoff_before_spending_verification_budget ... ok
test fs::tests::literal_name_and_text_search_obey_case_line_and_utf8_snippet ... ok
test fs::tests::listing_reports_skips_and_orders_native_literal_entries ... ok
test fs::write::tests::current_predicate_rejection_preserves_original_bytes_and_mode ... ok
test fs::tests::root_replacement_invalidates_read_list_and_search ... ok
test fs::tests::stable_read_keeps_bom_crlf_empty_text_and_original_metadata ... ok
test fs::write::tests::actual_replace_preserves_mode_and_reports_real_effect ... ok
test fs::tests::read_rejects_invalid_utf8_nul_excess_bytes_links_and_fifo ... ok
test fs::write::tests::cleanup_failure_is_not_confused_with_absent_replacement ... ok
test fs::tests::text_search_skips_binary_large_dependency_and_management_entries ... ok
test fs::write::tests::final_file_recheck_rejects_a_change_after_temp_preparation ... ok
test fs::write::tests::external_content_change_and_same_content_inode_replacement_never_overwrite ... ok
test fs::write::tests::special_mode_is_readable_but_never_a_writable_ticket ... ok
test fs::tests::search_result_and_depth_limits_are_explicit ... ok

test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

     Running tests/values.rs (target/release/build/sodashitsu-workspace-files/43456a32f2a55fb0/out/values-43456a32f2a55fb0)

running 16 tests
test all_write_states_have_valid_current_shapes ... ok
test encoded_byte_depth_and_node_budgets_are_enforced ... ok
test duplicate_unknown_missing_and_wrong_types_are_rejected ... ok
test dto_requires_objects_at_every_level ... ok
test ids_are_canonical_non_nil_uuid ... ok
test optional_status_fields_are_mandatory_nullable_and_unknown_fields_fail ... ok
test paths_have_explicit_root_and_file_forms_and_exclude_management_names ... ok
test project_directory_and_scope_reply_are_current_absolute_values ... ok
test read_reply_requires_version_of_the_exact_text ... ok
test search_matches_require_paired_nullable_line_and_snippet ... ok
test six_requests_round_trip_exact_current_fields ... ok
test string_enums_reject_external_tag_objects ... ok
test write_status_distinguishes_success_unknown_and_independent_cleanup ... ok
test text_query_snippet_and_expiry_limits_use_bytes_without_normalization ... ok
test list_reply_has_finite_unique_ordered_literal_names ... ok
test full_escaped_path_and_text_fit_their_envelopes ... ok

test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

   Doc-tests sodashitsu_persist

running 2 tests
test crates/persist/src/operation.rs - operation::Context (line 166) - compile fail ... ok
test crates/persist/src/file.rs - file::BoundedFile (line 226) - compile fail ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

   Doc-tests sodashitsu_workspace_files

running 2 tests
test crates/workspace-files/src/ticket.rs - ticket::ReadTicket (line 28) - compile fail ... ok
test crates/workspace-files/src/ticket.rs - ticket::ProjectSpec (line 6) - compile fail ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

smoke: pass (exit 0)
```

外部committed head/target/clean/config byte完全復元/raw SHAはexternal-env.json。config元SHA 5770e788ec3217284d1c9d5171e34e389d62c80176862f79034f590db8ce555f と復元SHAが一致。releaseでも同じ99unique/0failed/0ignored、別versionの再実行を加算しない。fresh finalは次工程へ。

## 01の最終判定
担当Core scope pass。cross R1/fresh final R1指摘0、外部release99・完全復元。actualservice/HTTP/Vueと上位残機能は未結合のまま02/03/親へ引き継ぐ。子deliverは行わない。
