# テスト結果: Linux process spawn所有

## 実行したもの
T1の29library tests/0failed/0ignored（t1-lib-tests-r2.txt）とclippy allfeatures/alltargets -D warnings（t1-clippy-final.txt）成功。t1-lib-tests-final.txtという名前の初回失敗は履歴で、現在の最終成功はr2。登録失敗の3stageをisolated test processで実子/FD確認。外部waitpidで所有を失った場合は再wait/killせずOwnershipLostを報告する。既存EOF/2s grace/3s cleanup/200ms drainは維持。workspace fmt/clippy/allfeatures tests/default check/allfeatures release alltargets成功。274passed/0failed/0ignored、51suites（compile-fail docs2含む）＋不変のPTY default-only unsupported1件でunique275。rootのpub API/IO/rate/log/lock/protocol/controller/fixture不変、published archive/source checksum一致はsource-audit.json。外部committed HEAD afdef99の14smoke成功、config exact bytes復元。最終独立review R1指摘0。

## 受け入れ基準ごとの判定
- AC1: pass — 実子登録失敗3stage/PID回収/pipe FDとguard birth負対照、fixture安全cleanup/狙ったruntime失敗/exact復旧/positiveを確認。
- AC2: pass — 既存Node/nativeのprocess/launch/flow/input/request/controllerを含む全274tests/静的検査/default/release成功。pub API/IO本体/limits/rate/lockは不変。Node/native release実往復は外部smokeでも成功。
- AC3: pass — 既存EOF/normal/group停止/取消/FDと新所有失効unitを検証。2秒grace/3秒全体期限と200ms IO drainの意味を維持し、runtime/逃避子の制約を明記。
- AC4: pass — root監査/重要taskcheck T1 R1指摘0、全体検証成功。cross R1指摘0、外部14smoke成功。最終独立review R1指摘0、local deliverで記録を確定し次taskへ継続。

## 失敗の証跡
Guard birthをfallible登録後へ戻したfix-only負対照は、実子の生存/未回収を3秒待って検出。テストは自分がspawnした未回収PIDだけをWNOWAITで確認してKILL/reapし、その後に狙ったassertionを失敗させた。source exact bytes/hash復旧/positive成功（negative-control.json）。以後のsource変更は所有失効の追加unitのみ。

所有失効の新unit初回はstd Child::waitがstdinを閉じるためregistrarのexpectに失敗した。外部reaperを正しく再現するよう、pipe handleを変えないwaitpidで自己fixtureだけを回収するtestへ直し、29tests成功。製品処理で早期waitを導入していない。

### negative-guard-birth.txt

```text
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
warning: variable does not need to be mutable
   --> crates/extension-host/src/process/linux.rs:202:9
    |
202 |     let mut owned = OwnedChild {
    |         ----^^^^^
    |         |
    |         help: remove this `mut`
    |
    = note: `#[warn(unused_mut)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-extension-host` (lib test) generated 1 warning (run `cargo fix --lib -p sodashitsu-extension-host --tests` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.89s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-extension-host/48108f870f7257c8/out/sodashitsu_extension_host-48108f870f7257c8)

running 1 test
test process::linux::tests::registration_failure_stops_reaps_and_closes_pipes_in_isolation ... FAILED

failures:

---- process::linux::tests::registration_failure_stops_reaps_and_closes_pipes_in_isolation stdout ----

thread 'process::linux::tests::registration_failure_stops_reaps_and_closes_pipes_in_isolation' (3814378) panicked at crates/extension-host/src/process/linux.rs:348:13:
isolated ownership test failed:

running 1 test
test process::linux::tests::registration_failure_stops_reaps_and_closes_pipes_in_isolation ... FAILED

failures:

failures:
    process::linux::tests::registration_failure_stops_reaps_and_closes_pipes_in_isolation

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 27 filtered out; finished in 3.00s



thread 'process::linux::tests::registration_failure_stops_reaps_and_closes_pipes_in_isolation' (3814380) panicked at crates/extension-host/src/process/linux.rs:400:17:
post-spawn registration failure leaked an alive or unreaped child at stage 0
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    process::linux::tests::registration_failure_stops_reaps_and_closes_pipes_in_isolation

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 27 filtered out; finished in 3.01s

error: test failed, to rerun pass `-p sodashitsu-extension-host --lib`
```

### t1-lib-tests-final.txt

```text
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.26s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-extension-host/48108f870f7257c8/out/sodashitsu_extension_host-48108f870f7257c8)

running 29 tests
test controller::model::revision_tests::exhausted_scope_revision_fails_closed_instead_of_reusing_a_stamp ... ok
test controller::pump::scope_send_tests::late_scope_change_discards_queued_panes_before_transport_acceptance ... ok
test controller::pump::scope_send_tests::late_scope_change_returns_safe_correlated_error_for_queued_panes_reply ... ok
test controller::pump::scope_send_tests::late_scope_change_discards_already_enqueued_action_and_rewrites_closed ... ok
test controller::runtime::retained_log_tests::reading_a_retained_log_updates_lru_and_count_never_exceeds_32 ... ok
test controller::pump::scope_send_tests::non_scope_metadata_changes_do_not_invalidate_the_scope_stamp ... ok
test flow::outbox::metadata_tests::coalescing_and_eviction_drop_the_exact_owned_metadata ... ok
test controller::runtime::write_tracking_tests::deadline_reports_uncertainty_and_retains_worker_until_cleanup ... ok
test process::io::rate_tests::line_budget_keeps_item_and_byte_permit_until_cancel ... ok
test process::io::rate_tests::non_newline_stdout_is_charged_before_next_read_and_cancelled ... ok
test controller::runtime::write_tracking_tests::dropping_caller_ticket_does_not_cancel_admitted_intent ... ok
test controller::pump::tests::mailbox_has_per_run_count_global_byte_limit_and_shared_drop_accounting ... ok
test process::io::rate_tests::stdout_and_stderr_receiver_close_interrupt_rate_waits ... ok
test process::io::tests::cleanup_handles_one_reader_finishing_before_the_other ... ok
test process::limits::tests::minimum_charge_stderr_and_line_refill ... ok
test process::limits::tests::shared_epoch_total_and_processing_time ... ok
test process::io::rate_tests::shared_total_throttles_multiple_actual_readers ... ok
test controller::runtime::write_tracking_tests::stop_captures_and_cancels_exact_write_but_retains_slot_until_worker_settles ... ok
test process::io::tests::writer_stall_is_bounded_and_releases_permits ... ok
test process::linux::tests::reap_deadline_reports_incomplete_instead_of_hanging ... ok
test process::io::tests::accepted_queue_is_bounded_and_close_rejects ... ok
test process::linux::tests::externally_reaped_leader_is_not_waited_or_signalled_again ... FAILED
test controller::runtime::retained_log_tests::retained_logs_obey_total_byte_budget_and_report_evicted_lines ... ok
test process::io::tests::byte_budget_includes_lf_and_refuses_oversize ... ok
test process::linux::tests::registration_failure_stops_reaps_and_closes_pipes_in_isolation ... ok
test config::unicode::tests::every_codepoint_matches_the_frozen_oracle ... ok
test controller::runtime::maintenance_race_tests::reconcile_during_bad_line_cleanup_preserves_failure_reason_and_backoff ... ok
test process::linux::tests::normal_stdio_close_waits_for_the_leader ... ok
test controller::runtime::generation_tests::delayed_old_stop_cleanup_preserves_a_new_generation_child ... ok

failures:

---- process::linux::tests::externally_reaped_leader_is_not_waited_or_signalled_again stdout ----

thread 'process::linux::tests::externally_reaped_leader_is_not_waited_or_signalled_again' (3818369) panicked at crates/extension-host/src/process/linux.rs:159:57:
piped stdin
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    process::linux::tests::externally_reaped_leader_is_not_waited_or_signalled_again

test result: FAILED. 28 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.09s

error: test failed, to rerun pass `-p sodashitsu-extension-host --lib`
```

## 起動確認（smoke）
committed HEAD afdef99を/tmp/soda-spawn-owner-external-iropwczy/worktreeで実行し14/14成功（external-smoke.txt/env.json）。root設定のSHA256は実行前後855559d50feea4e4f0af485235e747c7348ad4485c085fee7508d560b0cdabc2でexact bytes復元。Node/native実往復を含む。新しいCLI入口は追加していない。

## 未検証の穴（skip / 環境不足）
Linux transportのみ。非対応OS/配布/service結線は後続。runtimeを先に終了した場合の完全回収は保証せず、stop/Completionを待つ。通常group子孫が対象でsetsid逃避のsandbox保証はない。
