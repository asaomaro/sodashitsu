# 検証記録：通常TUIのファイル転送

## 現在の状態

T1の実装準備後、全作者STOPしてroot検証を開始した。まだT1完了でもwork受入でもない。T2の操作結線とT3の実利用/正式起動は未実装・未検証。

## T1初回検証

1862 inputs SHA `7995d2ff613ad07615929e086901882b091725c7d1f55d2bda8c442192b6fbd5` を固定。root cargo fmt 6.052秒、fmt -- --check 6.496秒通過。cargo test --release --locked -p sodashitsu-tui --lib は25.345秒exit101でcompile失敗し、試験は未実行。file_source.rsの同期Cursor試験でRead/AsyncReadExtの同名readが曖昧となった。これは負対照でも実assert失敗でもない。実行後source全入力不変を確認し、同期Readを明示して再検証する。既存vendor/graph warningは無関係の修正へ広げない。

[失敗の全生出力](evidence/t1-tui-tests-v1.log)・[実行記録](evidence/t1-tui-tests-v1.json)。

```text
   Compiling sodashitsu-protocol v0.1.0 (/workspaces/sodashiitsu-rust/crates/protocol)
   Compiling sodashitsu-domain v0.1.0 (/workspaces/sodashiitsu-rust/crates/domain)
warning: unused import: `STANDARD`
 --> third_party/alacritty_terminal/src/term/kitty_graphics.rs:5:69
  |
5 |     engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
  |                                                                     ^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `alacritty_terminal` (lib) generated 1 warning (run `cargo fix --lib -p alacritty_terminal` to apply 1 suggestion)
   Compiling sodashitsu-schedules v0.1.0 (/workspaces/sodashiitsu-rust/crates/schedules)
   Compiling sodashitsu-workspace-files v0.1.0 (/workspaces/sodashiitsu-rust/crates/workspace-files)
   Compiling sodashitsu-machines v0.1.0 (/workspaces/sodashiitsu-rust/crates/machines)
   Compiling sodashitsu-management-client v0.1.0 (/workspaces/sodashiitsu-rust/crates/management-client)
   Compiling sodashitsu-tui v0.1.0 (/workspaces/sodashiitsu-rust/crates/tui)
error[E0034]: multiple applicable items in scope
   --> crates/tui/src/file_source.rs:570:24
    |
570 |                 self.0.read(&mut buf[..len])
    |                        ^^^^ multiple `read` found
    |
    = note: candidate #1 is defined in an impl of the trait `tokio::io::AsyncReadExt` for the type `R`
    = note: candidate #2 is defined in an impl of the trait `std::io::Read` for the type `std::io::Cursor<T>`
help: disambiguate the method for candidate #1
    |
570 -                 self.0.read(&mut buf[..len])
570 +                 tokio::io::AsyncReadExt::read(&mut self.0, &mut buf[..len])
    |
help: disambiguate the method for candidate #2
    |
570 -                 self.0.read(&mut buf[..len])
570 +                 std::io::Read::read(&mut self.0, &mut buf[..len])
    |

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

For more information about this error, try `rustc --explain E0034`.
warning: `sodashitsu-tui` (lib test) generated 2 warnings
error: could not compile `sodashitsu-tui` (lib test) due to 1 previous error; 2 warnings emitted
```

## T1修正候補v2・確定結果

rootが同期Read呼出を明示し整形5.958秒、fmt check5.658秒通過。1862 inputs SHA `d1735d91f8c6ec63510baf9f158a62b75f8561f2da2fdfad6bcb65637a521afe` を固定し、関連TUI lib全体 **329/329通過**（release compile込み50.180秒、試験2.47秒）。旧318件に新規11件。実WSで退役file返信が通常input/frameを奪わないこと、親の部分pipe受信後の再poll、sourceFD/上限とbodyの早期終了、file固有の保存不明を確認した。実配布sodaの子プロセスや利用経路の受入とはしない。実行後source全入力一致を確認し、同じ修正test binaryを保存した。

[試験](evidence/t1-tui-tests-v2.json)・[全生ログ](evidence/t1-tui-tests-v2.log)・[保存binary](evidence/t1-fixed-tests-v2.json)。独立Terra taskcheck R1は `CHECK: ok` / `FINDINGS: 0`、CLI report済み。root初稿点検の内容はprimary-notesへ分離し、独立指摘件数へ加算しない。作者の未計画探索最終申告4件（rustix API、HTTP handler、WS file reply code、projectionのevent名）。

T2で操作と一生涯source owner、20秒・SSH112chunks/sの進行と入力を結線する。T3で実通常両起動/local/SSH/256MiB/子の回収、旧通常負対照と同じ保存済み配布正例、別worktree正式smokeを行う。

## T2初回候補v1（未通過）

全作者STOP後root整形4.895秒、fmt check5.901秒通過。1863 inputs SHA `0619d643b18ebff71c6b716cb8d33f1000d753e1dd88e81dad06c42fa875658f` を固定。関連TUI337件はcompile成功後 **336通過/1失敗**（54.789秒、試験2.44秒）。既存のremote機器優先noticeの先頭に新files案内を付け、既存の重要な表示順を壊した実assert失敗。期待値を緩めず製品の優先順を直す。実行後全source inputs不変。T2は未完了、失敗を無視して受入にしない。[全生ログ](evidence/t2-tui-tests-v1.log)・[記録](evidence/t2-tui-tests-v1.json)。

実行の失敗部分：
```text

---- view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input stdout ----

thread 'view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input' (2554278) panicked at crates/tui/src/view/tab/machine/ownership_tests.rs:403:5:
assertion failed: viewer.heading().starts_with("unavailable on remote machine / ")
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input

test result: FAILED. 336 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.44s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

## T2修正候補v2・確定結果

作者STOP後root整形6.173秒、fmt check7.435秒通過。1863 inputs SHA `2d8f898f6dfdcabc883c0f17fa25e258a5e13a190ccc81a783cc1f6ee10a85a1` を固定。TUI **341/341通過**（release compile込み57.903秒、試験2.51秒）。T1から新規12件、work内TUI unique341。独立T2R1の取消/残期限2件とrootの優先見出し/入力抑止/再確認を修正し、R2指摘0。rootは残期限・一度のremote cancel/退役・元run入力・global source owner・正常EOF後の保存reply維持を再直読した。実通常binary・二件連続driver・実SSHや正式smokeの受入ではない。

入力抑止が所有交代後も残る不具合について、**production begin_switchのfile_opening解除一行だけ**を外し、対象の実assert失敗を確認（exit101、49.583秒、0pass/1fail）。source bytes/modeをfinallyで完全復元し、全1863 inputsの同一manifest照合を通した。[負対照の生出力](evidence/t2-negative-sticky-opening-v1.log)・[復元監査](evidence/t2-negative-sticky-opening-v1-audit.json)。compile/setupの失敗ではない。

**同じ保存済み修正test binary** SHA `372fd4f4f04d50171f51af30f93c1817e7275b58efa85177e7ad3edec0715fe4` /0755を再使用し、対象1件0.006秒と全341件2.488秒が再通過。前後のbinary SHA/modeも一致した。[対象replay](evidence/t2-fixed-replay-exact-v2.json)・[全体replay](evidence/t2-fixed-replay-all-v2.json)。共有release targetの最新test exeは負対照版に上書きされているので、固定再実行にはこの保存済み正例を使う。通常pairのbuildは復元したsourceから別に行う。

旧policyの実失敗部分：
```text

thread 'interactive::tests::ownership_switch_clears_opening_gate_and_new_input_works' (2560770) panicked at crates/tui/src/interactive.rs:1775:9:
assertion `left == right` failed
  left: None
 right: Some(Keys([110, 101, 119]))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test interactive::tests::ownership_switch_clears_opening_gate_and_new_input_works ... FAILED

failures:

failures:
    interactive::tests::ownership_switch_clears_opening_gate_and_new_input_works

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 340 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`
```

## T3 通常配布pair・最初の実TTY試験（未合格）

通常release buildは274.897秒で成功。HEAD `09dda4dec28f651d11513073f5440cf06ddb8d88`、source freeze1864件 `7624bc6d04a094da783a2155d94a91085a23acfb6e37a5d7f693cf3f4231ffae` はbuild・両実行後も一致。保存pairは soda `d3149684da9ce4568911842ae98153b815db4b1cff379949777912d5973f6376`（77,376,552 bytes/0755）、sodactl `389735afe91c3aede5c7c6f8b0237feb9abaf3d9845ade0476ec5708bef09a96`（12,770,936 bytes/0755）。

隔離namespaceの通常引数なし起動で、2ファイルの検査・確認から `Preparing 2 files` のまま進まず、20秒期限で0件となった。試験成功として数えない。raw TTY SHA `070f6c7a6b8356797b622839fdbfe18a54299e3e706bd2de1aec2dd86ace2dae` の最終画面: `Files: 0 saved, 0 failed, 0 unknown, 0 unpasted (deadline)`。T2作者へ差分の修正を依頼。T2 taskcheckは既に2/2であり第3回は行わず、cross/独立最終レビューへ明示的に持ち越す。

### t3-basic-fixed-v1

```text
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 125, in <module>
    main(soda, cli)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 115, in main
    one_entry(soda, root, False)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 88, in one_entry
    terminal.until(b'Files: 2 saved', after, timeout=20)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 420, in until
    assert left > 0, f"outer PTY did not display {marker!r}"
           ^^^^^^^^
AssertionError: outer PTY did not display b'Files: 2 saved'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 127, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v1/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v1/sodactl', '--isolated']' returned non-zero exit status 1.

```

### t3-basic-fixed-diagnostic-v2

```text
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/graph-file-transfer-r7euvgbc.tty sha256=070f6c7a6b8356797b622839fdbfe18a54299e3e706bd2de1aec2dd86ace2dae
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 125, in <module>
    main(soda, cli)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 115, in main
    one_entry(soda, root, False)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 88, in one_entry
    terminal.until(b'Files: 2 saved', after, timeout=20)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 420, in until
    assert left > 0, f"outer PTY did not display {marker!r}"
           ^^^^^^^^
AssertionError: outer PTY did not display b'Files: 2 saved'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 127, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v1/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v1/sodactl', '--isolated']' returned non-zero exit status 1.

```

## T3で見つけた復帰待ち停止の修正（T2へ戻した差分）

復帰frameのACK後 `finish_switch` がReturningの描画証拠を公開しなかったため、入力列を予約できなかった。通常のpublish_frameの所有/queued/pending検査をそのまま使い、先行イベントで公開できなければ解消後に再描画する。fmt6.230秒、fmt check5.348秒成功。source1864件 SHA `0274ff31ecb1841f8dcb961b9d285337f6b86d00a263911ce4695dcc19328555`、通常TUI342/342成功50.436秒。

修正3行だけを外した負対照で、新規Viewer回帰試験の `viewer.witness.is_some()` assertが実際に失敗した（compile/setup失敗ではない）。ソースbytes/mode復元後にmanifest一致。保存済み同一fixed test binary SHA `fbf31e83d183de09092cfb3c049cabea4f1195e38e65f7203820072624227f55` /0755でexact再成功、全342件も再成功。共有targetの試験binaryは負対照版なので以後fixed保存版を使う。通常配布pairの再buildと実TTY成功はまだ。

### t2-t3-fix-tui-v3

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
   --> crates/tui/src/connection/tab.rs:893:19
    |
857 | impl TabConnection {
    | ------------------ method in this implementation
...
893 |     pub(crate) fn observes_questions(&self) -> bool {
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

warning: `sodashitsu-tui` (lib test) generated 12 warnings
    Finished `release` profile [optimized] target(s) in 47.91s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/a5c47deeab1c1069/out/sodashitsu_tui-a5c47deeab1c1069)

running 342 tests
test clipboard::tests::builds_the_wayland_commands_from_fixed_arguments ... ok
test clipboard::tests::chooses_the_supported_mime_in_preference_order ... ok
test clipboard::tests::selects_the_declared_local_session_and_excludes_ssh_and_wsl ... ok
test clipboard::tests::requires_one_named_seat_from_the_compositor ... ok
test connection::clipboard::tests::accepts_only_a_bounded_absolute_image_path_in_the_uploaded_format ... ok
test connection::dropped_file::tests::body_reports_premature_source_close_and_requires_credit ... ok
test connection::dropped_file::tests::lane_bounds_inflight_chunks_and_cancel ... ok
test connection::dropped_file::tests::commit_receipt_loss_and_auth_change_keep_save_uncertain ... ok
test connection::dropped_file::tests::saved_path_requires_current_managed_directory_and_safe_name ... ok
test connection::dropped_file::tests::retired_ids_are_consumed_without_reopening_lane_and_offsets_are_exact ... ok
test connection::git::tests::run_identity_and_unavailable_errors_fail_closed ... ok
test connection::git::tests::scoped_errors_distinguish_confirmed_loss_from_unavailable ... ok
test connection::git::tests::post_rejects_invalid_content_type_and_declared_oversize ... ok
test connection::git::tests::scoped_status_checks_run_and_pane_identity ... ok
test connection::git::tests::four_public_git_reads_send_scoped_correlated_bodies ... ok
test connection::machine::tests::catalog_rejects_duplicate_rows_and_noncanonical_ids ... ok
test connection::git::tests::scoped_post_preserves_error_codes_and_bounds_streamed_body ... ok
test connection::git::tests::status_404_is_not_a_stopped_pane_and_cancel_drops_the_socket ... ok
test connection::git::tests::scoped_git_routes_pin_physical_connection_and_keep_body ... ok
test connection::git::tests::envelopes_and_payloads_are_correlated_and_bounded ... ok
test connection::machine::tests::only_enabled_online_rows_produce_expected_physical_binding ... ok
test connection::machine::tests::owned_http_body_limit_and_cancel_drop_the_unix_stream ... ok
test connection::machine::tests::scope_rejects_each_changed_identity_and_invalid_capabilities ... ok
test connection::pane_arrangement::tests::begin_checks_owner_and_stopped_selection_with_other_live_run ... ok
test connection::pane_arrangement::tests::prepare_checks_runs_no_change_and_replace_hidden_live ... ok
test connection::pane_management::tests::before_requires_the_original_layout_selection_and_runs ... ok
test connection::pane_arrangement::tests::rejects_wrong_status_operation_and_unsorted_runs ... ok
test connection::pane_management::tests::strict_status_shape_operation_and_timeout_classification ... ok
test connection::pane_arrangement::tests::http_accepts_large_valid_reply_and_rejects_above_128k ... ok
test connection::pane_transfer::tests::begun_rejects_duplicate_workspaces_and_long_labels ... ok
test connection::pane_transfer::tests::malformed_and_wrong_operation_are_unknown ... ok
test connection::schedules::tests::only_a_valid_current_error_is_an_explicit_rejection ... ok
test connection::pane_transfer::tests::prepared_binds_owner_destination_reserved_and_selected_run ... ok
test connection::schedules::tests::revisions_reject_stale_snapshots_but_new_connections_start_fresh ... ok
test connection::tab::graph::tests::late_older_attempt_or_phase_cannot_replace_confirmed_receipt ... ok
test connection::pane_management::tests::real_pane_http_preserves_grant_and_nullable_and_bounds_response ... ok
test connection::tab::graph::tests::timed_out_form_request_still_drains_its_late_reply ... ok
test connection::tab::graph::tests::watch_coalesces_and_discards_a_read_older_than_the_notification ... ok
test connection::tab::inbox::sort_tests::occurred_time_descending_then_uuid_and_unknown_last ... ok
test connection::tab::inbox::tests::malformed_initial_and_active_events_are_not_empty_success ... ok
test connection::tab::inbox::tests::closing_pending_then_reopening_ignores_both_old_replies_and_old_events ... ok
test connection::tab::inbox::tests::unsubscribe_ack_requires_exact_matching_watch_and_a_success_result ... ok
test connection::tab::questions::tests::current_id_and_origin_are_required_and_response_is_sent_once ... ok
test connection::tab::questions::tests::changes_during_a_read_refresh_the_list_before_presenting ... ok
test connection::tab::questions::tests::invalid_input_retains_current_question_and_unknown_outcome_clears_it ... ok
test connection::tab::questions::tests::replies_with_presentation_and_repeated_list_ids_are_rejected ... ok
test clipboard::tests::reaps_a_real_helper_before_returning_from_cancel ... ok
test connection::tab::tests::input_and_control_replies_do_not_consume_one_another ... ok
test connection::tab::tests::one_packet_header_borrows_event_and_identity_without_choosing_a_frame_target_early ... ok
test connection::tab::tests::an_exact_terminal_is_located_in_its_workspace_even_when_not_active ... ok
test connection::tab::tests::unrelated_tabs_do_not_rebind_the_selected_geometry ... ok
test connection::tab::tests::pane_candidate_does_not_replace_original_run_proof ... ok
test connection::tab::tests::workspace_choices_use_the_rendered_order_and_keep_the_shown_identity ... ok
test connection::tab::tests::restore_empty_and_changed_run_require_explicit_selection ... ok
test connection::tab::waiting::tests::labels_cover_all_workspaces_and_track_membership_changes ... ok
test connection::tab::tests::input_requires_the_acknowledged_target_and_run ... ok
test connection::tab::tests::arrangement_candidate_can_verify_before_paint_without_replacing_expected_run ... ok
test connection::tab::tests::label_metadata_does_not_change_selection_proof ... ok
test connection::tab::waiting::tests::waiting_subscribes_once_and_ignores_another_watch_and_older_snapshots ... ok
test connection::tab_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::tab::waiting::decisions::tests::an_early_snapshot_after_timeout_cannot_release_the_write ... ok
test connection::tab::tests::retired_file_reply_does_not_steal_input_or_frames_on_real_socket ... ok
test connection::tests::response_requires_the_current_request_and_does_not_print_peer_messages ... ok
test connection::tab::waiting::decisions::tests::receipt_and_publication_must_both_arrive_in_either_order ... ok
test connection::tab::tests::tab_selection_uses_the_current_workspaces_order_and_wraps ... ok
test connection::workspace_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::tab_management::tests::response_requires_status_and_operation_to_match ... ok
test connection::tests::endpoint_accepts_only_a_numeric_loopback_origin_with_a_port ... ok
test connection::workspace_management::tests::strict_context_and_result_classification ... ok
test connection::tests::input_reply_requires_the_exact_request_and_accepted_bytes ... ok
test connection::tab::waiting::decisions::tests::an_explicit_failure_waits_for_a_read_and_a_replacement_can_stay_blocked ... ok
test file_source::tests::framed_protocol_handles_short_reads_and_limits ... ok
test graphics::tests::ancillary_and_indexed_transparency_are_decoded_without_metadata ... ok
test graphics::tests::kitty_chunks_are_bounded_and_place_below_text ... ok
test file_source::tests::invalid_start_does_not_occupy_source_slot ... ok
test file_source::tests::source_recheck_rejects_change_and_non_regular ... ok
test graphics::tests::charges_are_shared_and_released_with_last_owner ... ok
test connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit ... ok
test graphics::tests::png_decode_rejects_trailing_bytes_and_preserves_alpha ... ok
test file_source::tests::source_pins_inode_and_checks_empty_and_last_block ... ok
test input::scrollback::tests::encodes_only_supported_tracking_and_coordinate_ranges ... ok
test graphics::tests::sixel_respects_pixel_bounds_and_transparency ... ok
test input::scrollback::tests::sgr_is_bounded_and_retains_epoch ... ok
test graphics::tests::sixel_work_limit_applies_across_images ... ok
test input::tests::a_local_prefix_has_a_deadline_even_without_another_key ... ok
test input::tests::a_split_paste_opener_or_utf8_key_is_unfinished_input ... ok
test input::tests::all_lowercase_bracket_text_survives_a_stale_escape_probe ... ok
test input::tests::an_ambiguous_escape_probe_does_not_consume_new_bracket_text ... ok
test input::tests::delayed_paste_keeps_the_original_eligibility_and_its_body_boundary ... ok
test input::tests::delayed_reports_never_turn_into_pane_keys ... ok
test input::tests::each_partial_paste_start_remains_blocked_at_activation_even_after_timeout ... ok
test input::tests::an_incomplete_csi_from_before_activation_keeps_later_plain_text ... ok
test input::tests::an_unconfirmed_control_probe_releases_new_typing_and_keeps_local_quit ... ok
test input::tests::another_typing_fragment_cannot_extend_the_ambiguous_control_deadline ... ok
test input::tests::encoding_uses_the_committed_pane_modes_and_a_single_paste_request ... ok
test input::tests::even_the_two_byte_csi_introducer_can_hold_a_late_reply ... ok
test input::tests::committed_text_control_keys_and_utf8_survive_split_reads ... ok
test input::tests::cycles_only_for_active_prefix_keys_and_discards_a_started_old_paste ... ok
test input::tests::extended_local_chords_use_the_original_modifiers_and_input_boundary ... ok
test input::tests::fragmented_terminal_string_replies_are_consumed_through_the_terminator ... ok
test input::tests::extended_characters_drop_invalid_formats_and_do_not_copy_response_bytes ... ok
test input::tests::an_oversized_unconfirmed_string_releases_the_ordinary_bytes ... ok
test input::tests::extended_characters_started_before_activation_are_discarded_as_units ... ok
test connection::schedules::tests::timestamps_preserve_original_and_resolve_offsets_and_dst ... ok
test input::tests::graph_window_extended_commands_are_not_folded_into_terminal_keys ... ok
test input::tests::malformed_paste_has_no_transferable_body ... ok
test input::tests::only_live_unwrapped_control_v_is_a_clipboard_request ... ok
test input::tests::ordinary_cursor_and_status_reports_are_not_keys ... ok
test input::tests::extended_characters_use_ordinary_terminal_bytes_at_every_split ... ok
test input::tests::real_string_reports_can_still_complete_after_activation_in_separate_reads ... ok
test input::tests::split_malformed_extended_input_is_discarded_before_the_next_key ... ok
test input::tests::split_sgr_uses_the_epoch_at_its_first_escape ... ok
test input::tests::incomplete_keys_and_paste_from_before_the_first_paint_are_not_replayed ... ok
test input::tests::stale_escape_leaves_unrecognized_string_introducers_as_typing ... ok
test input::tests::overlong_terminal_replies_discard_their_tails_without_buffering ... ok
test input::tests::string_reports_keep_every_split_across_activation ... ok
test input::tests::oversized_paste_discards_the_entire_body_and_recovers_once ... ok
test input::tests::tab_management_overlay_escape_and_paste_remain_distinct ... ok
test input::tests::paste_is_literal_even_across_a_split_end_marker ... ok
test input::tests::waits_for_escape_and_sequences_then_routes_only_keys ... ok
test interactive::tests::a_painted_stopped_tab_enables_only_local_navigation ... ok
test input::tests::timing_out_an_activation_probe_preserves_a_split_utf8_character ... ok
test interactive::tests::an_unfinished_outer_paste_is_not_an_idle_input ... ok
test interactive::tests::arrangement_chord_and_replace_confirmation_require_distinct_reads ... ok
test interactive::tests::batch_keeps_first_boundary_candidates_in_order ... ok
test interactive::tests::batch_preserves_key_mouse_and_release_order_and_old_mouse_bytes ... ok
test interactive::tests::cancelling_reserved_file_preserves_only_queued_normal_input ... ok
test interactive::tests::focus_direction_requires_a_running_workspace_view_and_unmodified_keys ... ok
test interactive::tests::clipboard_reserves_its_position_and_releases_unused_capacity ... ok
test interactive::tests::fork_modal_consumes_only_a_fresh_confirm_or_cancel_and_never_pastes ... ok
test interactive::tests::git_overlay_quarantines_paste_mouse_and_preexisting_input ... ok
test interactive::tests::file_ack_and_rejection_release_reservation_unknown_discards_old_queue ... ok
test interactive::tests::file_chord_preserves_prior_read_and_reservation_orders_later_input ... ok
test interactive::tests::graph_extended_entry_and_tag_keys_preserve_modifiers ... ok
test interactive::tests::graph_window_keeps_split_paste_and_close_in_the_window_batch ... ok
test interactive::tests::fills_the_byte_limit_without_truncating_or_merging_pastes ... ok
test interactive::tests::history_overlay_routes_keys_and_never_pastes_into_pane ... ok
test interactive::tests::mouse_budget_counts_in_flight_and_only_coalesces_adjacent_matching_moves ... ok
test interactive::tests::graph_overlay_quarantines_existing_input_and_routes_paste_locally ... ok
test interactive::tests::graph_extended_printable_keys_are_local_form_input ... ok
test interactive::tests::fixed_pane_chord_notifies_and_preserves_same_read_input ... ok
test interactive::tests::only_a_painted_workspace_tab_accepts_the_zoom_chord ... ok
test interactive::tests::machine_open_discards_the_whole_read_and_partial_paste ... ok
test interactive::tests::only_enabled_ready_input_routes_unmodified_tab_navigation_keys ... ok
test interactive::tests::opening_gate_discards_keys_but_keeps_quit_and_cancel ... ok
test interactive::tests::ownership_switch_clears_opening_gate_and_new_input_works ... ok
test interactive::tests::pane_chord_and_confirmation_batches_are_distinct ... ok
test interactive::tests::machine_open_quarantines_partial_paste_and_utf8_across_reads ... ok
test interactive::tests::question_form_stale_escape_and_split_extended_key_stay_stale ... ok
test interactive::tests::machine_picker_and_disconnected_keep_cancel_open_and_quit_local ... ok
test interactive::tests::machine_reopen_requires_both_chord_bytes_to_be_eligible ... ok
test interactive::tests::queues_at_most_one_active_request_and_bounds_pending_jobs ... ok
test interactive::tests::schedule_overlay_keeps_keys_and_multiline_paste_out_of_pane ... ok
test interactive::tests::selection_pause_preserves_working_capacity_and_discards_queued_input ... ok
test interactive::tests::splits_require_a_painted_workspace_tab_and_unmodified_direction_keys ... ok
test interactive::tests::question_form_batches_keys_and_pastes_and_drops_pre_paint_bytes ... ok
test interactive::tests::question_form_extended_text_and_edit_keys_are_delivered_without_alt_or_meta ... ok
test interactive::tests::question_form_redraw_preserves_edits_and_marks_old_decisions ... ok
test interactive::tests::machine_reopen_rejects_backlog_and_keeps_fresh_disconnected_controls ... ok
test connection::tab::graph::tests::obsolete_large_read_results_are_evicted_before_mutation_results ... ok
test interactive::tests::tab_management_chords_reach_fixed_and_stopped_tabs ... ok
test interactive::tests::waiting_list_uses_the_existing_hotkey_and_a_separate_input_boundary ... ok
test interactive::tests::tab_management_overlays_consume_keys_pastes_and_cancel ... ok
test interactive::tests::question_keys_use_the_painted_overlay_and_reject_modified_enter ... ok
test interactive::tests::question_form_long_utf8_paste_across_reads_is_bounded ... ok
test interactive::tests::worktree_branch_editor_preserves_key_order_and_consumes_bracketed_paste ... ok
test navigation::tests::directional_neighbours_use_the_closest_matching_split_and_first_running_leaf ... ok
test interactive::tests::workspace_picker_consumes_only_local_keys_after_it_is_displayed ... ok
test navigation::tests::uses_the_split_order_and_skips_apps_in_the_current_tab ... ok
test projection::tests::compact_row_keys_preserve_the_exact_spelling_and_support_other_text_keys ... ok
test projection::tests::an_already_classified_frame_still_checks_its_tag_and_complete_transaction ... ok
test projection::tests::graphics_plan_uses_active_buffer_and_excludes_history ... ok
test projection::tests::browse_geometry_uses_same_rows_for_hits_and_graphics ... ok
test projection::tests::missing_graphics_clears_previously_drawable_image ... ok
test projection::tests::copy_distinguishes_padding_real_space_and_combining_glyphs ... ok
test projection::tests::commits_current_producer_rows_and_reuses_only_referenced_delta_rows ... ok
test projection::tests::rejects_wrong_run_incomplete_and_unsafe_rows_before_publishing ... ok
test projection::tests::invalid_or_missing_graphics_does_not_discard_text_commit ... ok
test projection::tests::current_row_metadata_is_required_and_consistent ... ok
test projection::tests::search_repeats_in_both_directions_and_wraps ... ok
test projection::tests::search_wraps_back_to_a_single_match ... ok
test projection::tests::native_trailing_tab_is_trimmed_for_copy_search_and_line_end ... ok
test projection::tests::decodes_the_event_independently_of_order_without_relaxing_the_object_format ... ok
test projection::tests::native_commit_ignores_optional_graphics_and_paints_text ... ok
test projection::tests::tab_pane_paints_only_its_assigned_cells_and_clips_a_wide_edge ... ok
test projection::tests::tab_cursor_maps_into_the_visible_region_and_respects_hidden_or_clipped_cells ... ok
test projection::tests::scrollback_selection_copy_wrap_unicode_search_and_stale_keys ... ok
test projection::tests::graphics_plan_requires_complete_visible_cells_and_preserves_wide_text ... ok
test projection::tests::preserves_combining_marks_on_a_producer_tab_and_rejects_extra_base_glyphs ... ok
test tab_layout::tests::zoom_uses_the_entire_grid_and_tiny_regions_never_underflow ... ok
test tty::tests::an_incomplete_cursor_reply_does_not_consume_the_quit_prefix ... ok
test tty::tests::kitty_probe_is_a_decodable_png ... ok
test projection::tests::unchanged_graphics_reuses_current_asset_and_bad_png_keeps_only_marker ... ok
test tty::tests::aborted_frame_ledger_retains_only_targeted_cleanup ... ok
test projection::tests::uses_the_active_buffer_and_keeps_the_cursor_in_a_short_viewport ... ok
test tab_layout::tests::splits_nested_axes_with_the_existing_rounding_and_keeps_one_global_header ... ok
test projection::tests::selection_rejects_changed_intermediate_row_and_clamps_top_after_resize ... ok
test tty::tests::mouse_permanent_conflict_never_changes_the_terminal ... ok
test tty::tests::capability_evidence_is_bounded_and_exact ... ok
test tty::tests::mouse_lease_restores_exclusive_tracking_and_encoding ... ok
test tty::tests::mouse_mismatched_verification_rolls_back_and_checks_previous_modes ... ok
test tty::tests::image_candidates_require_explicit_sixel_and_no_multiplexer ... ok
test tty::tests::mouse_replies_keep_unsupported_and_permanent_states_distinct ... ok
test tty::tests::mode_queries_ignore_partial_and_unrelated_input ... ok
test tty::tests::osc_copy_survives_caller_cancellation_before_restore ... ok
test tty::tests::pane_image_candidates_respect_other_panes_ownership ... ok
test projection::tests::metadata_exhaustion_keeps_text_and_later_graphics_recover ... ok
test file_source::tests::host_poll_reply_retains_partial_header_and_body_across_cancellation ... ok
test view::tab::agent_fork::notice::tests::notice_result_and_reason_precede_the_long_checkout_path ... ok
test view::tab::agent_fork::tests::exiting_retires_the_notice_before_waiting_for_the_clipboard ... ok
test projection::tests::graphics_browse_horizontal_clip_uses_source_and_destination_columns ... ok
test view::tab::agent_fork::tests::leaving_before_a_fork_result_is_drawn_preserves_the_receipt ... ok
test projection::tests::invalid_reused_width_and_repeated_keys_leave_the_previous_snapshot_available ... ok
test view::tab::agent_fork::branch::tests::branch_editing_preserves_unicode_boundaries_and_rejects_invalid_pastes ... ok
test view::tab::agent_fork::worktree::tests::path_on_exit_is_escaped_and_branch_view_does_not_split_a_character ... ok
test view::tab::file_transfer::tests::paste_keeps_complete_ordered_paths_and_quotes ... ok
test view::tab::file_transfer::tests::remote_hold_is_remaining_time_and_never_zero_or_late ... ok
test view::tab::file_transfer::tests::sent_prefix_alone_gets_ack_or_unknown ... ok
test view::tab::file_transfer::tests::confirmation_is_one_fresh_unmodified_key ... ok
test view::tab::file_transfer::tests::editor_add_delete_and_inspect_boundaries ... ok
test projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe ... ok
test view::tab::file_transfer::tests::target_identity_allows_new_buffer_but_not_new_run_or_socket ... ok
test view::tab::git::tests::changing_mode_or_back_invalidates_all_older_reads ... ok
test view::tab::git::tests::history_pan_and_selection_survive_a_diff_round_trip ... ok
test view::tab::git::tests::local_project_invalidation_keeps_diff_back_then_close_and_notice ... ok
test view::tab::git::tests::remote_git_heading_identifies_the_selected_machine ... ok
test view::tab::git::tests::remote_refresh_keeps_the_same_diff_on_ordinary_failure_and_invalidates_on_owner_loss ... ok
test view::tab::git::tests::diff_scroll_and_control_characters_are_safe ... ok
test view::tab::git::tests::distinct_same_path_rows_and_navigation_are_preserved ... ok
test view::tab::git::tests::enter_then_escape_in_one_batch_clears_unsent_read ... ok
test view::tab::git::tests::switching_diff_never_displays_previous_patch_while_loading ... ok
test view::tab::git::tests::repository_disappearance_clears_all_cached_content ... ok
test view::tab::graph::connection_render_tests::both_link_and_fork_connect_to_the_correct_side_after_nodes_are_drawn ... ok
test view::tab::graph::forms::tests::add_requires_separate_review_and_freezes_payload ... ok
test view::tab::graph::forms::tests::app_only_tabs_remain_targets_but_apps_never_become_endpoint_choices ... ok
test view::tab::graph::forms::tests::conflict_reads_again_and_preserves_draft_without_resending ... ok
test view::tab::graph::forms::tests::escape_during_add_closes_without_losing_payload_or_late_receipt ... ok
test view::tab::graph::connection_render_tests::vertically_separated_nodes_keep_both_routes_visible_in_final_cells ... ok
test view::tab::graph::connection_render_tests::visible_node_text_keeps_child_counts_and_distinguishes_apps ... ok
test view::tab::graph::forms::tests::late_update_reply_does_not_fence_current_form_input ... ok
test view::tab::graph::forms::tests::paste_only_edits_text_and_narrow_output_filters_controls ... ok
test view::tab::graph::forms::tests::review_transition_fences_the_tail_of_a_single_batch ... ok
test view::tab::graph::forms::tests::stale_graph_cannot_confirm_mutation ... ok
test view::tab::graph::forms::tests::text_cursor_edits_unicode_without_executing_pasted_enter ... ok
test view::tab::graph::forms::tests::unknown_never_continues_and_partial_requires_explicit_action ... ok
test view::tab::graph::layout::tests::node_and_background_drags_survive_own_redraw_and_never_click_after_motion ... ok
test view::tab::graph::layout::tests::resize_invalidates_gesture_and_extreme_segments_are_clipped ... ok
test view::tab::graph::tests::ids_names_keyboard_and_narrow_screen_are_visible_without_control_injection ... ok
test view::tab::graph::window::tests::queued_mouse_requires_a_sent_press_and_current_generation ... ok
test view::tab::history::tests::changed_project_cannot_be_restored_by_changing_it_back ... ok
test view::tab::graph::layout::tests::labels_strip_terminal_and_direction_controls_and_clip_wide_characters ... ok
test view::tab::history::tests::child_focus_then_explicit_return_to_original_is_not_overwritten ... ok
test view::tab::graph::window::tests::mouse_coordinates_are_limited_to_the_window_and_exclude_history ... ok
test view::tab::history::tests::display_treats_session_fields_as_text ... ok
test view::tab::history::tests::narrow_view_keeps_selected_title_path_tail_and_utc_time ... ok
test view::tab::history::tests::path_pages_distinguish_equal_tails_and_return_to_tail ... ok
test view::tab::history::tests::selection_is_cleared_after_connection_failure ... ok
test view::tab::history::tests::focus_change_then_return_invalidates_the_original_selection ... ok
test view::tab::inbox::tests::moved_or_replaced_row_clears_selection_without_auto_selecting_another ... ok
test view::tab::inbox::tests::strips_terminal_controls_and_bidi_but_keeps_unicode ... ok
test view::tab::inbox::tests::missing_and_future_occurrence_are_unknown ... ok
test view::tab::inbox::tests::details_extend_collisions_ignore_duplicates_and_obey_width ... ok
test view::tab::inbox::tests::identity_reconciliation_retains_selection_across_reordering ... ok
test projection::tests::enforces_frame_transaction_and_combined_retention_limits ... ok
test connection::git::tests::unsupported_remote_starts_no_git_or_status_or_project_connection ... ok
test connection::machine::tests::remote_legacy_http_rejects_before_connecting_to_a ... ok
test view::tab::machine::ownership_tests::remote_git_capability_gates_open_before_input_is_suspended ... ok
test tty::tests::resize_discards_stale_replies_even_if_grid_returns_and_timeout_is_final ... ok
test tty::tests::resize_reports_inside_a_paste_started_before_capability_are_ignored ... ok
test projection::tests::large_wire_with_many_valid_spans_draws_within_metadata_budget ... ok
test tty::tests::contradictory_mouse_replies_fall_back_or_roll_back ... ok
test view::tab::machine::ownership_tests::tab_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::ownership_tests::remote_unsupported_git_keeps_same_read_keys_for_the_current_pane ... ok
test view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key ... ok
test view::tab::machine::ownership_tests::file_returning_reserves_only_after_restored_frame_ack_and_starts_recheck ... ok
test view::tab::machine::ownership_tests::real_viewer_quarantines_the_whole_browse_boundary_read ... ok
test view::tab::machine::ownership_tests::redisplaying_same_tab_keeps_tab_return_but_changing_scope_clears_it ... ok
test view::tab::machine::ownership_tests::managed_child_requires_exact_new_run_and_layout_before_display ... ok
test view::tab::machine::ownership_tests::transfer_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::ownership_tests::arrangement_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::ownership_tests::real_viewer_rail_drag_clamps_outside_and_does_not_mix_gestures ... ok
test view::tab::machine::ownership_tests::workspace_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::tests::cancelled_candidate_keeps_disconnected_origin_reason_and_target ... ok
test view::tab::machine::ownership_tests::real_viewer_cursor_respects_the_shared_body_and_rail ... ok
test view::tab::machine::tests::picker_transport_keeps_live_restorable_and_preserves_disconnected_reason ... ok
test view::tab::machine::tests::same_target_from_another_realm_is_not_the_same_clipboard_owner ... ok
test view::tab::machine::tests::unauthorized_while_picking_overrides_live_and_cancel_does_not_restore ... ok
test view::tab::machine::tests::catalog_failure_keeps_local_and_reconnect_distinguishes_offline_from_changed ... ok
test view::tab::pane_arrangement::tests::ratio_uses_nearest_axis_and_draft ... ok
test view::tab::machine::tests::list_follows_cursor_and_filters_control_characters ... ok
test view::tab::pane_arrangement::tests::replace_n_cancels_even_when_read_contains_other_keys ... ok
test view::tab::pane_transfer::tests::colliding_ids_show_enlarge_and_block_confirmation_but_allow_cancel ... ok
test view::tab::machine::ownership_tests::workspace_management_start_quarantines_same_read ... ok
test view::tab::pane_transfer::tests::confirmation_requires_one_fresh_key_and_rejects_paste ... ok
test view::tab::pane_arrangement::tests::frame_identifies_source_peer_edge_and_scrolls_to_last_of_64 ... ok
test view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys ... ok
test view::tab::pane_transfer::tests::kind_transition_discards_tail_and_collision_ids_extend ... ok
test view::tab::pane_arrangement::tests::phase_transition_drops_same_read_and_replace_requires_single_y ... ok
test view::tab::questions::form::tests::empty_optional_text_is_omitted_without_dropping_empty_edit_or_showing_condition ... ok
test view::tab::pane_transfer::tests::five_rows_show_identity_before_long_names_and_cancel_survives_small_size ... ok
test view::tab::questions::form::tests::focused_choice_rank_and_table_rows_follow_keyboard ... ok
test view::tab::pane_management::tests::close_accepts_only_a_distinct_physical_y_read ... ok
test view::tab::questions::form::tests::same_read_edits_keep_draft_and_discard_decisions_without_validation ... ok
test view::tab::questions::form::tests::long_text_cursor_is_visible_after_edit_and_manual_scroll ... ok
test view::tab::questions::form::tests::tiny_terminal_and_resize_preserve_draft_and_focus ... ok
test view::tab::questions::tests::question_text_wraps_to_cells_and_only_prints_text ... ok
test view::tab::schedule::tests::delayed_save_and_other_operations_do_not_close_a_new_draft ... ok
test view::tab::schedule::tests::delete_confirmation_is_bound_to_selected_id ... ok
test view::tab::questions::form::tests::form_view_handles_conditions_other_comments_rank_table_and_paste ... ok
test view::tab::schedule::tests::save_reply_cannot_close_a_draft_changed_while_saving ... ok
test view::tab::questions::form::tests::oversize_paste_does_not_modify_draft_and_sets_error ... ok
test view::tab::questions::form::tests::optional_empty_multi_is_omitted_and_blank_other_is_rejected ... ok
test view::tab::schedule::tests::multiline_body_wraps_and_keeps_the_cursor_line_visible ... ok
test view::tab::scrollback::tests::owner_distinguishes_realm_socket_scope_run_and_buffer ... ok
test view::tab::tests::ack_waits_for_the_cursor_tail_of_the_same_frame ... ok
test view::tab::machine::ownership_tests::unsupported_workspace_management_keeps_same_read_keys ... ok
test view::tab::tests::frame_queue_allows_another_pane_but_rejects_same_owner_or_pause ... ok
test view::tab::schedule::tests::multiline_paste_and_escape_are_local_to_edit ... ok
test view::tab::tests::graphics_frame_failure_or_signal_never_acknowledges ... ok
test view::tab::tab_management::draft::tests::unicode_editing_rejects_whole_invalid_insert ... ok
test view::tab::workspace_management::tests::workspace_return_is_scoped_to_the_child_and_focus_races_fail ... ok
test view::tests::an_expired_projection_is_ready_before_the_timer_driver_ticks ... ok
test view::tab::waiting::tests::same_rank_cannot_select_a_different_live_notice ... ok
test view::tab::workspace_management::tests::confirmation_shows_impact_and_sanitizes_label ... ok
test view::tests::resize_during_ack_waits_for_the_same_send_once ... ok
test view::tab::tab_management::tests::confirmation_is_explicit_and_labels_cannot_inject_terminal_commands ... ok
test view::tests::heading_marks_use_the_filtered_visible_width ... ok
test view::tests::pre_ack_rejects_queued_and_unexpected_frames_before_following_invalidation ... ok
test view::tab::tests::history_admission_rejects_queued_run_events ... ok
test connection::pane_arrangement::tests::http_sends_once_and_preserves_grant ... ok
test view::tab::machine::ownership_tests::real_viewer_discards_browse_when_the_same_run_changes_buffer ... ok
test projection::tests::selection_limit_does_not_allow_a_partial_copy ... ok
test tty::tests::mouse_interrupted_setting_keeps_restoration_ledger ... ok
test view::tab::machine::ownership_tests::real_viewer_preserves_same_read_key_and_mouse_order ... ok
test view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input ... ok
test view::tab::machine::ownership_tests::failed_remote_source_cancels_old_stage_and_keeps_normal_input_usable ... ok
test tty::tests::mouse_unanswered_queries_do_not_start_a_lease ... ok
test projection::tests::copy_and_search_stop_at_their_independent_budgets ... ok
test view::tab::tests::graphics_frame_writes_the_tty_tail_before_acknowledging ... ok
test tty::tests::osc_zero_byte_write_is_not_sent ... ok
test tty::tests::osc_partial_write_is_unknown_and_terminates_the_string ... ok
test tty::tests::restores_the_actual_tty_after_a_blocked_draw ... ok

test result: ok. 342 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.47s


```

### t2-t3-negative-returning-v3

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
   --> crates/tui/src/connection/tab.rs:893:19
    |
857 | impl TabConnection {
    | ------------------ method in this implementation
...
893 |     pub(crate) fn observes_questions(&self) -> bool {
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

warning: `sodashitsu-tui` (lib test) generated 12 warnings
    Finished `release` profile [optimized] target(s) in 1m 01s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/a5c47deeab1c1069/out/sodashitsu_tui-a5c47deeab1c1069)

running 1 test

thread 'view::tab::machine::ownership_tests::file_returning_reserves_only_after_restored_frame_ack_and_starts_recheck' (2573768) panicked at crates/tui/src/view/tab/machine/ownership_tests.rs:2257:5:
assertion failed: viewer.witness.is_some()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test view::tab::machine::ownership_tests::file_returning_reserves_only_after_restored_frame_ack_and_starts_recheck ... FAILED

failures:

failures:
    view::tab::machine::ownership_tests::file_returning_reserves_only_after_restored_frame_ack_and_starts_recheck

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 341 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`

```

### t2-t3-fixed-same-exact-v3

```text

running 1 test
test view::tab::machine::ownership_tests::file_returning_reserves_only_after_restored_frame_ack_and_starts_recheck ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 341 filtered out; finished in 0.01s


```

### t2-t3-fixed-same-all-v3

```text

running 342 tests
test clipboard::tests::builds_the_wayland_commands_from_fixed_arguments ... ok
test clipboard::tests::requires_one_named_seat_from_the_compositor ... ok
test clipboard::tests::chooses_the_supported_mime_in_preference_order ... ok
test clipboard::tests::selects_the_declared_local_session_and_excludes_ssh_and_wsl ... ok
test connection::clipboard::tests::accepts_only_a_bounded_absolute_image_path_in_the_uploaded_format ... ok
test connection::dropped_file::tests::body_reports_premature_source_close_and_requires_credit ... ok
test connection::dropped_file::tests::commit_receipt_loss_and_auth_change_keep_save_uncertain ... ok
test connection::dropped_file::tests::lane_bounds_inflight_chunks_and_cancel ... ok
test connection::dropped_file::tests::retired_ids_are_consumed_without_reopening_lane_and_offsets_are_exact ... ok
test connection::dropped_file::tests::saved_path_requires_current_managed_directory_and_safe_name ... ok
test connection::git::tests::run_identity_and_unavailable_errors_fail_closed ... ok
test connection::git::tests::scoped_errors_distinguish_confirmed_loss_from_unavailable ... ok
test connection::git::tests::post_rejects_invalid_content_type_and_declared_oversize ... ok
test connection::git::tests::scoped_status_checks_run_and_pane_identity ... ok
test connection::git::tests::scoped_git_routes_pin_physical_connection_and_keep_body ... ok
test connection::git::tests::four_public_git_reads_send_scoped_correlated_bodies ... ok
test connection::git::tests::scoped_post_preserves_error_codes_and_bounds_streamed_body ... ok
test connection::git::tests::status_404_is_not_a_stopped_pane_and_cancel_drops_the_socket ... ok
test connection::git::tests::envelopes_and_payloads_are_correlated_and_bounded ... ok
test connection::machine::tests::catalog_rejects_duplicate_rows_and_noncanonical_ids ... ok
test clipboard::tests::reaps_a_real_helper_before_returning_from_cancel ... ok
test connection::machine::tests::scope_rejects_each_changed_identity_and_invalid_capabilities ... ok
test connection::machine::tests::only_enabled_online_rows_produce_expected_physical_binding ... ok
test connection::machine::tests::owned_http_body_limit_and_cancel_drop_the_unix_stream ... ok
test connection::pane_management::tests::before_requires_the_original_layout_selection_and_runs ... ok
test connection::pane_arrangement::tests::prepare_checks_runs_no_change_and_replace_hidden_live ... ok
test connection::pane_arrangement::tests::begin_checks_owner_and_stopped_selection_with_other_live_run ... ok
test connection::pane_arrangement::tests::rejects_wrong_status_operation_and_unsorted_runs ... ok
test connection::schedules::tests::only_a_valid_current_error_is_an_explicit_rejection ... ok
test connection::pane_transfer::tests::malformed_and_wrong_operation_are_unknown ... ok
test connection::pane_management::tests::strict_status_shape_operation_and_timeout_classification ... ok
test connection::tab::graph::tests::late_older_attempt_or_phase_cannot_replace_confirmed_receipt ... ok
test connection::schedules::tests::revisions_reject_stale_snapshots_but_new_connections_start_fresh ... ok
test connection::pane_transfer::tests::begun_rejects_duplicate_workspaces_and_long_labels ... ok
test connection::tab::graph::tests::timed_out_form_request_still_drains_its_late_reply ... ok
test connection::tab::graph::tests::watch_coalesces_and_discards_a_read_older_than_the_notification ... ok
test connection::pane_transfer::tests::prepared_binds_owner_destination_reserved_and_selected_run ... ok
test connection::tab::inbox::tests::closing_pending_then_reopening_ignores_both_old_replies_and_old_events ... ok
test connection::tab::inbox::sort_tests::occurred_time_descending_then_uuid_and_unknown_last ... ok
test connection::tab::questions::tests::changes_during_a_read_refresh_the_list_before_presenting ... ok
test connection::pane_arrangement::tests::http_accepts_large_valid_reply_and_rejects_above_128k ... ok
test connection::tab::inbox::tests::malformed_initial_and_active_events_are_not_empty_success ... ok
test connection::tab::questions::tests::current_id_and_origin_are_required_and_response_is_sent_once ... ok
test connection::tab::questions::tests::replies_with_presentation_and_repeated_list_ids_are_rejected ... ok
test connection::tab::questions::tests::invalid_input_retains_current_question_and_unknown_outcome_clears_it ... ok
test connection::tab::inbox::tests::unsubscribe_ack_requires_exact_matching_watch_and_a_success_result ... ok
test connection::pane_management::tests::real_pane_http_preserves_grant_and_nullable_and_bounds_response ... ok
test connection::tab::tests::input_requires_the_acknowledged_target_and_run ... ok
test connection::tab::tests::input_and_control_replies_do_not_consume_one_another ... ok
test connection::tab::tests::an_exact_terminal_is_located_in_its_workspace_even_when_not_active ... ok
test connection::tab::tests::one_packet_header_borrows_event_and_identity_without_choosing_a_frame_target_early ... ok
test connection::tab::tests::pane_candidate_does_not_replace_original_run_proof ... ok
test connection::tab::tests::restore_empty_and_changed_run_require_explicit_selection ... ok
test connection::tab::tests::label_metadata_does_not_change_selection_proof ... ok
test connection::tab::tests::unrelated_tabs_do_not_rebind_the_selected_geometry ... ok
test connection::tab::tests::workspace_choices_use_the_rendered_order_and_keep_the_shown_identity ... ok
test connection::tab::tests::arrangement_candidate_can_verify_before_paint_without_replacing_expected_run ... ok
test connection::tab::waiting::decisions::tests::an_early_snapshot_after_timeout_cannot_release_the_write ... ok
test connection::tab::waiting::decisions::tests::an_explicit_failure_waits_for_a_read_and_a_replacement_can_stay_blocked ... ok
test connection::tab_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::tab::waiting::decisions::tests::receipt_and_publication_must_both_arrive_in_either_order ... ok
test connection::tab::tests::tab_selection_uses_the_current_workspaces_order_and_wraps ... ok
test connection::tab::waiting::tests::waiting_subscribes_once_and_ignores_another_watch_and_older_snapshots ... ok
test connection::tests::input_reply_requires_the_exact_request_and_accepted_bytes ... ok
test connection::tests::response_requires_the_current_request_and_does_not_print_peer_messages ... ok
test connection::workspace_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::tab::waiting::tests::labels_cover_all_workspaces_and_track_membership_changes ... ok
test connection::tab_management::tests::response_requires_status_and_operation_to_match ... ok
test file_source::tests::framed_protocol_handles_short_reads_and_limits ... ok
test connection::tests::endpoint_accepts_only_a_numeric_loopback_origin_with_a_port ... ok
test connection::workspace_management::tests::strict_context_and_result_classification ... ok
test connection::tab::tests::retired_file_reply_does_not_steal_input_or_frames_on_real_socket ... ok
test file_source::tests::invalid_start_does_not_occupy_source_slot ... ok
test graphics::tests::kitty_chunks_are_bounded_and_place_below_text ... ok
test input::scrollback::tests::encodes_only_supported_tracking_and_coordinate_ranges ... ok
test input::scrollback::tests::sgr_is_bounded_and_retains_epoch ... ok
test graphics::tests::charges_are_shared_and_released_with_last_owner ... ok
test input::tests::a_split_paste_opener_or_utf8_key_is_unfinished_input ... ok
test input::tests::an_ambiguous_escape_probe_does_not_consume_new_bracket_text ... ok
test input::tests::all_lowercase_bracket_text_survives_a_stale_escape_probe ... ok
test input::tests::an_incomplete_csi_from_before_activation_keeps_later_plain_text ... ok
test graphics::tests::ancillary_and_indexed_transparency_are_decoded_without_metadata ... ok
test graphics::tests::sixel_respects_pixel_bounds_and_transparency ... ok
test input::tests::an_unconfirmed_control_probe_releases_new_typing_and_keeps_local_quit ... ok
test input::tests::an_oversized_unconfirmed_string_releases_the_ordinary_bytes ... ok
test file_source::tests::source_pins_inode_and_checks_empty_and_last_block ... ok
test file_source::tests::source_recheck_rejects_change_and_non_regular ... ok
test input::tests::committed_text_control_keys_and_utf8_survive_split_reads ... ok
test graphics::tests::png_decode_rejects_trailing_bytes_and_preserves_alpha ... ok
test input::tests::delayed_paste_keeps_the_original_eligibility_and_its_body_boundary ... ok
test input::tests::another_typing_fragment_cannot_extend_the_ambiguous_control_deadline ... ok
test input::tests::a_local_prefix_has_a_deadline_even_without_another_key ... ok
test input::tests::delayed_reports_never_turn_into_pane_keys ... ok
test input::tests::each_partial_paste_start_remains_blocked_at_activation_even_after_timeout ... ok
test input::tests::encoding_uses_the_committed_pane_modes_and_a_single_paste_request ... ok
test connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit ... ok
test input::tests::extended_characters_use_ordinary_terminal_bytes_at_every_split ... ok
test input::tests::cycles_only_for_active_prefix_keys_and_discards_a_started_old_paste ... ok
test input::tests::extended_local_chords_use_the_original_modifiers_and_input_boundary ... ok
test input::tests::even_the_two_byte_csi_introducer_can_hold_a_late_reply ... ok
test graphics::tests::sixel_work_limit_applies_across_images ... ok
test input::tests::extended_characters_drop_invalid_formats_and_do_not_copy_response_bytes ... ok
test input::tests::fragmented_terminal_string_replies_are_consumed_through_the_terminator ... ok
test input::tests::malformed_paste_has_no_transferable_body ... ok
test input::tests::only_live_unwrapped_control_v_is_a_clipboard_request ... ok
test input::tests::overlong_terminal_replies_discard_their_tails_without_buffering ... ok
test input::tests::extended_characters_started_before_activation_are_discarded_as_units ... ok
test input::tests::graph_window_extended_commands_are_not_folded_into_terminal_keys ... ok
test input::tests::oversized_paste_discards_the_entire_body_and_recovers_once ... ok
test input::tests::paste_is_literal_even_across_a_split_end_marker ... ok
test input::tests::incomplete_keys_and_paste_from_before_the_first_paint_are_not_replayed ... ok
test input::tests::ordinary_cursor_and_status_reports_are_not_keys ... ok
test input::tests::string_reports_keep_every_split_across_activation ... ok
test input::tests::tab_management_overlay_escape_and_paste_remain_distinct ... ok
test input::tests::real_string_reports_can_still_complete_after_activation_in_separate_reads ... ok
test input::tests::stale_escape_leaves_unrecognized_string_introducers_as_typing ... ok
test interactive::tests::fixed_pane_chord_notifies_and_preserves_same_read_input ... ok
test interactive::tests::file_chord_preserves_prior_read_and_reservation_orders_later_input ... ok
test input::tests::timing_out_an_activation_probe_preserves_a_split_utf8_character ... ok
test interactive::tests::focus_direction_requires_a_running_workspace_view_and_unmodified_keys ... ok
test input::tests::waits_for_escape_and_sequences_then_routes_only_keys ... ok
test interactive::tests::fork_modal_consumes_only_a_fresh_confirm_or_cancel_and_never_pastes ... ok
test interactive::tests::an_unfinished_outer_paste_is_not_an_idle_input ... ok
test interactive::tests::a_painted_stopped_tab_enables_only_local_navigation ... ok
test input::tests::split_malformed_extended_input_is_discarded_before_the_next_key ... ok
test input::tests::split_sgr_uses_the_epoch_at_its_first_escape ... ok
test interactive::tests::git_overlay_quarantines_paste_mouse_and_preexisting_input ... ok
test interactive::tests::graph_extended_entry_and_tag_keys_preserve_modifiers ... ok
test interactive::tests::arrangement_chord_and_replace_confirmation_require_distinct_reads ... ok
test interactive::tests::batch_keeps_first_boundary_candidates_in_order ... ok
test interactive::tests::graph_overlay_quarantines_existing_input_and_routes_paste_locally ... ok
test interactive::tests::graph_window_keeps_split_paste_and_close_in_the_window_batch ... ok
test interactive::tests::batch_preserves_key_mouse_and_release_order_and_old_mouse_bytes ... ok
test interactive::tests::cancelling_reserved_file_preserves_only_queued_normal_input ... ok
test interactive::tests::history_overlay_routes_keys_and_never_pastes_into_pane ... ok
test interactive::tests::clipboard_reserves_its_position_and_releases_unused_capacity ... ok
test interactive::tests::machine_open_discards_the_whole_read_and_partial_paste ... ok
test connection::tab::graph::tests::obsolete_large_read_results_are_evicted_before_mutation_results ... ok
test interactive::tests::machine_reopen_requires_both_chord_bytes_to_be_eligible ... ok
test interactive::tests::machine_open_quarantines_partial_paste_and_utf8_across_reads ... ok
test interactive::tests::file_ack_and_rejection_release_reservation_unknown_discards_old_queue ... ok
test interactive::tests::fills_the_byte_limit_without_truncating_or_merging_pastes ... ok
test interactive::tests::mouse_budget_counts_in_flight_and_only_coalesces_adjacent_matching_moves ... ok
test interactive::tests::only_a_painted_workspace_tab_accepts_the_zoom_chord ... ok
test interactive::tests::machine_picker_and_disconnected_keep_cancel_open_and_quit_local ... ok
test interactive::tests::graph_extended_printable_keys_are_local_form_input ... ok
test interactive::tests::only_enabled_ready_input_routes_unmodified_tab_navigation_keys ... ok
test interactive::tests::opening_gate_discards_keys_but_keeps_quit_and_cancel ... ok
test interactive::tests::pane_chord_and_confirmation_batches_are_distinct ... ok
test interactive::tests::ownership_switch_clears_opening_gate_and_new_input_works ... ok
test interactive::tests::question_form_stale_escape_and_split_extended_key_stay_stale ... ok
test interactive::tests::machine_reopen_rejects_backlog_and_keeps_fresh_disconnected_controls ... ok
test interactive::tests::question_form_batches_keys_and_pastes_and_drops_pre_paint_bytes ... ok
test interactive::tests::question_form_redraw_preserves_edits_and_marks_old_decisions ... ok
test interactive::tests::question_keys_use_the_painted_overlay_and_reject_modified_enter ... ok
test connection::schedules::tests::timestamps_preserve_original_and_resolve_offsets_and_dst ... ok
test interactive::tests::splits_require_a_painted_workspace_tab_and_unmodified_direction_keys ... ok
test interactive::tests::question_form_extended_text_and_edit_keys_are_delivered_without_alt_or_meta ... ok
test interactive::tests::queues_at_most_one_active_request_and_bounds_pending_jobs ... ok
test interactive::tests::schedule_overlay_keeps_keys_and_multiline_paste_out_of_pane ... ok
test interactive::tests::selection_pause_preserves_working_capacity_and_discards_queued_input ... ok
test interactive::tests::question_form_long_utf8_paste_across_reads_is_bounded ... ok
test interactive::tests::worktree_branch_editor_preserves_key_order_and_consumes_bracketed_paste ... ok
test navigation::tests::directional_neighbours_use_the_closest_matching_split_and_first_running_leaf ... ok
test interactive::tests::tab_management_chords_reach_fixed_and_stopped_tabs ... ok
test interactive::tests::tab_management_overlays_consume_keys_pastes_and_cancel ... ok
test navigation::tests::uses_the_split_order_and_skips_apps_in_the_current_tab ... ok
test interactive::tests::workspace_picker_consumes_only_local_keys_after_it_is_displayed ... ok
test interactive::tests::waiting_list_uses_the_existing_hotkey_and_a_separate_input_boundary ... ok
test projection::tests::current_row_metadata_is_required_and_consistent ... ok
test file_source::tests::host_poll_reply_retains_partial_header_and_body_across_cancellation ... ok
test projection::tests::compact_row_keys_preserve_the_exact_spelling_and_support_other_text_keys ... ok
test projection::tests::commits_current_producer_rows_and_reuses_only_referenced_delta_rows ... ok
test projection::tests::decodes_the_event_independently_of_order_without_relaxing_the_object_format ... ok
test projection::tests::browse_geometry_uses_same_rows_for_hits_and_graphics ... ok
test projection::tests::graphics_plan_requires_complete_visible_cells_and_preserves_wide_text ... ok
test projection::tests::native_trailing_tab_is_trimmed_for_copy_search_and_line_end ... ok
test projection::tests::invalid_reused_width_and_repeated_keys_leave_the_previous_snapshot_available ... ok
test projection::tests::preserves_combining_marks_on_a_producer_tab_and_rejects_extra_base_glyphs ... ok
test projection::tests::search_repeats_in_both_directions_and_wraps ... ok
test projection::tests::scrollback_selection_copy_wrap_unicode_search_and_stale_keys ... ok
test projection::tests::invalid_or_missing_graphics_does_not_discard_text_commit ... ok
test projection::tests::native_commit_ignores_optional_graphics_and_paints_text ... ok
test connection::git::tests::unsupported_remote_starts_no_git_or_status_or_project_connection ... ok
test projection::tests::rejects_wrong_run_incomplete_and_unsafe_rows_before_publishing ... ok
test projection::tests::an_already_classified_frame_still_checks_its_tag_and_complete_transaction ... ok
test projection::tests::metadata_exhaustion_keeps_text_and_later_graphics_recover ... ok
test projection::tests::graphics_plan_uses_active_buffer_and_excludes_history ... ok
test connection::machine::tests::remote_legacy_http_rejects_before_connecting_to_a ... ok
test tab_layout::tests::zoom_uses_the_entire_grid_and_tiny_regions_never_underflow ... ok
test projection::tests::uses_the_active_buffer_and_keeps_the_cursor_in_a_short_viewport ... ok
test projection::tests::selection_rejects_changed_intermediate_row_and_clamps_top_after_resize ... ok
test projection::tests::search_wraps_back_to_a_single_match ... ok
test tty::tests::kitty_probe_is_a_decodable_png ... ok
test tty::tests::mode_queries_ignore_partial_and_unrelated_input ... ok
test tty::tests::aborted_frame_ledger_retains_only_targeted_cleanup ... ok
test tty::tests::capability_evidence_is_bounded_and_exact ... ok
test projection::tests::tab_pane_paints_only_its_assigned_cells_and_clips_a_wide_edge ... ok
test tab_layout::tests::splits_nested_axes_with_the_existing_rounding_and_keeps_one_global_header ... ok
test tty::tests::an_incomplete_cursor_reply_does_not_consume_the_quit_prefix ... ok
test projection::tests::copy_distinguishes_padding_real_space_and_combining_glyphs ... ok
test tty::tests::mouse_replies_keep_unsupported_and_permanent_states_distinct ... ok
test tty::tests::image_candidates_require_explicit_sixel_and_no_multiplexer ... ok
test projection::tests::graphics_browse_horizontal_clip_uses_source_and_destination_columns ... ok
test tty::tests::mouse_lease_restores_exclusive_tracking_and_encoding ... ok
test tty::tests::mouse_permanent_conflict_never_changes_the_terminal ... ok
test tty::tests::mouse_mismatched_verification_rolls_back_and_checks_previous_modes ... ok
test tty::tests::osc_copy_survives_caller_cancellation_before_restore ... ok
test projection::tests::unchanged_graphics_reuses_current_asset_and_bad_png_keeps_only_marker ... ok
test tty::tests::contradictory_mouse_replies_fall_back_or_roll_back ... ok
test view::tab::agent_fork::tests::exiting_retires_the_notice_before_waiting_for_the_clipboard ... ok
test connection::pane_arrangement::tests::http_sends_once_and_preserves_grant ... ok
test tty::tests::resize_reports_inside_a_paste_started_before_capability_are_ignored ... ok
test tty::tests::pane_image_candidates_respect_other_panes_ownership ... ok
test view::tab::file_transfer::tests::confirmation_is_one_fresh_unmodified_key ... ok
test view::tab::file_transfer::tests::editor_add_delete_and_inspect_boundaries ... ok
test view::tab::file_transfer::tests::paste_keeps_complete_ordered_paths_and_quotes ... ok
test view::tab::agent_fork::tests::leaving_before_a_fork_result_is_drawn_preserves_the_receipt ... ok
test view::tab::agent_fork::notice::tests::notice_result_and_reason_precede_the_long_checkout_path ... ok
test view::tab::agent_fork::branch::tests::branch_editing_preserves_unicode_boundaries_and_rejects_invalid_pastes ... ok
test projection::tests::enforces_frame_transaction_and_combined_retention_limits ... ok
test view::tab::agent_fork::worktree::tests::path_on_exit_is_escaped_and_branch_view_does_not_split_a_character ... ok
test view::tab::file_transfer::tests::remote_hold_is_remaining_time_and_never_zero_or_late ... ok
test tty::tests::mouse_interrupted_setting_keeps_restoration_ledger ... ok
test view::tab::file_transfer::tests::target_identity_allows_new_buffer_but_not_new_run_or_socket ... ok
test view::tab::git::tests::diff_scroll_and_control_characters_are_safe ... ok
test view::tab::file_transfer::tests::sent_prefix_alone_gets_ack_or_unknown ... ok
test view::tab::git::tests::distinct_same_path_rows_and_navigation_are_preserved ... ok
test view::tab::git::tests::changing_mode_or_back_invalidates_all_older_reads ... ok
test tty::tests::resize_discards_stale_replies_even_if_grid_returns_and_timeout_is_final ... ok
test projection::tests::tab_cursor_maps_into_the_visible_region_and_respects_hidden_or_clipped_cells ... ok
test view::tab::git::tests::local_project_invalidation_keeps_diff_back_then_close_and_notice ... ok
test view::tab::git::tests::history_pan_and_selection_survive_a_diff_round_trip ... ok
test view::tab::git::tests::switching_diff_never_displays_previous_patch_while_loading ... ok
test view::tab::graph::connection_render_tests::both_link_and_fork_connect_to_the_correct_side_after_nodes_are_drawn ... ok
test view::tab::graph::connection_render_tests::visible_node_text_keeps_child_counts_and_distinguishes_apps ... ok
test view::tab::graph::connection_render_tests::vertically_separated_nodes_keep_both_routes_visible_in_final_cells ... ok
test view::tab::graph::forms::tests::app_only_tabs_remain_targets_but_apps_never_become_endpoint_choices ... ok
test view::tab::graph::forms::tests::conflict_reads_again_and_preserves_draft_without_resending ... ok
test view::tab::graph::forms::tests::add_requires_separate_review_and_freezes_payload ... ok
test view::tab::git::tests::enter_then_escape_in_one_batch_clears_unsent_read ... ok
test view::tab::graph::forms::tests::paste_only_edits_text_and_narrow_output_filters_controls ... ok
test view::tab::git::tests::repository_disappearance_clears_all_cached_content ... ok
test view::tab::git::tests::remote_refresh_keeps_the_same_diff_on_ordinary_failure_and_invalidates_on_owner_loss ... ok
test view::tab::graph::forms::tests::late_update_reply_does_not_fence_current_form_input ... ok
test view::tab::graph::forms::tests::escape_during_add_closes_without_losing_payload_or_late_receipt ... ok
test projection::tests::missing_graphics_clears_previously_drawable_image ... ok
test view::tab::git::tests::remote_git_heading_identifies_the_selected_machine ... ok
test view::tab::graph::forms::tests::text_cursor_edits_unicode_without_executing_pasted_enter ... ok
test view::tab::graph::layout::tests::node_and_background_drags_survive_own_redraw_and_never_click_after_motion ... ok
test view::tab::graph::layout::tests::resize_invalidates_gesture_and_extreme_segments_are_clipped ... ok
test view::tab::graph::tests::ids_names_keyboard_and_narrow_screen_are_visible_without_control_injection ... ok
test view::tab::graph::forms::tests::review_transition_fences_the_tail_of_a_single_batch ... ok
test view::tab::graph::window::tests::mouse_coordinates_are_limited_to_the_window_and_exclude_history ... ok
test view::tab::graph::forms::tests::unknown_never_continues_and_partial_requires_explicit_action ... ok
test view::tab::graph::layout::tests::labels_strip_terminal_and_direction_controls_and_clip_wide_characters ... ok
test view::tab::history::tests::changed_project_cannot_be_restored_by_changing_it_back ... ok
test view::tab::history::tests::child_focus_then_explicit_return_to_original_is_not_overwritten ... ok
test view::tab::history::tests::display_treats_session_fields_as_text ... ok
test view::tab::graph::forms::tests::stale_graph_cannot_confirm_mutation ... ok
test view::tab::history::tests::focus_change_then_return_invalidates_the_original_selection ... ok
test view::tab::graph::window::tests::queued_mouse_requires_a_sent_press_and_current_generation ... ok
test view::tab::history::tests::narrow_view_keeps_selected_title_path_tail_and_utc_time ... ok
test view::tab::history::tests::path_pages_distinguish_equal_tails_and_return_to_tail ... ok
test view::tab::history::tests::selection_is_cleared_after_connection_failure ... ok
test view::tab::inbox::tests::details_extend_collisions_ignore_duplicates_and_obey_width ... ok
test projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe ... ok
test view::tab::inbox::tests::missing_and_future_occurrence_are_unknown ... ok
test view::tab::inbox::tests::moved_or_replaced_row_clears_selection_without_auto_selecting_another ... ok
test view::tab::inbox::tests::strips_terminal_controls_and_bidi_but_keeps_unicode ... ok
test view::tab::inbox::tests::identity_reconciliation_retains_selection_across_reordering ... ok
test view::tab::machine::ownership_tests::remote_git_capability_gates_open_before_input_is_suspended ... ok
test view::tab::machine::ownership_tests::managed_child_requires_exact_new_run_and_layout_before_display ... ok
test view::tab::machine::ownership_tests::workspace_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::ownership_tests::tab_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::tests::cancelled_candidate_keeps_disconnected_origin_reason_and_target ... ok
test view::tab::machine::tests::catalog_failure_keeps_local_and_reconnect_distinguishes_offline_from_changed ... ok
test view::tab::machine::tests::list_follows_cursor_and_filters_control_characters ... ok
test view::tab::machine::ownership_tests::real_viewer_rail_drag_clamps_outside_and_does_not_mix_gestures ... ok
test view::tab::machine::tests::same_target_from_another_realm_is_not_the_same_clipboard_owner ... ok
test view::tab::machine::tests::picker_transport_keeps_live_restorable_and_preserves_disconnected_reason ... ok
test view::tab::machine::tests::unauthorized_while_picking_overrides_live_and_cancel_does_not_restore ... ok
test view::tab::machine::ownership_tests::file_returning_reserves_only_after_restored_frame_ack_and_starts_recheck ... ok
test view::tab::pane_arrangement::tests::ratio_uses_nearest_axis_and_draft ... ok
test view::tab::pane_arrangement::tests::phase_transition_drops_same_read_and_replace_requires_single_y ... ok
test view::tab::pane_arrangement::tests::frame_identifies_source_peer_edge_and_scrolls_to_last_of_64 ... ok
test view::tab::pane_management::tests::close_accepts_only_a_distinct_physical_y_read ... ok
test view::tab::pane_transfer::tests::colliding_ids_show_enlarge_and_block_confirmation_but_allow_cancel ... ok
test view::tab::pane_transfer::tests::confirmation_requires_one_fresh_key_and_rejects_paste ... ok
test view::tab::pane_transfer::tests::five_rows_show_identity_before_long_names_and_cancel_survives_small_size ... ok
test view::tab::pane_transfer::tests::kind_transition_discards_tail_and_collision_ids_extend ... ok
test view::tab::questions::form::tests::empty_optional_text_is_omitted_without_dropping_empty_edit_or_showing_condition ... ok
test view::tab::machine::ownership_tests::real_viewer_cursor_respects_the_shared_body_and_rail ... ok
test view::tab::questions::form::tests::focused_choice_rank_and_table_rows_follow_keyboard ... ok
test view::tab::pane_arrangement::tests::replace_n_cancels_even_when_read_contains_other_keys ... ok
test view::tab::questions::form::tests::form_view_handles_conditions_other_comments_rank_table_and_paste ... ok
test view::tab::questions::form::tests::long_text_cursor_is_visible_after_edit_and_manual_scroll ... ok
test view::tab::questions::form::tests::oversize_paste_does_not_modify_draft_and_sets_error ... ok
test view::tab::questions::tests::question_text_wraps_to_cells_and_only_prints_text ... ok
test view::tab::questions::form::tests::same_read_edits_keep_draft_and_discard_decisions_without_validation ... ok
test view::tab::questions::form::tests::optional_empty_multi_is_omitted_and_blank_other_is_rejected ... ok
test view::tab::questions::form::tests::tiny_terminal_and_resize_preserve_draft_and_focus ... ok
test view::tab::machine::ownership_tests::real_viewer_quarantines_the_whole_browse_boundary_read ... ok
test view::tab::schedule::tests::delete_confirmation_is_bound_to_selected_id ... ok
test view::tab::schedule::tests::delayed_save_and_other_operations_do_not_close_a_new_draft ... ok
test view::tab::schedule::tests::multiline_body_wraps_and_keeps_the_cursor_line_visible ... ok
test view::tab::schedule::tests::multiline_paste_and_escape_are_local_to_edit ... ok
test view::tab::schedule::tests::save_reply_cannot_close_a_draft_changed_while_saving ... ok
test tty::tests::mouse_unanswered_queries_do_not_start_a_lease ... ok
test view::tab::scrollback::tests::owner_distinguishes_realm_socket_scope_run_and_buffer ... ok
test view::tab::tab_management::draft::tests::unicode_editing_rejects_whole_invalid_insert ... ok
test view::tab::tests::frame_queue_allows_another_pane_but_rejects_same_owner_or_pause ... ok
test view::tab::tests::history_admission_rejects_queued_run_events ... ok
test view::tab::tests::graphics_frame_failure_or_signal_never_acknowledges ... ok
test view::tab::tests::ack_waits_for_the_cursor_tail_of_the_same_frame ... ok
test view::tab::tab_management::tests::confirmation_is_explicit_and_labels_cannot_inject_terminal_commands ... ok
test view::tab::machine::ownership_tests::redisplaying_same_tab_keeps_tab_return_but_changing_scope_clears_it ... ok
test view::tab::waiting::tests::same_rank_cannot_select_a_different_live_notice ... ok
test view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key ... ok
test view::tab::machine::ownership_tests::workspace_management_start_quarantines_same_read ... ok
test view::tab::workspace_management::tests::confirmation_shows_impact_and_sanitizes_label ... ok
test view::tab::machine::ownership_tests::remote_unsupported_git_keeps_same_read_keys_for_the_current_pane ... ok
test view::tests::heading_marks_use_the_filtered_visible_width ... ok
test view::tab::machine::ownership_tests::arrangement_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::workspace_management::tests::workspace_return_is_scoped_to_the_child_and_focus_races_fail ... ok
test view::tests::an_expired_projection_is_ready_before_the_timer_driver_ticks ... ok
test view::tab::machine::ownership_tests::unsupported_workspace_management_keeps_same_read_keys ... ok
test view::tab::machine::ownership_tests::transfer_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tests::pre_ack_rejects_queued_and_unexpected_frames_before_following_invalidation ... ok
test view::tests::resize_during_ack_waits_for_the_same_send_once ... ok
test view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys ... ok
test view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input ... ok
test view::tab::machine::ownership_tests::real_viewer_discards_browse_when_the_same_run_changes_buffer ... ok
test view::tab::machine::ownership_tests::real_viewer_preserves_same_read_key_and_mouse_order ... ok
test tty::tests::osc_partial_write_is_unknown_and_terminates_the_string ... ok
test projection::tests::large_wire_with_many_valid_spans_draws_within_metadata_budget ... ok
test tty::tests::osc_zero_byte_write_is_not_sent ... ok
test projection::tests::selection_limit_does_not_allow_a_partial_copy ... ok
test view::tab::machine::ownership_tests::failed_remote_source_cancels_old_stage_and_keeps_normal_input_usable ... ok
test view::tab::tests::graphics_frame_writes_the_tty_tail_before_acknowledging ... ok
test projection::tests::copy_and_search_stop_at_their_independent_budgets ... ok
test tty::tests::restores_the_actual_tty_after_a_blocked_draw ... ok

test result: ok. 342 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.53s


```

## T3 復帰停止修正後の通常配布pair（まだ未合格）

通常build v2/v3は両方exec終了143で中断しrunner完了receiptなし。完了扱いにはしない。disk702GiB空、MemAvailable約12GiB、kernel OOM記録なしで原因未特定。SIGTERM sender記録付きv4は101.276秒で成功しsignal未観測。source1864件703d3d005ca1dcfc4123cdf154b8ffcb0313cc5af4556e011a6b6c064b85583fは監査一致。保存pair v2はHEAD5797b35a、soda d80e3f2a3be1b03feef9dcf2616b79e7075e9ecb9fe84ce4f08ff548e98b15bf（77,376,664B/0755）、sodactl389735afe91c3aede5c7c6f8b0237feb9abaf3d9845ade0476ec5708bef09a96（12,770,936B/0755）。

実PTYは確認画面のBackspace→再検査を通り、2件保存まで進んだ。一方、結果headingがFile input pending(saved2)のまま更新されず23.731秒で期待assertが失敗した。rawTTY SHA59085b0fbb868d06c445ee2c957efb3acb5597ec67216e607cff6f37633b7eec。入力ACK後の描画更新をT2へ戻す。T3正常系/SSHの成功をまだ主張しない。

```text
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/graph-file-transfer-ecex5cn0.tty sha256=59085b0fbb868d06c445ee2c957efb3acb5597ec67216e607cff6f37633b7eec
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 213, in <module>
    main(soda, cli)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 200, in main
    one_entry(soda, root, False)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 138, in one_entry
    transfer(terminal, record, paths, payloads, state, url, cookie, pane, run)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 95, in transfer
    terminal.until(b'Files: 2 saved', after, timeout=20)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'Files: 2 saved'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 215, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v2/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v2/sodactl', '--isolated']' returned non-zero exit status 1.

```

## T3 ACK後の結果表示修正（T2差分）

file入力ACKの成功/既知拒否でrecord_ackした後redrawする。通常inputの既存ACK処理は維持。非echo実PTY・実socketの新規Viewer試験は、後続キー/frameなしで結果headingと未貼付件数を確認する。fmt5.211秒/check5.505秒、TUI343/343成功54.807秒。source1864件 SHA1c6aff72b1f5dfaff127cc95abd078d32f4082c0b4c31bf7ac039ef50efd1f44一致。

結果redrawだけ外した負対照は、新規試験の出力heading assertで実際に失敗（空出力、exit101、48.165秒）。ソースbytes/mode完全復元とmanifest一致。保存済み同一fixed test SHA2c5f7c4fecc1bfa4cef2b4de6abfc96b8718d669b1a371c7e660263dd53ae4c2 /0755によりexact再成功、全343件も再成功。通常pairによる再試験は次に実行するため、まだT3受入はしない。

### t2-t3-fix-tui-v4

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
   --> crates/tui/src/connection/tab.rs:893:19
    |
857 | impl TabConnection {
    | ------------------ method in this implementation
...
893 |     pub(crate) fn observes_questions(&self) -> bool {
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

warning: `sodashitsu-tui` (lib test) generated 12 warnings
    Finished `release` profile [optimized] target(s) in 52.30s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/a5c47deeab1c1069/out/sodashitsu_tui-a5c47deeab1c1069)

running 343 tests
test clipboard::tests::builds_the_wayland_commands_from_fixed_arguments ... ok
test clipboard::tests::chooses_the_supported_mime_in_preference_order ... ok
test clipboard::tests::requires_one_named_seat_from_the_compositor ... ok
test clipboard::tests::selects_the_declared_local_session_and_excludes_ssh_and_wsl ... ok
test connection::clipboard::tests::accepts_only_a_bounded_absolute_image_path_in_the_uploaded_format ... ok
test connection::dropped_file::tests::commit_receipt_loss_and_auth_change_keep_save_uncertain ... ok
test connection::dropped_file::tests::lane_bounds_inflight_chunks_and_cancel ... ok
test connection::dropped_file::tests::body_reports_premature_source_close_and_requires_credit ... ok
test connection::dropped_file::tests::retired_ids_are_consumed_without_reopening_lane_and_offsets_are_exact ... ok
test connection::dropped_file::tests::saved_path_requires_current_managed_directory_and_safe_name ... ok
test connection::git::tests::run_identity_and_unavailable_errors_fail_closed ... ok
test connection::git::tests::scoped_errors_distinguish_confirmed_loss_from_unavailable ... ok
test connection::git::tests::four_public_git_reads_send_scoped_correlated_bodies ... ok
test connection::git::tests::post_rejects_invalid_content_type_and_declared_oversize ... ok
test connection::git::tests::scoped_status_checks_run_and_pane_identity ... ok
test connection::git::tests::scoped_git_routes_pin_physical_connection_and_keep_body ... ok
test connection::git::tests::envelopes_and_payloads_are_correlated_and_bounded ... ok
test connection::git::tests::scoped_post_preserves_error_codes_and_bounds_streamed_body ... ok
test connection::git::tests::status_404_is_not_a_stopped_pane_and_cancel_drops_the_socket ... ok
test connection::machine::tests::catalog_rejects_duplicate_rows_and_noncanonical_ids ... ok
test connection::machine::tests::only_enabled_online_rows_produce_expected_physical_binding ... ok
test connection::machine::tests::owned_http_body_limit_and_cancel_drop_the_unix_stream ... ok
test connection::machine::tests::scope_rejects_each_changed_identity_and_invalid_capabilities ... ok
test connection::pane_arrangement::tests::begin_checks_owner_and_stopped_selection_with_other_live_run ... ok
test connection::pane_arrangement::tests::prepare_checks_runs_no_change_and_replace_hidden_live ... ok
test connection::pane_arrangement::tests::rejects_wrong_status_operation_and_unsorted_runs ... ok
test connection::pane_management::tests::before_requires_the_original_layout_selection_and_runs ... ok
test connection::pane_management::tests::strict_status_shape_operation_and_timeout_classification ... ok
test connection::pane_transfer::tests::begun_rejects_duplicate_workspaces_and_long_labels ... ok
test connection::pane_transfer::tests::malformed_and_wrong_operation_are_unknown ... ok
test connection::pane_arrangement::tests::http_accepts_large_valid_reply_and_rejects_above_128k ... ok
test connection::schedules::tests::only_a_valid_current_error_is_an_explicit_rejection ... ok
test connection::pane_transfer::tests::prepared_binds_owner_destination_reserved_and_selected_run ... ok
test connection::schedules::tests::revisions_reject_stale_snapshots_but_new_connections_start_fresh ... ok
test connection::tab::graph::tests::late_older_attempt_or_phase_cannot_replace_confirmed_receipt ... ok
test connection::tab::inbox::sort_tests::occurred_time_descending_then_uuid_and_unknown_last ... ok
test connection::tab::inbox::tests::closing_pending_then_reopening_ignores_both_old_replies_and_old_events ... ok
test connection::tab::inbox::tests::unsubscribe_ack_requires_exact_matching_watch_and_a_success_result ... ok
test connection::tab::questions::tests::current_id_and_origin_are_required_and_response_is_sent_once ... ok
test connection::tab::inbox::tests::malformed_initial_and_active_events_are_not_empty_success ... ok
test connection::tab::questions::tests::replies_with_presentation_and_repeated_list_ids_are_rejected ... ok
test connection::tab::tests::an_exact_terminal_is_located_in_its_workspace_even_when_not_active ... ok
test connection::tab::tests::input_and_control_replies_do_not_consume_one_another ... ok
test connection::tab::graph::tests::watch_coalesces_and_discards_a_read_older_than_the_notification ... ok
test connection::tab::graph::tests::timed_out_form_request_still_drains_its_late_reply ... ok
test connection::tab::tests::pane_candidate_does_not_replace_original_run_proof ... ok
test connection::pane_management::tests::real_pane_http_preserves_grant_and_nullable_and_bounds_response ... ok
test connection::tab::tests::label_metadata_does_not_change_selection_proof ... ok
test connection::tab::tests::restore_empty_and_changed_run_require_explicit_selection ... ok
test connection::tab::questions::tests::invalid_input_retains_current_question_and_unknown_outcome_clears_it ... ok
test connection::tab::tests::one_packet_header_borrows_event_and_identity_without_choosing_a_frame_target_early ... ok
test connection::tab::waiting::decisions::tests::an_explicit_failure_waits_for_a_read_and_a_replacement_can_stay_blocked ... ok
test connection::tab::waiting::tests::labels_cover_all_workspaces_and_track_membership_changes ... ok
test connection::tab::questions::tests::changes_during_a_read_refresh_the_list_before_presenting ... ok
test connection::tab::tests::tab_selection_uses_the_current_workspaces_order_and_wraps ... ok
test connection::tab::waiting::tests::waiting_subscribes_once_and_ignores_another_watch_and_older_snapshots ... ok
test connection::tab_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test clipboard::tests::reaps_a_real_helper_before_returning_from_cancel ... ok
test connection::tab::tests::input_requires_the_acknowledged_target_and_run ... ok
test connection::tests::endpoint_accepts_only_a_numeric_loopback_origin_with_a_port ... ok
test connection::tests::input_reply_requires_the_exact_request_and_accepted_bytes ... ok
test connection::tab::tests::workspace_choices_use_the_rendered_order_and_keep_the_shown_identity ... ok
test connection::tab::waiting::decisions::tests::receipt_and_publication_must_both_arrive_in_either_order ... ok
test connection::tab::tests::retired_file_reply_does_not_steal_input_or_frames_on_real_socket ... ok
test connection::tests::response_requires_the_current_request_and_does_not_print_peer_messages ... ok
test connection::workspace_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::tab::waiting::decisions::tests::an_early_snapshot_after_timeout_cannot_release_the_write ... ok
test connection::tab::tests::arrangement_candidate_can_verify_before_paint_without_replacing_expected_run ... ok
test connection::tab_management::tests::response_requires_status_and_operation_to_match ... ok
test connection::tab::tests::unrelated_tabs_do_not_rebind_the_selected_geometry ... ok
test graphics::tests::charges_are_shared_and_released_with_last_owner ... ok
test connection::workspace_management::tests::strict_context_and_result_classification ... ok
test graphics::tests::kitty_chunks_are_bounded_and_place_below_text ... ok
test graphics::tests::ancillary_and_indexed_transparency_are_decoded_without_metadata ... ok
test file_source::tests::invalid_start_does_not_occupy_source_slot ... ok
test input::tests::a_split_paste_opener_or_utf8_key_is_unfinished_input ... ok
test input::scrollback::tests::encodes_only_supported_tracking_and_coordinate_ranges ... ok
test input::scrollback::tests::sgr_is_bounded_and_retains_epoch ... ok
test input::tests::a_local_prefix_has_a_deadline_even_without_another_key ... ok
test input::tests::all_lowercase_bracket_text_survives_a_stale_escape_probe ... ok
test input::tests::an_incomplete_csi_from_before_activation_keeps_later_plain_text ... ok
test input::tests::an_ambiguous_escape_probe_does_not_consume_new_bracket_text ... ok
test input::tests::an_oversized_unconfirmed_string_releases_the_ordinary_bytes ... ok
test input::tests::an_unconfirmed_control_probe_releases_new_typing_and_keeps_local_quit ... ok
test graphics::tests::png_decode_rejects_trailing_bytes_and_preserves_alpha ... ok
test file_source::tests::source_recheck_rejects_change_and_non_regular ... ok
test file_source::tests::source_pins_inode_and_checks_empty_and_last_block ... ok
test input::tests::another_typing_fragment_cannot_extend_the_ambiguous_control_deadline ... ok
test file_source::tests::framed_protocol_handles_short_reads_and_limits ... ok
test input::tests::committed_text_control_keys_and_utf8_survive_split_reads ... ok
test input::tests::cycles_only_for_active_prefix_keys_and_discards_a_started_old_paste ... ok
test input::tests::delayed_paste_keeps_the_original_eligibility_and_its_body_boundary ... ok
test graphics::tests::sixel_respects_pixel_bounds_and_transparency ... ok
test input::tests::extended_characters_drop_invalid_formats_and_do_not_copy_response_bytes ... ok
test input::tests::extended_characters_started_before_activation_are_discarded_as_units ... ok
test graphics::tests::sixel_work_limit_applies_across_images ... ok
test input::tests::extended_characters_use_ordinary_terminal_bytes_at_every_split ... ok
test input::tests::extended_local_chords_use_the_original_modifiers_and_input_boundary ... ok
test input::tests::each_partial_paste_start_remains_blocked_at_activation_even_after_timeout ... ok
test input::tests::fragmented_terminal_string_replies_are_consumed_through_the_terminator ... ok
test input::tests::graph_window_extended_commands_are_not_folded_into_terminal_keys ... ok
test input::tests::incomplete_keys_and_paste_from_before_the_first_paint_are_not_replayed ... ok
test input::tests::malformed_paste_has_no_transferable_body ... ok
test input::tests::only_live_unwrapped_control_v_is_a_clipboard_request ... ok
test input::tests::encoding_uses_the_committed_pane_modes_and_a_single_paste_request ... ok
test input::tests::ordinary_cursor_and_status_reports_are_not_keys ... ok
test connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit ... ok
test input::tests::overlong_terminal_replies_discard_their_tails_without_buffering ... ok
test input::tests::even_the_two_byte_csi_introducer_can_hold_a_late_reply ... ok
test input::tests::delayed_reports_never_turn_into_pane_keys ... ok
test input::tests::oversized_paste_discards_the_entire_body_and_recovers_once ... ok
test input::tests::paste_is_literal_even_across_a_split_end_marker ... ok
test input::tests::real_string_reports_can_still_complete_after_activation_in_separate_reads ... ok
test input::tests::tab_management_overlay_escape_and_paste_remain_distinct ... ok
test input::tests::split_malformed_extended_input_is_discarded_before_the_next_key ... ok
test input::tests::string_reports_keep_every_split_across_activation ... ok
test input::tests::timing_out_an_activation_probe_preserves_a_split_utf8_character ... ok
test input::tests::waits_for_escape_and_sequences_then_routes_only_keys ... ok
test interactive::tests::a_painted_stopped_tab_enables_only_local_navigation ... ok
test input::tests::stale_escape_leaves_unrecognized_string_introducers_as_typing ... ok
test interactive::tests::file_chord_preserves_prior_read_and_reservation_orders_later_input ... ok
test interactive::tests::fills_the_byte_limit_without_truncating_or_merging_pastes ... ok
test input::tests::split_sgr_uses_the_epoch_at_its_first_escape ... ok
test interactive::tests::an_unfinished_outer_paste_is_not_an_idle_input ... ok
test interactive::tests::arrangement_chord_and_replace_confirmation_require_distinct_reads ... ok
test interactive::tests::git_overlay_quarantines_paste_mouse_and_preexisting_input ... ok
test interactive::tests::graph_extended_entry_and_tag_keys_preserve_modifiers ... ok
test interactive::tests::batch_keeps_first_boundary_candidates_in_order ... ok
test interactive::tests::batch_preserves_key_mouse_and_release_order_and_old_mouse_bytes ... ok
test interactive::tests::cancelling_reserved_file_preserves_only_queued_normal_input ... ok
test interactive::tests::graph_extended_printable_keys_are_local_form_input ... ok
test interactive::tests::clipboard_reserves_its_position_and_releases_unused_capacity ... ok
test interactive::tests::fixed_pane_chord_notifies_and_preserves_same_read_input ... ok
test interactive::tests::graph_overlay_quarantines_existing_input_and_routes_paste_locally ... ok
test interactive::tests::focus_direction_requires_a_running_workspace_view_and_unmodified_keys ... ok
test interactive::tests::graph_window_keeps_split_paste_and_close_in_the_window_batch ... ok
test interactive::tests::fork_modal_consumes_only_a_fresh_confirm_or_cancel_and_never_pastes ... ok
test interactive::tests::history_overlay_routes_keys_and_never_pastes_into_pane ... ok
test interactive::tests::file_ack_and_rejection_release_reservation_unknown_discards_old_queue ... ok
test connection::schedules::tests::timestamps_preserve_original_and_resolve_offsets_and_dst ... ok
test interactive::tests::ownership_switch_clears_opening_gate_and_new_input_works ... ok
test interactive::tests::pane_chord_and_confirmation_batches_are_distinct ... ok
test interactive::tests::machine_open_discards_the_whole_read_and_partial_paste ... ok
test interactive::tests::question_form_batches_keys_and_pastes_and_drops_pre_paint_bytes ... ok
test interactive::tests::question_form_stale_escape_and_split_extended_key_stay_stale ... ok
test interactive::tests::machine_picker_and_disconnected_keep_cancel_open_and_quit_local ... ok
test interactive::tests::machine_reopen_rejects_backlog_and_keeps_fresh_disconnected_controls ... ok
test interactive::tests::queues_at_most_one_active_request_and_bounds_pending_jobs ... ok
test interactive::tests::question_keys_use_the_painted_overlay_and_reject_modified_enter ... ok
test interactive::tests::machine_reopen_requires_both_chord_bytes_to_be_eligible ... ok
test interactive::tests::mouse_budget_counts_in_flight_and_only_coalesces_adjacent_matching_moves ... ok
test interactive::tests::only_a_painted_workspace_tab_accepts_the_zoom_chord ... ok
test interactive::tests::only_enabled_ready_input_routes_unmodified_tab_navigation_keys ... ok
test interactive::tests::opening_gate_discards_keys_but_keeps_quit_and_cancel ... ok
test interactive::tests::schedule_overlay_keeps_keys_and_multiline_paste_out_of_pane ... ok
test interactive::tests::selection_pause_preserves_working_capacity_and_discards_queued_input ... ok
test interactive::tests::question_form_extended_text_and_edit_keys_are_delivered_without_alt_or_meta ... ok
test interactive::tests::splits_require_a_painted_workspace_tab_and_unmodified_direction_keys ... ok
test interactive::tests::tab_management_chords_reach_fixed_and_stopped_tabs ... ok
test interactive::tests::question_form_redraw_preserves_edits_and_marks_old_decisions ... ok
test interactive::tests::machine_open_quarantines_partial_paste_and_utf8_across_reads ... ok
test connection::tab::graph::tests::obsolete_large_read_results_are_evicted_before_mutation_results ... ok
test interactive::tests::waiting_list_uses_the_existing_hotkey_and_a_separate_input_boundary ... ok
test interactive::tests::tab_management_overlays_consume_keys_pastes_and_cancel ... ok
test interactive::tests::question_form_long_utf8_paste_across_reads_is_bounded ... ok
test interactive::tests::workspace_picker_consumes_only_local_keys_after_it_is_displayed ... ok
test interactive::tests::worktree_branch_editor_preserves_key_order_and_consumes_bracketed_paste ... ok
test navigation::tests::directional_neighbours_use_the_closest_matching_split_and_first_running_leaf ... ok
test navigation::tests::uses_the_split_order_and_skips_apps_in_the_current_tab ... ok
test projection::tests::browse_geometry_uses_same_rows_for_hits_and_graphics ... ok
test projection::tests::an_already_classified_frame_still_checks_its_tag_and_complete_transaction ... ok
test projection::tests::compact_row_keys_preserve_the_exact_spelling_and_support_other_text_keys ... ok
test projection::tests::decodes_the_event_independently_of_order_without_relaxing_the_object_format ... ok
test projection::tests::copy_distinguishes_padding_real_space_and_combining_glyphs ... ok
test projection::tests::commits_current_producer_rows_and_reuses_only_referenced_delta_rows ... ok
test projection::tests::native_commit_ignores_optional_graphics_and_paints_text ... ok
test projection::tests::native_trailing_tab_is_trimmed_for_copy_search_and_line_end ... ok
test projection::tests::current_row_metadata_is_required_and_consistent ... ok
test projection::tests::graphics_plan_requires_complete_visible_cells_and_preserves_wide_text ... ok
test projection::tests::search_repeats_in_both_directions_and_wraps ... ok
test projection::tests::search_wraps_back_to_a_single_match ... ok
test projection::tests::invalid_or_missing_graphics_does_not_discard_text_commit ... ok
test projection::tests::invalid_reused_width_and_repeated_keys_leave_the_previous_snapshot_available ... ok
test projection::tests::metadata_exhaustion_keeps_text_and_later_graphics_recover ... ok
test projection::tests::rejects_wrong_run_incomplete_and_unsafe_rows_before_publishing ... ok
test projection::tests::tab_pane_paints_only_its_assigned_cells_and_clips_a_wide_edge ... ok
test projection::tests::tab_cursor_maps_into_the_visible_region_and_respects_hidden_or_clipped_cells ... ok
test projection::tests::preserves_combining_marks_on_a_producer_tab_and_rejects_extra_base_glyphs ... ok
test projection::tests::missing_graphics_clears_previously_drawable_image ... ok
test tab_layout::tests::splits_nested_axes_with_the_existing_rounding_and_keeps_one_global_header ... ok
test projection::tests::uses_the_active_buffer_and_keeps_the_cursor_in_a_short_viewport ... ok
test projection::tests::graphics_plan_uses_active_buffer_and_excludes_history ... ok
test tty::tests::an_incomplete_cursor_reply_does_not_consume_the_quit_prefix ... ok
test tty::tests::capability_evidence_is_bounded_and_exact ... ok
test projection::tests::graphics_browse_horizontal_clip_uses_source_and_destination_columns ... ok
test tty::tests::image_candidates_require_explicit_sixel_and_no_multiplexer ... ok
test tty::tests::mode_queries_ignore_partial_and_unrelated_input ... ok
test tty::tests::kitty_probe_is_a_decodable_png ... ok
test projection::tests::selection_rejects_changed_intermediate_row_and_clamps_top_after_resize ... ok
test tab_layout::tests::zoom_uses_the_entire_grid_and_tiny_regions_never_underflow ... ok
test projection::tests::unchanged_graphics_reuses_current_asset_and_bad_png_keeps_only_marker ... ok
test tty::tests::mouse_replies_keep_unsupported_and_permanent_states_distinct ... ok
test tty::tests::aborted_frame_ledger_retains_only_targeted_cleanup ... ok
test tty::tests::mouse_permanent_conflict_never_changes_the_terminal ... ok
test tty::tests::mouse_mismatched_verification_rolls_back_and_checks_previous_modes ... ok
test tty::tests::mouse_lease_restores_exclusive_tracking_and_encoding ... ok
test view::tab::agent_fork::branch::tests::branch_editing_preserves_unicode_boundaries_and_rejects_invalid_pastes ... ok
test tty::tests::contradictory_mouse_replies_fall_back_or_roll_back ... ok
test view::tab::agent_fork::notice::tests::notice_result_and_reason_precede_the_long_checkout_path ... ok
test view::tab::agent_fork::tests::exiting_retires_the_notice_before_waiting_for_the_clipboard ... ok
test view::tab::agent_fork::worktree::tests::path_on_exit_is_escaped_and_branch_view_does_not_split_a_character ... ok
test view::tab::file_transfer::tests::confirmation_is_one_fresh_unmodified_key ... ok
test view::tab::file_transfer::tests::editor_add_delete_and_inspect_boundaries ... ok
test view::tab::agent_fork::tests::leaving_before_a_fork_result_is_drawn_preserves_the_receipt ... ok
test projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe ... ok
test view::tab::file_transfer::tests::paste_keeps_complete_ordered_paths_and_quotes ... ok
test view::tab::file_transfer::tests::remote_hold_is_remaining_time_and_never_zero_or_late ... ok
test view::tab::file_transfer::tests::sent_prefix_alone_gets_ack_or_unknown ... ok
test view::tab::file_transfer::tests::target_identity_allows_new_buffer_but_not_new_run_or_socket ... ok
test view::tab::git::tests::changing_mode_or_back_invalidates_all_older_reads ... ok
test view::tab::git::tests::distinct_same_path_rows_and_navigation_are_preserved ... ok
test view::tab::git::tests::enter_then_escape_in_one_batch_clears_unsent_read ... ok
test view::tab::git::tests::history_pan_and_selection_survive_a_diff_round_trip ... ok
test view::tab::git::tests::remote_git_heading_identifies_the_selected_machine ... ok
test view::tab::git::tests::diff_scroll_and_control_characters_are_safe ... ok
test view::tab::git::tests::remote_refresh_keeps_the_same_diff_on_ordinary_failure_and_invalidates_on_owner_loss ... ok
test view::tab::git::tests::repository_disappearance_clears_all_cached_content ... ok
test view::tab::git::tests::local_project_invalidation_keeps_diff_back_then_close_and_notice ... ok
test projection::tests::scrollback_selection_copy_wrap_unicode_search_and_stale_keys ... ok
test view::tab::graph::connection_render_tests::both_link_and_fork_connect_to_the_correct_side_after_nodes_are_drawn ... ok
test view::tab::graph::connection_render_tests::visible_node_text_keeps_child_counts_and_distinguishes_apps ... ok
test view::tab::graph::connection_render_tests::vertically_separated_nodes_keep_both_routes_visible_in_final_cells ... ok
test view::tab::git::tests::switching_diff_never_displays_previous_patch_while_loading ... ok
test view::tab::graph::forms::tests::add_requires_separate_review_and_freezes_payload ... ok
test view::tab::graph::forms::tests::conflict_reads_again_and_preserves_draft_without_resending ... ok
test file_source::tests::host_poll_reply_retains_partial_header_and_body_across_cancellation ... ok
test view::tab::graph::forms::tests::escape_during_add_closes_without_losing_payload_or_late_receipt ... ok
test view::tab::graph::forms::tests::late_update_reply_does_not_fence_current_form_input ... ok
test view::tab::graph::forms::tests::app_only_tabs_remain_targets_but_apps_never_become_endpoint_choices ... ok
test view::tab::graph::forms::tests::paste_only_edits_text_and_narrow_output_filters_controls ... ok
test view::tab::graph::forms::tests::review_transition_fences_the_tail_of_a_single_batch ... ok
test view::tab::graph::forms::tests::unknown_never_continues_and_partial_requires_explicit_action ... ok
test view::tab::graph::layout::tests::labels_strip_terminal_and_direction_controls_and_clip_wide_characters ... ok
test view::tab::graph::forms::tests::text_cursor_edits_unicode_without_executing_pasted_enter ... ok
test view::tab::graph::window::tests::mouse_coordinates_are_limited_to_the_window_and_exclude_history ... ok
test view::tab::graph::tests::ids_names_keyboard_and_narrow_screen_are_visible_without_control_injection ... ok
test view::tab::graph::forms::tests::stale_graph_cannot_confirm_mutation ... ok
test view::tab::graph::window::tests::queued_mouse_requires_a_sent_press_and_current_generation ... ok
test view::tab::history::tests::changed_project_cannot_be_restored_by_changing_it_back ... ok
test view::tab::graph::layout::tests::node_and_background_drags_survive_own_redraw_and_never_click_after_motion ... ok
test view::tab::history::tests::child_focus_then_explicit_return_to_original_is_not_overwritten ... ok
test view::tab::history::tests::display_treats_session_fields_as_text ... ok
test view::tab::history::tests::focus_change_then_return_invalidates_the_original_selection ... ok
test view::tab::history::tests::selection_is_cleared_after_connection_failure ... ok
test view::tab::graph::layout::tests::resize_invalidates_gesture_and_extreme_segments_are_clipped ... ok
test view::tab::inbox::tests::details_extend_collisions_ignore_duplicates_and_obey_width ... ok
test view::tab::history::tests::narrow_view_keeps_selected_title_path_tail_and_utc_time ... ok
test view::tab::inbox::tests::identity_reconciliation_retains_selection_across_reordering ... ok
test view::tab::history::tests::path_pages_distinguish_equal_tails_and_return_to_tail ... ok
test view::tab::inbox::tests::missing_and_future_occurrence_are_unknown ... ok
test view::tab::inbox::tests::moved_or_replaced_row_clears_selection_without_auto_selecting_another ... ok
test view::tab::inbox::tests::strips_terminal_controls_and_bidi_but_keeps_unicode ... ok
test projection::tests::enforces_frame_transaction_and_combined_retention_limits ... ok
test connection::machine::tests::remote_legacy_http_rejects_before_connecting_to_a ... ok
test connection::git::tests::unsupported_remote_starts_no_git_or_status_or_project_connection ... ok
test tty::tests::pane_image_candidates_respect_other_panes_ownership ... ok
test tty::tests::resize_reports_inside_a_paste_started_before_capability_are_ignored ... ok
test view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key ... ok
test projection::tests::large_wire_with_many_valid_spans_draws_within_metadata_budget ... ok
test view::tab::machine::ownership_tests::remote_git_capability_gates_open_before_input_is_suspended ... ok
test tty::tests::osc_copy_survives_caller_cancellation_before_restore ... ok
test tty::tests::resize_discards_stale_replies_even_if_grid_returns_and_timeout_is_final ... ok
test view::tab::machine::ownership_tests::managed_child_requires_exact_new_run_and_layout_before_display ... ok
test view::tab::machine::ownership_tests::remote_unsupported_git_keeps_same_read_keys_for_the_current_pane ... ok
test view::tab::machine::ownership_tests::file_returning_reserves_only_after_restored_frame_ack_and_starts_recheck ... ok
test view::tab::machine::ownership_tests::redisplaying_same_tab_keeps_tab_return_but_changing_scope_clears_it ... ok
test projection::tests::selection_limit_does_not_allow_a_partial_copy ... ok
test view::tab::machine::tests::cancelled_candidate_keeps_disconnected_origin_reason_and_target ... ok
test view::tab::machine::ownership_tests::tab_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::ownership_tests::workspace_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::ownership_tests::arrangement_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::tests::catalog_failure_keeps_local_and_reconnect_distinguishes_offline_from_changed ... ok
test view::tab::machine::ownership_tests::workspace_management_start_quarantines_same_read ... ok
test view::tab::machine::ownership_tests::real_viewer_quarantines_the_whole_browse_boundary_read ... ok
test view::tab::machine::tests::list_follows_cursor_and_filters_control_characters ... ok
test view::tab::machine::tests::picker_transport_keeps_live_restorable_and_preserves_disconnected_reason ... ok
test view::tab::machine::tests::same_target_from_another_realm_is_not_the_same_clipboard_owner ... ok
test view::tab::machine::ownership_tests::transfer_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::tests::unauthorized_while_picking_overrides_live_and_cancel_does_not_restore ... ok
test view::tab::pane_arrangement::tests::frame_identifies_source_peer_edge_and_scrolls_to_last_of_64 ... ok
test view::tab::pane_arrangement::tests::phase_transition_drops_same_read_and_replace_requires_single_y ... ok
test view::tab::pane_arrangement::tests::replace_n_cancels_even_when_read_contains_other_keys ... ok
test view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys ... ok
test view::tab::pane_management::tests::close_accepts_only_a_distinct_physical_y_read ... ok
test view::tab::pane_transfer::tests::colliding_ids_show_enlarge_and_block_confirmation_but_allow_cancel ... ok
test view::tab::pane_arrangement::tests::ratio_uses_nearest_axis_and_draft ... ok
test view::tab::pane_transfer::tests::confirmation_requires_one_fresh_key_and_rejects_paste ... ok
test view::tab::pane_transfer::tests::five_rows_show_identity_before_long_names_and_cancel_survives_small_size ... ok
test view::tab::pane_transfer::tests::kind_transition_discards_tail_and_collision_ids_extend ... ok
test view::tab::questions::form::tests::focused_choice_rank_and_table_rows_follow_keyboard ... ok
test view::tab::questions::form::tests::long_text_cursor_is_visible_after_edit_and_manual_scroll ... ok
test view::tab::questions::form::tests::form_view_handles_conditions_other_comments_rank_table_and_paste ... ok
test view::tab::questions::form::tests::same_read_edits_keep_draft_and_discard_decisions_without_validation ... ok
test view::tab::questions::form::tests::empty_optional_text_is_omitted_without_dropping_empty_edit_or_showing_condition ... ok
test view::tab::questions::form::tests::optional_empty_multi_is_omitted_and_blank_other_is_rejected ... ok
test view::tab::machine::ownership_tests::unsupported_workspace_management_keeps_same_read_keys ... ok
test view::tab::machine::ownership_tests::real_viewer_cursor_respects_the_shared_body_and_rail ... ok
test view::tab::questions::form::tests::oversize_paste_does_not_modify_draft_and_sets_error ... ok
test view::tab::questions::form::tests::tiny_terminal_and_resize_preserve_draft_and_focus ... ok
test view::tab::machine::ownership_tests::real_viewer_rail_drag_clamps_outside_and_does_not_mix_gestures ... ok
test view::tab::schedule::tests::delayed_save_and_other_operations_do_not_close_a_new_draft ... ok
test view::tab::schedule::tests::multiline_paste_and_escape_are_local_to_edit ... ok
test view::tab::schedule::tests::save_reply_cannot_close_a_draft_changed_while_saving ... ok
test view::tab::scrollback::tests::owner_distinguishes_realm_socket_scope_run_and_buffer ... ok
test view::tab::tab_management::draft::tests::unicode_editing_rejects_whole_invalid_insert ... ok
test view::tab::schedule::tests::delete_confirmation_is_bound_to_selected_id ... ok
test view::tab::tab_management::tests::confirmation_is_explicit_and_labels_cannot_inject_terminal_commands ... ok
test view::tab::questions::tests::question_text_wraps_to_cells_and_only_prints_text ... ok
test view::tab::tests::ack_waits_for_the_cursor_tail_of_the_same_frame ... ok
test view::tab::waiting::tests::same_rank_cannot_select_a_different_live_notice ... ok
test view::tab::tests::graphics_frame_failure_or_signal_never_acknowledges ... ok
test view::tab::workspace_management::tests::confirmation_shows_impact_and_sanitizes_label ... ok
test view::tab::schedule::tests::multiline_body_wraps_and_keeps_the_cursor_line_visible ... ok
test view::tab::workspace_management::tests::workspace_return_is_scoped_to_the_child_and_focus_races_fail ... ok
test view::tab::tests::history_admission_rejects_queued_run_events ... ok
test view::tab::tests::frame_queue_allows_another_pane_but_rejects_same_owner_or_pause ... ok
test view::tests::pre_ack_rejects_queued_and_unexpected_frames_before_following_invalidation ... ok
test view::tests::heading_marks_use_the_filtered_visible_width ... ok
test view::tests::resize_during_ack_waits_for_the_same_send_once ... ok
test view::tests::an_expired_projection_is_ready_before_the_timer_driver_ticks ... ok
test connection::pane_arrangement::tests::http_sends_once_and_preserves_grant ... ok
test tty::tests::mouse_interrupted_setting_keeps_restoration_ledger ... ok
test view::tab::machine::ownership_tests::real_viewer_discards_browse_when_the_same_run_changes_buffer ... ok
test view::tab::machine::ownership_tests::real_viewer_preserves_same_read_key_and_mouse_order ... ok
test view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output ... ok
test view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input ... ok
test view::tab::machine::ownership_tests::failed_remote_source_cancels_old_stage_and_keeps_normal_input_usable ... ok
test projection::tests::copy_and_search_stop_at_their_independent_budgets ... ok
test tty::tests::mouse_unanswered_queries_do_not_start_a_lease ... ok
test view::tab::tests::graphics_frame_writes_the_tty_tail_before_acknowledging ... ok
test tty::tests::osc_zero_byte_write_is_not_sent ... ok
test tty::tests::osc_partial_write_is_unknown_and_terminates_the_string ... ok
test tty::tests::restores_the_actual_tty_after_a_blocked_draw ... ok

test result: ok. 343 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.46s


```

### t2-t3-negative-result-redraw-v4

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
   --> crates/tui/src/connection/tab.rs:893:19
    |
857 | impl TabConnection {
    | ------------------ method in this implementation
...
893 |     pub(crate) fn observes_questions(&self) -> bool {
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

warning: `sodashitsu-tui` (lib test) generated 12 warnings
    Finished `release` profile [optimized] target(s) in 48.07s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/a5c47deeab1c1069/out/sodashitsu_tui-a5c47deeab1c1069)

running 1 test

thread 'view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output' (2583971) panicked at crates/tui/src/view/tab/machine/ownership_tests.rs:2400:9:
""
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output ... FAILED

failures:

failures:
    view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 342 filtered out; finished in 0.05s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`

```

### t2-t3-fixed-same-exact-v4

```text

running 1 test
test view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 342 filtered out; finished in 0.09s


```

### t2-t3-fixed-same-all-v4

```text

running 343 tests
test clipboard::tests::builds_the_wayland_commands_from_fixed_arguments ... ok
test clipboard::tests::chooses_the_supported_mime_in_preference_order ... ok
test clipboard::tests::requires_one_named_seat_from_the_compositor ... ok
test clipboard::tests::selects_the_declared_local_session_and_excludes_ssh_and_wsl ... ok
test connection::clipboard::tests::accepts_only_a_bounded_absolute_image_path_in_the_uploaded_format ... ok
test connection::dropped_file::tests::body_reports_premature_source_close_and_requires_credit ... ok
test connection::dropped_file::tests::lane_bounds_inflight_chunks_and_cancel ... ok
test connection::dropped_file::tests::commit_receipt_loss_and_auth_change_keep_save_uncertain ... ok
test connection::dropped_file::tests::retired_ids_are_consumed_without_reopening_lane_and_offsets_are_exact ... ok
test connection::dropped_file::tests::saved_path_requires_current_managed_directory_and_safe_name ... ok
test connection::git::tests::run_identity_and_unavailable_errors_fail_closed ... ok
test connection::git::tests::scoped_errors_distinguish_confirmed_loss_from_unavailable ... ok
test connection::git::tests::post_rejects_invalid_content_type_and_declared_oversize ... ok
test connection::git::tests::scoped_status_checks_run_and_pane_identity ... ok
test connection::git::tests::four_public_git_reads_send_scoped_correlated_bodies ... ok
test connection::machine::tests::catalog_rejects_duplicate_rows_and_noncanonical_ids ... ok
test connection::git::tests::status_404_is_not_a_stopped_pane_and_cancel_drops_the_socket ... ok
test connection::git::tests::scoped_git_routes_pin_physical_connection_and_keep_body ... ok
test connection::git::tests::scoped_post_preserves_error_codes_and_bounds_streamed_body ... ok
test connection::git::tests::envelopes_and_payloads_are_correlated_and_bounded ... ok
test connection::machine::tests::only_enabled_online_rows_produce_expected_physical_binding ... ok
test connection::machine::tests::owned_http_body_limit_and_cancel_drop_the_unix_stream ... ok
test connection::machine::tests::scope_rejects_each_changed_identity_and_invalid_capabilities ... ok
test connection::pane_arrangement::tests::begin_checks_owner_and_stopped_selection_with_other_live_run ... ok
test connection::pane_arrangement::tests::prepare_checks_runs_no_change_and_replace_hidden_live ... ok
test connection::pane_management::tests::before_requires_the_original_layout_selection_and_runs ... ok
test connection::pane_arrangement::tests::rejects_wrong_status_operation_and_unsorted_runs ... ok
test connection::pane_management::tests::strict_status_shape_operation_and_timeout_classification ... ok
test connection::pane_transfer::tests::begun_rejects_duplicate_workspaces_and_long_labels ... ok
test connection::pane_transfer::tests::malformed_and_wrong_operation_are_unknown ... ok
test connection::tab::graph::tests::timed_out_form_request_still_drains_its_late_reply ... ok
test connection::tab::inbox::tests::closing_pending_then_reopening_ignores_both_old_replies_and_old_events ... ok
test connection::tab::inbox::tests::unsubscribe_ack_requires_exact_matching_watch_and_a_success_result ... ok
test connection::schedules::tests::revisions_reject_stale_snapshots_but_new_connections_start_fresh ... ok
test connection::tab::questions::tests::current_id_and_origin_are_required_and_response_is_sent_once ... ok
test connection::tab::questions::tests::invalid_input_retains_current_question_and_unknown_outcome_clears_it ... ok
test connection::tab::tests::an_exact_terminal_is_located_in_its_workspace_even_when_not_active ... ok
test connection::pane_arrangement::tests::http_accepts_large_valid_reply_and_rejects_above_128k ... ok
test connection::pane_transfer::tests::prepared_binds_owner_destination_reserved_and_selected_run ... ok
test connection::tab::graph::tests::watch_coalesces_and_discards_a_read_older_than_the_notification ... ok
test connection::tab::inbox::sort_tests::occurred_time_descending_then_uuid_and_unknown_last ... ok
test connection::tab::graph::tests::late_older_attempt_or_phase_cannot_replace_confirmed_receipt ... ok
test clipboard::tests::reaps_a_real_helper_before_returning_from_cancel ... ok
test connection::tab::tests::label_metadata_does_not_change_selection_proof ... ok
test connection::tab::questions::tests::replies_with_presentation_and_repeated_list_ids_are_rejected ... ok
test connection::tab::tests::unrelated_tabs_do_not_rebind_the_selected_geometry ... ok
test connection::tab::tests::workspace_choices_use_the_rendered_order_and_keep_the_shown_identity ... ok
test connection::tab::waiting::decisions::tests::an_early_snapshot_after_timeout_cannot_release_the_write ... ok
test connection::tab::inbox::tests::malformed_initial_and_active_events_are_not_empty_success ... ok
test connection::schedules::tests::only_a_valid_current_error_is_an_explicit_rejection ... ok
test connection::tab::questions::tests::changes_during_a_read_refresh_the_list_before_presenting ... ok
test connection::tab::tests::input_and_control_replies_do_not_consume_one_another ... ok
test connection::tab::tests::input_requires_the_acknowledged_target_and_run ... ok
test connection::tab::tests::arrangement_candidate_can_verify_before_paint_without_replacing_expected_run ... ok
test connection::tab::waiting::decisions::tests::an_explicit_failure_waits_for_a_read_and_a_replacement_can_stay_blocked ... ok
test connection::tab::waiting::decisions::tests::receipt_and_publication_must_both_arrive_in_either_order ... ok
test connection::tab::tests::pane_candidate_does_not_replace_original_run_proof ... ok
test connection::tab::tests::restore_empty_and_changed_run_require_explicit_selection ... ok
test connection::schedules::tests::timestamps_preserve_original_and_resolve_offsets_and_dst ... ok
test connection::tab::tests::one_packet_header_borrows_event_and_identity_without_choosing_a_frame_target_early ... ok
test connection::tab::waiting::tests::labels_cover_all_workspaces_and_track_membership_changes ... ok
test connection::tab::tests::tab_selection_uses_the_current_workspaces_order_and_wraps ... ok
test connection::pane_management::tests::real_pane_http_preserves_grant_and_nullable_and_bounds_response ... ok
test connection::tab_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::tab::waiting::tests::waiting_subscribes_once_and_ignores_another_watch_and_older_snapshots ... ok
test connection::tab_management::tests::response_requires_status_and_operation_to_match ... ok
test connection::tab::tests::retired_file_reply_does_not_steal_input_or_frames_on_real_socket ... ok
test connection::tests::endpoint_accepts_only_a_numeric_loopback_origin_with_a_port ... ok
test connection::tests::input_reply_requires_the_exact_request_and_accepted_bytes ... ok
test connection::workspace_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test file_source::tests::framed_protocol_handles_short_reads_and_limits ... ok
test connection::workspace_management::tests::strict_context_and_result_classification ... ok
test connection::tests::response_requires_the_current_request_and_does_not_print_peer_messages ... ok
test file_source::tests::invalid_start_does_not_occupy_source_slot ... ok
test graphics::tests::charges_are_shared_and_released_with_last_owner ... ok
test graphics::tests::ancillary_and_indexed_transparency_are_decoded_without_metadata ... ok
test graphics::tests::kitty_chunks_are_bounded_and_place_below_text ... ok
test connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit ... ok
test graphics::tests::png_decode_rejects_trailing_bytes_and_preserves_alpha ... ok
test graphics::tests::sixel_respects_pixel_bounds_and_transparency ... ok
test input::scrollback::tests::encodes_only_supported_tracking_and_coordinate_ranges ... ok
test input::scrollback::tests::sgr_is_bounded_and_retains_epoch ... ok
test input::tests::a_local_prefix_has_a_deadline_even_without_another_key ... ok
test graphics::tests::sixel_work_limit_applies_across_images ... ok
test input::tests::a_split_paste_opener_or_utf8_key_is_unfinished_input ... ok
test input::tests::an_ambiguous_escape_probe_does_not_consume_new_bracket_text ... ok
test file_source::tests::source_pins_inode_and_checks_empty_and_last_block ... ok
test input::tests::all_lowercase_bracket_text_survives_a_stale_escape_probe ... ok
test file_source::tests::source_recheck_rejects_change_and_non_regular ... ok
test input::tests::an_unconfirmed_control_probe_releases_new_typing_and_keeps_local_quit ... ok
test input::tests::an_incomplete_csi_from_before_activation_keeps_later_plain_text ... ok
test input::tests::committed_text_control_keys_and_utf8_survive_split_reads ... ok
test input::tests::cycles_only_for_active_prefix_keys_and_discards_a_started_old_paste ... ok
test input::tests::delayed_paste_keeps_the_original_eligibility_and_its_body_boundary ... ok
test input::tests::an_oversized_unconfirmed_string_releases_the_ordinary_bytes ... ok
test input::tests::delayed_reports_never_turn_into_pane_keys ... ok
test input::tests::another_typing_fragment_cannot_extend_the_ambiguous_control_deadline ... ok
test input::tests::extended_characters_drop_invalid_formats_and_do_not_copy_response_bytes ... ok
test input::tests::each_partial_paste_start_remains_blocked_at_activation_even_after_timeout ... ok
test input::tests::extended_characters_started_before_activation_are_discarded_as_units ... ok
test input::tests::encoding_uses_the_committed_pane_modes_and_a_single_paste_request ... ok
test input::tests::extended_characters_use_ordinary_terminal_bytes_at_every_split ... ok
test input::tests::extended_local_chords_use_the_original_modifiers_and_input_boundary ... ok
test input::tests::even_the_two_byte_csi_introducer_can_hold_a_late_reply ... ok
test input::tests::malformed_paste_has_no_transferable_body ... ok
test input::tests::fragmented_terminal_string_replies_are_consumed_through_the_terminator ... ok
test input::tests::overlong_terminal_replies_discard_their_tails_without_buffering ... ok
test input::tests::graph_window_extended_commands_are_not_folded_into_terminal_keys ... ok
test input::tests::paste_is_literal_even_across_a_split_end_marker ... ok
test input::tests::incomplete_keys_and_paste_from_before_the_first_paint_are_not_replayed ... ok
test input::tests::oversized_paste_discards_the_entire_body_and_recovers_once ... ok
test input::tests::real_string_reports_can_still_complete_after_activation_in_separate_reads ... ok
test input::tests::only_live_unwrapped_control_v_is_a_clipboard_request ... ok
test input::tests::split_malformed_extended_input_is_discarded_before_the_next_key ... ok
test input::tests::split_sgr_uses_the_epoch_at_its_first_escape ... ok
test interactive::tests::batch_keeps_first_boundary_candidates_in_order ... ok
test interactive::tests::arrangement_chord_and_replace_confirmation_require_distinct_reads ... ok
test interactive::tests::batch_preserves_key_mouse_and_release_order_and_old_mouse_bytes ... ok
test input::tests::stale_escape_leaves_unrecognized_string_introducers_as_typing ... ok
test interactive::tests::cancelling_reserved_file_preserves_only_queued_normal_input ... ok
test input::tests::string_reports_keep_every_split_across_activation ... ok
test interactive::tests::clipboard_reserves_its_position_and_releases_unused_capacity ... ok
test input::tests::tab_management_overlay_escape_and_paste_remain_distinct ... ok
test input::tests::timing_out_an_activation_probe_preserves_a_split_utf8_character ... ok
test interactive::tests::file_ack_and_rejection_release_reservation_unknown_discards_old_queue ... ok
test interactive::tests::file_chord_preserves_prior_read_and_reservation_orders_later_input ... ok
test input::tests::waits_for_escape_and_sequences_then_routes_only_keys ... ok
test interactive::tests::a_painted_stopped_tab_enables_only_local_navigation ... ok
test interactive::tests::fills_the_byte_limit_without_truncating_or_merging_pastes ... ok
test interactive::tests::fixed_pane_chord_notifies_and_preserves_same_read_input ... ok
test input::tests::ordinary_cursor_and_status_reports_are_not_keys ... ok
test interactive::tests::an_unfinished_outer_paste_is_not_an_idle_input ... ok
test interactive::tests::graph_extended_printable_keys_are_local_form_input ... ok
test interactive::tests::graph_overlay_quarantines_existing_input_and_routes_paste_locally ... ok
test interactive::tests::focus_direction_requires_a_running_workspace_view_and_unmodified_keys ... ok
test interactive::tests::fork_modal_consumes_only_a_fresh_confirm_or_cancel_and_never_pastes ... ok
test interactive::tests::graph_window_keeps_split_paste_and_close_in_the_window_batch ... ok
test interactive::tests::graph_extended_entry_and_tag_keys_preserve_modifiers ... ok
test interactive::tests::machine_reopen_requires_both_chord_bytes_to_be_eligible ... ok
test interactive::tests::git_overlay_quarantines_paste_mouse_and_preexisting_input ... ok
test interactive::tests::history_overlay_routes_keys_and_never_pastes_into_pane ... ok
test interactive::tests::mouse_budget_counts_in_flight_and_only_coalesces_adjacent_matching_moves ... ok
test interactive::tests::machine_open_discards_the_whole_read_and_partial_paste ... ok
test interactive::tests::machine_open_quarantines_partial_paste_and_utf8_across_reads ... ok
test interactive::tests::opening_gate_discards_keys_but_keeps_quit_and_cancel ... ok
test interactive::tests::ownership_switch_clears_opening_gate_and_new_input_works ... ok
test interactive::tests::machine_reopen_rejects_backlog_and_keeps_fresh_disconnected_controls ... ok
test interactive::tests::schedule_overlay_keeps_keys_and_multiline_paste_out_of_pane ... ok
test interactive::tests::only_enabled_ready_input_routes_unmodified_tab_navigation_keys ... ok
test interactive::tests::machine_picker_and_disconnected_keep_cancel_open_and_quit_local ... ok
test interactive::tests::tab_management_chords_reach_fixed_and_stopped_tabs ... ok
test interactive::tests::pane_chord_and_confirmation_batches_are_distinct ... ok
test interactive::tests::question_form_batches_keys_and_pastes_and_drops_pre_paint_bytes ... ok
test interactive::tests::tab_management_overlays_consume_keys_pastes_and_cancel ... ok
test interactive::tests::only_a_painted_workspace_tab_accepts_the_zoom_chord ... ok
test interactive::tests::waiting_list_uses_the_existing_hotkey_and_a_separate_input_boundary ... ok
test interactive::tests::question_form_extended_text_and_edit_keys_are_delivered_without_alt_or_meta ... ok
test interactive::tests::workspace_picker_consumes_only_local_keys_after_it_is_displayed ... ok
test interactive::tests::worktree_branch_editor_preserves_key_order_and_consumes_bracketed_paste ... ok
test interactive::tests::question_form_redraw_preserves_edits_and_marks_old_decisions ... ok
test interactive::tests::question_form_stale_escape_and_split_extended_key_stay_stale ... ok
test interactive::tests::question_keys_use_the_painted_overlay_and_reject_modified_enter ... ok
test interactive::tests::queues_at_most_one_active_request_and_bounds_pending_jobs ... ok
test interactive::tests::selection_pause_preserves_working_capacity_and_discards_queued_input ... ok
test interactive::tests::question_form_long_utf8_paste_across_reads_is_bounded ... ok
test interactive::tests::splits_require_a_painted_workspace_tab_and_unmodified_direction_keys ... ok
test navigation::tests::directional_neighbours_use_the_closest_matching_split_and_first_running_leaf ... ok
test connection::tab::graph::tests::obsolete_large_read_results_are_evicted_before_mutation_results ... ok
test navigation::tests::uses_the_split_order_and_skips_apps_in_the_current_tab ... ok
test projection::tests::compact_row_keys_preserve_the_exact_spelling_and_support_other_text_keys ... ok
test projection::tests::native_commit_ignores_optional_graphics_and_paints_text ... ok
test projection::tests::native_trailing_tab_is_trimmed_for_copy_search_and_line_end ... ok
test projection::tests::an_already_classified_frame_still_checks_its_tag_and_complete_transaction ... ok
test projection::tests::copy_distinguishes_padding_real_space_and_combining_glyphs ... ok
test projection::tests::decodes_the_event_independently_of_order_without_relaxing_the_object_format ... ok
test projection::tests::commits_current_producer_rows_and_reuses_only_referenced_delta_rows ... ok
test projection::tests::current_row_metadata_is_required_and_consistent ... ok
test projection::tests::browse_geometry_uses_same_rows_for_hits_and_graphics ... ok
test projection::tests::preserves_combining_marks_on_a_producer_tab_and_rejects_extra_base_glyphs ... ok
test projection::tests::search_wraps_back_to_a_single_match ... ok
test projection::tests::search_repeats_in_both_directions_and_wraps ... ok
test projection::tests::rejects_wrong_run_incomplete_and_unsafe_rows_before_publishing ... ok
test projection::tests::scrollback_selection_copy_wrap_unicode_search_and_stale_keys ... ok
test projection::tests::invalid_or_missing_graphics_does_not_discard_text_commit ... ok
test projection::tests::graphics_plan_requires_complete_visible_cells_and_preserves_wide_text ... ok
test projection::tests::graphics_browse_horizontal_clip_uses_source_and_destination_columns ... ok
test projection::tests::unchanged_graphics_reuses_current_asset_and_bad_png_keeps_only_marker ... ok
test projection::tests::metadata_exhaustion_keeps_text_and_later_graphics_recover ... ok
test projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe ... ok
test projection::tests::graphics_plan_uses_active_buffer_and_excludes_history ... ok
test projection::tests::invalid_reused_width_and_repeated_keys_leave_the_previous_snapshot_available ... ok
test projection::tests::tab_cursor_maps_into_the_visible_region_and_respects_hidden_or_clipped_cells ... ok
test projection::tests::uses_the_active_buffer_and_keeps_the_cursor_in_a_short_viewport ... ok
test tab_layout::tests::splits_nested_axes_with_the_existing_rounding_and_keeps_one_global_header ... ok
test tab_layout::tests::zoom_uses_the_entire_grid_and_tiny_regions_never_underflow ... ok
test tty::tests::image_candidates_require_explicit_sixel_and_no_multiplexer ... ok
test projection::tests::tab_pane_paints_only_its_assigned_cells_and_clips_a_wide_edge ... ok
test tty::tests::kitty_probe_is_a_decodable_png ... ok
test tty::tests::mode_queries_ignore_partial_and_unrelated_input ... ok
test tty::tests::an_incomplete_cursor_reply_does_not_consume_the_quit_prefix ... ok
test tty::tests::capability_evidence_is_bounded_and_exact ... ok
test tty::tests::aborted_frame_ledger_retains_only_targeted_cleanup ... ok
test tty::tests::mouse_replies_keep_unsupported_and_permanent_states_distinct ... ok
test tty::tests::mouse_permanent_conflict_never_changes_the_terminal ... ok
test tty::tests::mouse_lease_restores_exclusive_tracking_and_encoding ... ok
test projection::tests::selection_rejects_changed_intermediate_row_and_clamps_top_after_resize ... ok
test tty::tests::mouse_mismatched_verification_rolls_back_and_checks_previous_modes ... ok
test projection::tests::missing_graphics_clears_previously_drawable_image ... ok
test view::tab::agent_fork::branch::tests::branch_editing_preserves_unicode_boundaries_and_rejects_invalid_pastes ... ok
test tty::tests::contradictory_mouse_replies_fall_back_or_roll_back ... ok
test view::tab::agent_fork::notice::tests::notice_result_and_reason_precede_the_long_checkout_path ... ok
test view::tab::agent_fork::tests::leaving_before_a_fork_result_is_drawn_preserves_the_receipt ... ok
test view::tab::agent_fork::tests::exiting_retires_the_notice_before_waiting_for_the_clipboard ... ok
test tty::tests::resize_discards_stale_replies_even_if_grid_returns_and_timeout_is_final ... ok
test view::tab::agent_fork::worktree::tests::path_on_exit_is_escaped_and_branch_view_does_not_split_a_character ... ok
test tty::tests::resize_reports_inside_a_paste_started_before_capability_are_ignored ... ok
test view::tab::file_transfer::tests::confirmation_is_one_fresh_unmodified_key ... ok
test view::tab::file_transfer::tests::editor_add_delete_and_inspect_boundaries ... ok
test view::tab::file_transfer::tests::paste_keeps_complete_ordered_paths_and_quotes ... ok
test view::tab::file_transfer::tests::target_identity_allows_new_buffer_but_not_new_run_or_socket ... ok
test view::tab::git::tests::changing_mode_or_back_invalidates_all_older_reads ... ok
test view::tab::git::tests::diff_scroll_and_control_characters_are_safe ... ok
test view::tab::git::tests::distinct_same_path_rows_and_navigation_are_preserved ... ok
test view::tab::file_transfer::tests::remote_hold_is_remaining_time_and_never_zero_or_late ... ok
test view::tab::git::tests::enter_then_escape_in_one_batch_clears_unsent_read ... ok
test view::tab::git::tests::local_project_invalidation_keeps_diff_back_then_close_and_notice ... ok
test view::tab::git::tests::remote_git_heading_identifies_the_selected_machine ... ok
test file_source::tests::host_poll_reply_retains_partial_header_and_body_across_cancellation ... ok
test view::tab::file_transfer::tests::sent_prefix_alone_gets_ack_or_unknown ... ok
test view::tab::git::tests::remote_refresh_keeps_the_same_diff_on_ordinary_failure_and_invalidates_on_owner_loss ... ok
test view::tab::git::tests::repository_disappearance_clears_all_cached_content ... ok
test view::tab::git::tests::history_pan_and_selection_survive_a_diff_round_trip ... ok
test view::tab::graph::connection_render_tests::visible_node_text_keeps_child_counts_and_distinguishes_apps ... ok
test view::tab::git::tests::switching_diff_never_displays_previous_patch_while_loading ... ok
test view::tab::graph::forms::tests::app_only_tabs_remain_targets_but_apps_never_become_endpoint_choices ... ok
test view::tab::graph::forms::tests::add_requires_separate_review_and_freezes_payload ... ok
test view::tab::graph::forms::tests::conflict_reads_again_and_preserves_draft_without_resending ... ok
test view::tab::graph::connection_render_tests::both_link_and_fork_connect_to_the_correct_side_after_nodes_are_drawn ... ok
test view::tab::graph::forms::tests::paste_only_edits_text_and_narrow_output_filters_controls ... ok
test view::tab::graph::forms::tests::review_transition_fences_the_tail_of_a_single_batch ... ok
test view::tab::graph::forms::tests::stale_graph_cannot_confirm_mutation ... ok
test view::tab::graph::forms::tests::escape_during_add_closes_without_losing_payload_or_late_receipt ... ok
test view::tab::graph::forms::tests::text_cursor_edits_unicode_without_executing_pasted_enter ... ok
test view::tab::graph::forms::tests::unknown_never_continues_and_partial_requires_explicit_action ... ok
test view::tab::graph::connection_render_tests::vertically_separated_nodes_keep_both_routes_visible_in_final_cells ... ok
test view::tab::graph::forms::tests::late_update_reply_does_not_fence_current_form_input ... ok
test view::tab::graph::layout::tests::node_and_background_drags_survive_own_redraw_and_never_click_after_motion ... ok
test view::tab::graph::window::tests::mouse_coordinates_are_limited_to_the_window_and_exclude_history ... ok
test view::tab::graph::window::tests::queued_mouse_requires_a_sent_press_and_current_generation ... ok
test view::tab::graph::layout::tests::resize_invalidates_gesture_and_extreme_segments_are_clipped ... ok
test view::tab::history::tests::changed_project_cannot_be_restored_by_changing_it_back ... ok
test view::tab::history::tests::child_focus_then_explicit_return_to_original_is_not_overwritten ... ok
test view::tab::history::tests::display_treats_session_fields_as_text ... ok
test view::tab::graph::layout::tests::labels_strip_terminal_and_direction_controls_and_clip_wide_characters ... ok
test view::tab::history::tests::focus_change_then_return_invalidates_the_original_selection ... ok
test view::tab::history::tests::narrow_view_keeps_selected_title_path_tail_and_utc_time ... ok
test view::tab::graph::tests::ids_names_keyboard_and_narrow_screen_are_visible_without_control_injection ... ok
test view::tab::history::tests::path_pages_distinguish_equal_tails_and_return_to_tail ... ok
test view::tab::history::tests::selection_is_cleared_after_connection_failure ... ok
test view::tab::inbox::tests::identity_reconciliation_retains_selection_across_reordering ... ok
test view::tab::inbox::tests::missing_and_future_occurrence_are_unknown ... ok
test view::tab::inbox::tests::moved_or_replaced_row_clears_selection_without_auto_selecting_another ... ok
test view::tab::inbox::tests::strips_terminal_controls_and_bidi_but_keeps_unicode ... ok
test view::tab::inbox::tests::details_extend_collisions_ignore_duplicates_and_obey_width ... ok
test projection::tests::enforces_frame_transaction_and_combined_retention_limits ... ok
test connection::git::tests::unsupported_remote_starts_no_git_or_status_or_project_connection ... ok
test connection::machine::tests::remote_legacy_http_rejects_before_connecting_to_a ... ok
test view::tab::machine::ownership_tests::remote_git_capability_gates_open_before_input_is_suspended ... ok
test projection::tests::large_wire_with_many_valid_spans_draws_within_metadata_budget ... ok
test tty::tests::pane_image_candidates_respect_other_panes_ownership ... ok
test tty::tests::osc_copy_survives_caller_cancellation_before_restore ... ok
test view::tab::machine::ownership_tests::file_returning_reserves_only_after_restored_frame_ack_and_starts_recheck ... ok
test projection::tests::selection_limit_does_not_allow_a_partial_copy ... ok
test connection::pane_arrangement::tests::http_sends_once_and_preserves_grant ... ok
test view::tab::machine::ownership_tests::workspace_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::ownership_tests::managed_child_requires_exact_new_run_and_layout_before_display ... ok
test view::tab::machine::ownership_tests::tab_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::tests::cancelled_candidate_keeps_disconnected_origin_reason_and_target ... ok
test view::tab::machine::ownership_tests::workspace_management_start_quarantines_same_read ... ok
test view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key ... ok
test view::tab::machine::ownership_tests::arrangement_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::tests::catalog_failure_keeps_local_and_reconnect_distinguishes_offline_from_changed ... ok
test view::tab::machine::ownership_tests::remote_unsupported_git_keeps_same_read_keys_for_the_current_pane ... ok
test view::tab::machine::tests::picker_transport_keeps_live_restorable_and_preserves_disconnected_reason ... ok
test view::tab::machine::tests::list_follows_cursor_and_filters_control_characters ... ok
test view::tab::machine::ownership_tests::real_viewer_quarantines_the_whole_browse_boundary_read ... ok
test view::tab::machine::ownership_tests::redisplaying_same_tab_keeps_tab_return_but_changing_scope_clears_it ... ok
test view::tab::machine::tests::same_target_from_another_realm_is_not_the_same_clipboard_owner ... ok
test view::tab::machine::ownership_tests::real_viewer_rail_drag_clamps_outside_and_does_not_mix_gestures ... ok
test view::tab::machine::tests::unauthorized_while_picking_overrides_live_and_cancel_does_not_restore ... ok
test view::tab::machine::ownership_tests::unsupported_workspace_management_keeps_same_read_keys ... ok
test view::tab::pane_arrangement::tests::frame_identifies_source_peer_edge_and_scrolls_to_last_of_64 ... ok
test view::tab::machine::ownership_tests::transfer_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::pane_arrangement::tests::ratio_uses_nearest_axis_and_draft ... ok
test view::tab::pane_arrangement::tests::replace_n_cancels_even_when_read_contains_other_keys ... ok
test view::tab::pane_management::tests::close_accepts_only_a_distinct_physical_y_read ... ok
test view::tab::pane_transfer::tests::colliding_ids_show_enlarge_and_block_confirmation_but_allow_cancel ... ok
test view::tab::pane_transfer::tests::confirmation_requires_one_fresh_key_and_rejects_paste ... ok
test view::tab::pane_arrangement::tests::phase_transition_drops_same_read_and_replace_requires_single_y ... ok
test view::tab::pane_transfer::tests::five_rows_show_identity_before_long_names_and_cancel_survives_small_size ... ok
test view::tab::pane_transfer::tests::kind_transition_discards_tail_and_collision_ids_extend ... ok
test view::tab::questions::form::tests::empty_optional_text_is_omitted_without_dropping_empty_edit_or_showing_condition ... ok
test view::tab::machine::ownership_tests::real_viewer_cursor_respects_the_shared_body_and_rail ... ok
test view::tab::questions::form::tests::optional_empty_multi_is_omitted_and_blank_other_is_rejected ... ok
test view::tab::questions::form::tests::same_read_edits_keep_draft_and_discard_decisions_without_validation ... ok
test view::tab::questions::form::tests::oversize_paste_does_not_modify_draft_and_sets_error ... ok
test view::tab::questions::form::tests::tiny_terminal_and_resize_preserve_draft_and_focus ... ok
test view::tab::questions::form::tests::focused_choice_rank_and_table_rows_follow_keyboard ... ok
test view::tab::schedule::tests::delete_confirmation_is_bound_to_selected_id ... ok
test view::tab::questions::tests::question_text_wraps_to_cells_and_only_prints_text ... ok
test view::tab::questions::form::tests::long_text_cursor_is_visible_after_edit_and_manual_scroll ... ok
test view::tab::schedule::tests::multiline_body_wraps_and_keeps_the_cursor_line_visible ... ok
test view::tab::schedule::tests::multiline_paste_and_escape_are_local_to_edit ... ok
test view::tab::schedule::tests::delayed_save_and_other_operations_do_not_close_a_new_draft ... ok
test view::tab::schedule::tests::save_reply_cannot_close_a_draft_changed_while_saving ... ok
test view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys ... ok
test view::tab::scrollback::tests::owner_distinguishes_realm_socket_scope_run_and_buffer ... ok
test view::tab::tab_management::draft::tests::unicode_editing_rejects_whole_invalid_insert ... ok
test view::tab::tab_management::tests::confirmation_is_explicit_and_labels_cannot_inject_terminal_commands ... ok
test view::tab::questions::form::tests::form_view_handles_conditions_other_comments_rank_table_and_paste ... ok
test view::tab::tests::graphics_frame_failure_or_signal_never_acknowledges ... ok
test view::tab::tests::ack_waits_for_the_cursor_tail_of_the_same_frame ... ok
test view::tab::waiting::tests::same_rank_cannot_select_a_different_live_notice ... ok
test view::tab::workspace_management::tests::confirmation_shows_impact_and_sanitizes_label ... ok
test view::tab::workspace_management::tests::workspace_return_is_scoped_to_the_child_and_focus_races_fail ... ok
test view::tab::tests::history_admission_rejects_queued_run_events ... ok
test view::tests::an_expired_projection_is_ready_before_the_timer_driver_ticks ... ok
test view::tests::heading_marks_use_the_filtered_visible_width ... ok
test view::tests::pre_ack_rejects_queued_and_unexpected_frames_before_following_invalidation ... ok
test view::tab::tests::frame_queue_allows_another_pane_but_rejects_same_owner_or_pause ... ok
test view::tests::resize_during_ack_waits_for_the_same_send_once ... ok
test tty::tests::mouse_interrupted_setting_keeps_restoration_ledger ... ok
test view::tab::machine::ownership_tests::real_viewer_discards_browse_when_the_same_run_changes_buffer ... ok
test view::tab::machine::ownership_tests::real_viewer_preserves_same_read_key_and_mouse_order ... ok
test view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input ... ok
test view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output ... ok
test tty::tests::mouse_unanswered_queries_do_not_start_a_lease ... ok
test projection::tests::copy_and_search_stop_at_their_independent_budgets ... ok
test view::tab::machine::ownership_tests::failed_remote_source_cancels_old_stage_and_keeps_normal_input_usable ... ok
test view::tab::tests::graphics_frame_writes_the_tty_tail_before_acknowledging ... ok
test tty::tests::osc_partial_write_is_unknown_and_terminates_the_string ... ok
test tty::tests::osc_zero_byte_write_is_not_sent ... ok
test tty::tests::restores_the_actual_tty_after_a_blocked_draw ... ok

test result: ok. 343 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.44s


```

## T3 通常両入口と実SSHの基本利用経路（保存pair v3）

通常build v5成功206.807秒、source1864件1c6aff72b1f5dfaff127cc95abd078d32f4082c0b4c31bf7ac039ef50efd1f44不変。HEAD18120251、soda314ca53ba1724a0f4c91685ae61affd0e231c12afcaa34f2272335f3f9e1a350（77,420,184B/0755）、sodactl389735afe91c3aede5c7c6f8b0237feb9abaf3d9845ade0476ec5708bef09a96（12,770,936B/0755）。隔離namespaceの実TTYで通常引数なし・明示state・登録実OpenSSHの3経路が28.541秒で成功。日本語/空白/引用符を含む同名2件（片方空）を別dirから送り、宛先state/dropped-files内のbytes、保存順、引用列完全一致、Enterなし、同run/PID、後続入力を確認。SSHはAの入力が変わらずBへ保存/入力。編集の↑/Ctrl+Dと確認からBackspace→再検査、結果画面とEsc復帰も通過。

旧通常graphv18 pairはnormalreadyとBEFORE入力後、新file editor footerのassertが21.493秒で実失敗。setup/compile失敗ではない。SAME保存済みfixed pair v3で同じidentity操作が1.843秒で再成功（identity-only自体は転送全体の受入を主張しない）。旧pairは実行中にSHA/mode照合、以前のbaseline照合もあり、両pairは正例・再実行後もSHA/mode不変。容量/取消/不明/失効と正式別WT/独立レビューはまだなのでT3を完了扱いにしない。

### t3-local-ssh-fixed-v3

```text
ok ordinary entry, two saved files and same-run input
ok ordinary entry, two saved files and same-run input
ok registered SSH entry saved both files on B and kept A input unchanged

```

### t3-old-normal-identity-negative-v1

```text
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/graph-file-transfer-j7m7dx1h.tty sha256=89cc8e0cc10285674ac7fe427e0cd9db0435bff87e1902ad160e3b461c1e81b0
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 213, in <module>
    main(soda, cli)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 200, in main
    one_entry(soda, root, False)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 138, in one_entry
    transfer(terminal, record, paths, payloads, state, url, cookie, pane, run)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 71, in transfer
    end = form(terminal, b'\x02f', EDITOR)
          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 41, in form
    return terminal.until(footer, after, timeout=20)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'Enter: add / Ctrl+D: delete / Tab: inspect / Ctrl+R: results / Esc: cancel'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 215, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-agent-graph-primary/candidate-t4-normal-v18/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-agent-graph-primary/candidate-t4-normal-v18/sodactl', '--isolated']' returned non-zero exit status 1.

```

### t3-same-fixed-identity-replay-v3

```text
identity-only: Send files screen observed; full transfer was not tested

```

## T3 容量境界前の検査取消から再度開く試験（未合格）

256MiB+1束の検査失敗とEsc復帰までは通過。一方、その後BEFORE通常入力が宛先に届いたにもかかわらずprefix+fがNo painted running paneとなり、再度開けなかった。境界送信には進んでいないので256MiB受入は未測定。saved通常pair v3、source1864件bcab88ce793fad3ff138e543ccd46efa06c9fd36e2e929dd6748844e78676dbd一致。22.658秒で実editor footer assert失敗、rawTTY312849c3517d8af5587097b067881982a7ec12ed21e3d07d38de24971be10f27。T2の復帰証拠を取消/検査失敗にも適用する修正に戻す。

```text
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/graph-file-transfer-7cp1uj0h.tty sha256=312849c3517d8af5587097b067881982a7ec12ed21e3d07d38de24971be10f27
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 281, in <module>
    main(soda, cli)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 272, in main
    one_entry(soda, other, True)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 203, in one_entry
    boundary_case(terminal, record, state, url, cookie, pane, run, root)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 114, in boundary_case
    transfer(terminal, record, [large, one], expected, state, url, cookie, pane, run,
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 126, in transfer
    end = form(terminal, b'\x02f', EDITOR)
          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 43, in form
    return terminal.until(footer, after, timeout=20)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'Enter: add / Ctrl+D: delete / Tab: inspect / Ctrl+R: results / Esc: cancel'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 283, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v3/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v3/sodactl', '--isolated']' returned non-zero exit status 1.

```

## T3 容量送信だけを先行した診断（正式受入ではない）

再表示不具合の修正を準備後、保存済み旧pair v3の同じ転送ループをprivate診断wrapperで調査した。既知の上限超過→再表示caseだけをskipし、容量送信を先行させたため、これは正式ACの受入ではない。local側のSource/Creditイベントが同じ見出しのまま毎回全画面を再描画し、4.311秒で外側TTY記録の既存2MiB上限assertに達した（raw bytes 2097399、SHA95fe2a095fd02031952afc7c34de2727e67207e608b7c21ba32ac7a1c6c68873）。256MiB保存完了/SSH性能はまだ測定できていない。この失敗は記録容量assertであり、製品の容量拒否やタイムアウト成功とは区別する。

rootがEvent::Fileの無条件redrawを直読し、作者もSSHのfile replyがMetadataChangedを経由して同様の再描画になることを確認。通常metadata描画は保持し、専用内部file返信通知と表示変化時だけの描画へT2で修正する。サーバーwire/APIや20秒/256MiB/記録2MiBの上限を緩めない。source1864件16decd604677855f713b9b0be0c5ffa5d01c54288ef27ba3e6bfd8c2ff2c94fcが実行前後一致。

```text
DIAGNOSTIC ONLY: skip oversize-then-reopen case already known to fail; not formal acceptance
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/graph-file-transfer-yxnrcjdi.tty sha256=95fe2a095fd02031952afc7c34de2727e67207e608b7c21ba32ac7a1c6c68873
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-boundary-transfer-only.py", line 12, in <module>
    probe.main(soda,cli)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 272, in main
    one_entry(soda, other, True)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 203, in one_entry
    boundary_case(terminal, record, state, url, cookie, pane, run, root)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 114, in boundary_case
    transfer(terminal, record, [large, one], expected, state, url, cookie, pane, run,
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 151, in transfer
    terminal.until(b'Files: 2 saved', after, timeout=25)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 433, in receive
    self.record(chunk)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 437, in record
    assert len(self.data) < 2 * 1024 * 1024
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-boundary-transfer-only.py", line 14, in <module>
    subprocess.run(['unshare','--user','--map-root-user','--mount','--net','--pid','--fork','--kill-child','--mount-proc','--propagation','private',sys.executable,str(Path(__file__).resolve()),soda,cli,'--isolated'],check=True)
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-boundary-transfer-only.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v3/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v3/sodactl', '--isolated']' returned non-zero exit status 1.

```

## T3 取消/検査失敗からの再表示と転送進行の描画量修正（T2差分）

可視・interactiveの現在ownerに復帰証拠を公開し、queuedにより延期した復帰だけownerを保持して再描画する。対象交代・非表示・非interactiveでは古い復帰待ちを持ち越さない。ファイル進行は処理前後の見出し比較で変更時だけheading行を更新し、SSHのfile replyは内部FileChangedとする。真正metadata更新は従来どおり描画。wire/APIの変更はない。

fmt6.508秒/check5.462秒成功、TUI346/346成功54.015秒。source1864件8557d249f2822efa66e1a57ad744b72e17644d529ec7632a0fef311b593a780b実行後不変。新試験は非file状態の復帰→通常入力ACK→最初のprefix+f、queued中の入力保留、source/block/credit/pace繰返しの無出力と状態変化時のheading更新、実WSのfile replyと未所有reply拒否を確認。

復帰公開を旧file-Returning限定に戻した負対照は、通常復帰後のfile_originがNoneの実assertで失敗（exit101、48.417秒）。ソースbytes/mode復元とmanifest一致。保存済み同一fixed test binary SHA73a4345c23a0e36530429fd8688d1fece603b678a1fe845d557561c9cde643d9 /0755でexact再成功、全346件再成功、SHA/mode不変。描画量については旧通常pairの実診断で記録2MiB assertが失敗済みで、同じ診断の修正pair再実行および正式容量試験はまだ。

### t2-t3-fix-tui-v5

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
   --> crates/tui/src/connection/tab.rs:895:19
    |
859 | impl TabConnection {
    | ------------------ method in this implementation
...
895 |     pub(crate) fn observes_questions(&self) -> bool {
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

warning: `sodashitsu-tui` (lib test) generated 12 warnings
    Finished `release` profile [optimized] target(s) in 51.46s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/a5c47deeab1c1069/out/sodashitsu_tui-a5c47deeab1c1069)

running 346 tests
test clipboard::tests::builds_the_wayland_commands_from_fixed_arguments ... ok
test clipboard::tests::chooses_the_supported_mime_in_preference_order ... ok
test clipboard::tests::requires_one_named_seat_from_the_compositor ... ok
test clipboard::tests::selects_the_declared_local_session_and_excludes_ssh_and_wsl ... ok
test connection::dropped_file::tests::commit_receipt_loss_and_auth_change_keep_save_uncertain ... ok
test connection::dropped_file::tests::body_reports_premature_source_close_and_requires_credit ... ok
test connection::dropped_file::tests::lane_bounds_inflight_chunks_and_cancel ... ok
test connection::clipboard::tests::accepts_only_a_bounded_absolute_image_path_in_the_uploaded_format ... ok
test connection::dropped_file::tests::retired_ids_are_consumed_without_reopening_lane_and_offsets_are_exact ... ok
test connection::dropped_file::tests::saved_path_requires_current_managed_directory_and_safe_name ... ok
test connection::git::tests::run_identity_and_unavailable_errors_fail_closed ... ok
test connection::git::tests::scoped_errors_distinguish_confirmed_loss_from_unavailable ... ok
test connection::git::tests::four_public_git_reads_send_scoped_correlated_bodies ... ok
test connection::git::tests::scoped_git_routes_pin_physical_connection_and_keep_body ... ok
test connection::git::tests::scoped_status_checks_run_and_pane_identity ... ok
test connection::git::tests::envelopes_and_payloads_are_correlated_and_bounded ... ok
test connection::git::tests::post_rejects_invalid_content_type_and_declared_oversize ... ok
test connection::git::tests::scoped_post_preserves_error_codes_and_bounds_streamed_body ... ok
test connection::git::tests::status_404_is_not_a_stopped_pane_and_cancel_drops_the_socket ... ok
test connection::machine::tests::catalog_rejects_duplicate_rows_and_noncanonical_ids ... ok
test connection::machine::tests::only_enabled_online_rows_produce_expected_physical_binding ... ok
test connection::machine::tests::owned_http_body_limit_and_cancel_drop_the_unix_stream ... ok
test connection::machine::tests::scope_rejects_each_changed_identity_and_invalid_capabilities ... ok
test connection::pane_arrangement::tests::begin_checks_owner_and_stopped_selection_with_other_live_run ... ok
test connection::pane_arrangement::tests::prepare_checks_runs_no_change_and_replace_hidden_live ... ok
test connection::pane_management::tests::before_requires_the_original_layout_selection_and_runs ... ok
test connection::pane_arrangement::tests::rejects_wrong_status_operation_and_unsorted_runs ... ok
test connection::pane_management::tests::strict_status_shape_operation_and_timeout_classification ... ok
test connection::pane_transfer::tests::begun_rejects_duplicate_workspaces_and_long_labels ... ok
test connection::pane_arrangement::tests::http_accepts_large_valid_reply_and_rejects_above_128k ... ok
test connection::pane_transfer::tests::malformed_and_wrong_operation_are_unknown ... ok
test connection::pane_transfer::tests::prepared_binds_owner_destination_reserved_and_selected_run ... ok
test connection::schedules::tests::only_a_valid_current_error_is_an_explicit_rejection ... ok
test connection::tab::graph::tests::late_older_attempt_or_phase_cannot_replace_confirmed_receipt ... ok
test clipboard::tests::reaps_a_real_helper_before_returning_from_cancel ... ok
test connection::schedules::tests::revisions_reject_stale_snapshots_but_new_connections_start_fresh ... ok
test connection::tab::graph::tests::timed_out_form_request_still_drains_its_late_reply ... ok
test connection::tab::inbox::tests::closing_pending_then_reopening_ignores_both_old_replies_and_old_events ... ok
test connection::tab::inbox::tests::malformed_initial_and_active_events_are_not_empty_success ... ok
test connection::tab::inbox::tests::unsubscribe_ack_requires_exact_matching_watch_and_a_success_result ... ok
test connection::tab::graph::tests::watch_coalesces_and_discards_a_read_older_than_the_notification ... ok
test connection::tab::questions::tests::changes_during_a_read_refresh_the_list_before_presenting ... ok
test connection::tab::questions::tests::replies_with_presentation_and_repeated_list_ids_are_rejected ... ok
test connection::tab::questions::tests::current_id_and_origin_are_required_and_response_is_sent_once ... ok
test connection::tab::inbox::sort_tests::occurred_time_descending_then_uuid_and_unknown_last ... ok
test connection::tab::tests::label_metadata_does_not_change_selection_proof ... ok
test connection::tab::tests::pane_candidate_does_not_replace_original_run_proof ... ok
test connection::tab::questions::tests::invalid_input_retains_current_question_and_unknown_outcome_clears_it ... ok
test connection::tab::tests::restore_empty_and_changed_run_require_explicit_selection ... ok
test connection::pane_management::tests::real_pane_http_preserves_grant_and_nullable_and_bounds_response ... ok
test connection::tab::tests::unrelated_tabs_do_not_rebind_the_selected_geometry ... ok
test connection::tab::tests::workspace_choices_use_the_rendered_order_and_keep_the_shown_identity ... ok
test connection::tab::waiting::decisions::tests::an_early_snapshot_after_timeout_cannot_release_the_write ... ok
test connection::tab::waiting::decisions::tests::an_explicit_failure_waits_for_a_read_and_a_replacement_can_stay_blocked ... ok
test connection::tab::waiting::decisions::tests::receipt_and_publication_must_both_arrive_in_either_order ... ok
test connection::tab::tests::input_requires_the_acknowledged_target_and_run ... ok
test connection::tab::tests::arrangement_candidate_can_verify_before_paint_without_replacing_expected_run ... ok
test connection::tab::tests::one_packet_header_borrows_event_and_identity_without_choosing_a_frame_target_early ... ok
test connection::tab::tests::an_exact_terminal_is_located_in_its_workspace_even_when_not_active ... ok
test connection::tab::waiting::tests::labels_cover_all_workspaces_and_track_membership_changes ... ok
test connection::tab::tests::retired_file_reply_does_not_steal_input_or_frames_on_real_socket ... ok
test connection::tab::tests::input_and_control_replies_do_not_consume_one_another ... ok
test connection::tab::waiting::tests::waiting_subscribes_once_and_ignores_another_watch_and_older_snapshots ... ok
test connection::tab_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::tab_management::tests::response_requires_status_and_operation_to_match ... ok
test connection::tests::response_requires_the_current_request_and_does_not_print_peer_messages ... ok
test connection::workspace_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::tests::input_reply_requires_the_exact_request_and_accepted_bytes ... ok
test connection::tab::tests::tab_selection_uses_the_current_workspaces_order_and_wraps ... ok
test connection::workspace_management::tests::strict_context_and_result_classification ... ok
test file_source::tests::framed_protocol_handles_short_reads_and_limits ... ok
test connection::tests::endpoint_accepts_only_a_numeric_loopback_origin_with_a_port ... ok
test graphics::tests::charges_are_shared_and_released_with_last_owner ... ok
test graphics::tests::ancillary_and_indexed_transparency_are_decoded_without_metadata ... ok
test input::scrollback::tests::encodes_only_supported_tracking_and_coordinate_ranges ... ok
test connection::schedules::tests::timestamps_preserve_original_and_resolve_offsets_and_dst ... ok
test file_source::tests::invalid_start_does_not_occupy_source_slot ... ok
test input::scrollback::tests::sgr_is_bounded_and_retains_epoch ... ok
test input::tests::a_local_prefix_has_a_deadline_even_without_another_key ... ok
test input::tests::a_split_paste_opener_or_utf8_key_is_unfinished_input ... ok
test input::tests::all_lowercase_bracket_text_survives_a_stale_escape_probe ... ok
test file_source::tests::source_recheck_rejects_change_and_non_regular ... ok
test file_source::tests::source_pins_inode_and_checks_empty_and_last_block ... ok
test input::tests::committed_text_control_keys_and_utf8_survive_split_reads ... ok
test input::tests::cycles_only_for_active_prefix_keys_and_discards_a_started_old_paste ... ok
test graphics::tests::kitty_chunks_are_bounded_and_place_below_text ... ok
test input::tests::delayed_paste_keeps_the_original_eligibility_and_its_body_boundary ... ok
test input::tests::an_ambiguous_escape_probe_does_not_consume_new_bracket_text ... ok
test input::tests::an_incomplete_csi_from_before_activation_keeps_later_plain_text ... ok
test input::tests::delayed_reports_never_turn_into_pane_keys ... ok
test graphics::tests::png_decode_rejects_trailing_bytes_and_preserves_alpha ... ok
test connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit ... ok
test input::tests::an_oversized_unconfirmed_string_releases_the_ordinary_bytes ... ok
test input::tests::even_the_two_byte_csi_introducer_can_hold_a_late_reply ... ok
test input::tests::an_unconfirmed_control_probe_releases_new_typing_and_keeps_local_quit ... ok
test input::tests::another_typing_fragment_cannot_extend_the_ambiguous_control_deadline ... ok
test input::tests::extended_characters_drop_invalid_formats_and_do_not_copy_response_bytes ... ok
test input::tests::each_partial_paste_start_remains_blocked_at_activation_even_after_timeout ... ok
test input::tests::extended_characters_started_before_activation_are_discarded_as_units ... ok
test graphics::tests::sixel_respects_pixel_bounds_and_transparency ... ok
test input::tests::extended_characters_use_ordinary_terminal_bytes_at_every_split ... ok
test input::tests::extended_local_chords_use_the_original_modifiers_and_input_boundary ... ok
test input::tests::fragmented_terminal_string_replies_are_consumed_through_the_terminator ... ok
test input::tests::graph_window_extended_commands_are_not_folded_into_terminal_keys ... ok
test input::tests::incomplete_keys_and_paste_from_before_the_first_paint_are_not_replayed ... ok
test input::tests::malformed_paste_has_no_transferable_body ... ok
test input::tests::only_live_unwrapped_control_v_is_a_clipboard_request ... ok
test input::tests::encoding_uses_the_committed_pane_modes_and_a_single_paste_request ... ok
test input::tests::oversized_paste_discards_the_entire_body_and_recovers_once ... ok
test input::tests::ordinary_cursor_and_status_reports_are_not_keys ... ok
test input::tests::real_string_reports_can_still_complete_after_activation_in_separate_reads ... ok
test input::tests::paste_is_literal_even_across_a_split_end_marker ... ok
test input::tests::tab_management_overlay_escape_and_paste_remain_distinct ... ok
test input::tests::split_malformed_extended_input_is_discarded_before_the_next_key ... ok
test input::tests::timing_out_an_activation_probe_preserves_a_split_utf8_character ... ok
test input::tests::split_sgr_uses_the_epoch_at_its_first_escape ... ok
test input::tests::waits_for_escape_and_sequences_then_routes_only_keys ... ok
test interactive::tests::cancelling_reserved_file_preserves_only_queued_normal_input ... ok
test interactive::tests::clipboard_reserves_its_position_and_releases_unused_capacity ... ok
test input::tests::stale_escape_leaves_unrecognized_string_introducers_as_typing ... ok
test interactive::tests::fixed_pane_chord_notifies_and_preserves_same_read_input ... ok
test input::tests::string_reports_keep_every_split_across_activation ... ok
test input::tests::overlong_terminal_replies_discard_their_tails_without_buffering ... ok
test interactive::tests::focus_direction_requires_a_running_workspace_view_and_unmodified_keys ... ok
test interactive::tests::fork_modal_consumes_only_a_fresh_confirm_or_cancel_and_never_pastes ... ok
test interactive::tests::git_overlay_quarantines_paste_mouse_and_preexisting_input ... ok
test interactive::tests::a_painted_stopped_tab_enables_only_local_navigation ... ok
test interactive::tests::an_unfinished_outer_paste_is_not_an_idle_input ... ok
test interactive::tests::arrangement_chord_and_replace_confirmation_require_distinct_reads ... ok
test interactive::tests::batch_keeps_first_boundary_candidates_in_order ... ok
test interactive::tests::batch_preserves_key_mouse_and_release_order_and_old_mouse_bytes ... ok
test interactive::tests::file_ack_and_rejection_release_reservation_unknown_discards_old_queue ... ok
test graphics::tests::sixel_work_limit_applies_across_images ... ok
test interactive::tests::fills_the_byte_limit_without_truncating_or_merging_pastes ... ok
test interactive::tests::graph_extended_entry_and_tag_keys_preserve_modifiers ... ok
test interactive::tests::graph_extended_printable_keys_are_local_form_input ... ok
test interactive::tests::graph_overlay_quarantines_existing_input_and_routes_paste_locally ... ok
test interactive::tests::file_chord_preserves_prior_read_and_reservation_orders_later_input ... ok
test interactive::tests::graph_window_keeps_split_paste_and_close_in_the_window_batch ... ok
test interactive::tests::history_overlay_routes_keys_and_never_pastes_into_pane ... ok
test interactive::tests::only_enabled_ready_input_routes_unmodified_tab_navigation_keys ... ok
test interactive::tests::opening_gate_discards_keys_but_keeps_quit_and_cancel ... ok
test interactive::tests::machine_open_discards_the_whole_read_and_partial_paste ... ok
test interactive::tests::ownership_switch_clears_opening_gate_and_new_input_works ... ok
test interactive::tests::machine_open_quarantines_partial_paste_and_utf8_across_reads ... ok
test interactive::tests::pane_chord_and_confirmation_batches_are_distinct ... ok
test interactive::tests::machine_picker_and_disconnected_keep_cancel_open_and_quit_local ... ok
test interactive::tests::question_form_batches_keys_and_pastes_and_drops_pre_paint_bytes ... ok
test interactive::tests::question_form_extended_text_and_edit_keys_are_delivered_without_alt_or_meta ... ok
test interactive::tests::machine_reopen_rejects_backlog_and_keeps_fresh_disconnected_controls ... ok
test interactive::tests::machine_reopen_requires_both_chord_bytes_to_be_eligible ... ok
test interactive::tests::mouse_budget_counts_in_flight_and_only_coalesces_adjacent_matching_moves ... ok
test interactive::tests::question_form_long_utf8_paste_across_reads_is_bounded ... ok
test connection::tab::graph::tests::obsolete_large_read_results_are_evicted_before_mutation_results ... ok
test interactive::tests::only_a_painted_workspace_tab_accepts_the_zoom_chord ... ok
test interactive::tests::waiting_list_uses_the_existing_hotkey_and_a_separate_input_boundary ... ok
test interactive::tests::question_form_redraw_preserves_edits_and_marks_old_decisions ... ok
test interactive::tests::question_form_stale_escape_and_split_extended_key_stay_stale ... ok
test interactive::tests::question_keys_use_the_painted_overlay_and_reject_modified_enter ... ok
test interactive::tests::queues_at_most_one_active_request_and_bounds_pending_jobs ... ok
test interactive::tests::schedule_overlay_keeps_keys_and_multiline_paste_out_of_pane ... ok
test interactive::tests::workspace_picker_consumes_only_local_keys_after_it_is_displayed ... ok
test interactive::tests::selection_pause_preserves_working_capacity_and_discards_queued_input ... ok
test interactive::tests::worktree_branch_editor_preserves_key_order_and_consumes_bracketed_paste ... ok
test interactive::tests::splits_require_a_painted_workspace_tab_and_unmodified_direction_keys ... ok
test navigation::tests::directional_neighbours_use_the_closest_matching_split_and_first_running_leaf ... ok
test navigation::tests::uses_the_split_order_and_skips_apps_in_the_current_tab ... ok
test interactive::tests::tab_management_chords_reach_fixed_and_stopped_tabs ... ok
test interactive::tests::tab_management_overlays_consume_keys_pastes_and_cancel ... ok
test projection::tests::compact_row_keys_preserve_the_exact_spelling_and_support_other_text_keys ... ok
test projection::tests::current_row_metadata_is_required_and_consistent ... ok
test projection::tests::browse_geometry_uses_same_rows_for_hits_and_graphics ... ok
test projection::tests::an_already_classified_frame_still_checks_its_tag_and_complete_transaction ... ok
test projection::tests::decodes_the_event_independently_of_order_without_relaxing_the_object_format ... ok
test projection::tests::native_trailing_tab_is_trimmed_for_copy_search_and_line_end ... ok
test projection::tests::preserves_combining_marks_on_a_producer_tab_and_rejects_extra_base_glyphs ... ok
test projection::tests::rejects_wrong_run_incomplete_and_unsafe_rows_before_publishing ... ok
test projection::tests::invalid_or_missing_graphics_does_not_discard_text_commit ... ok
test projection::tests::graphics_plan_requires_complete_visible_cells_and_preserves_wide_text ... ok
test projection::tests::search_repeats_in_both_directions_and_wraps ... ok
test projection::tests::graphics_browse_horizontal_clip_uses_source_and_destination_columns ... ok
test projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe ... ok
test projection::tests::metadata_exhaustion_keeps_text_and_later_graphics_recover ... ok
test projection::tests::invalid_reused_width_and_repeated_keys_leave_the_previous_snapshot_available ... ok
test projection::tests::selection_rejects_changed_intermediate_row_and_clamps_top_after_resize ... ok
test projection::tests::copy_distinguishes_padding_real_space_and_combining_glyphs ... ok
test projection::tests::graphics_plan_uses_active_buffer_and_excludes_history ... ok
test projection::tests::missing_graphics_clears_previously_drawable_image ... ok
test projection::tests::search_wraps_back_to_a_single_match ... ok
test projection::tests::tab_pane_paints_only_its_assigned_cells_and_clips_a_wide_edge ... ok
test projection::tests::tab_cursor_maps_into_the_visible_region_and_respects_hidden_or_clipped_cells ... ok
test projection::tests::uses_the_active_buffer_and_keeps_the_cursor_in_a_short_viewport ... ok
test tab_layout::tests::splits_nested_axes_with_the_existing_rounding_and_keeps_one_global_header ... ok
test tab_layout::tests::zoom_uses_the_entire_grid_and_tiny_regions_never_underflow ... ok
test tty::tests::an_incomplete_cursor_reply_does_not_consume_the_quit_prefix ... ok
test tty::tests::capability_evidence_is_bounded_and_exact ... ok
test projection::tests::scrollback_selection_copy_wrap_unicode_search_and_stale_keys ... ok
test tty::tests::aborted_frame_ledger_retains_only_targeted_cleanup ... ok
test projection::tests::native_commit_ignores_optional_graphics_and_paints_text ... ok
test tty::tests::image_candidates_require_explicit_sixel_and_no_multiplexer ... ok
test tty::tests::kitty_probe_is_a_decodable_png ... ok
test tty::tests::mode_queries_ignore_partial_and_unrelated_input ... ok
test projection::tests::commits_current_producer_rows_and_reuses_only_referenced_delta_rows ... ok
test tty::tests::osc_copy_survives_caller_cancellation_before_restore ... ok
test tty::tests::mouse_lease_restores_exclusive_tracking_and_encoding ... ok
test tty::tests::mouse_replies_keep_unsupported_and_permanent_states_distinct ... ok
test view::tab::agent_fork::branch::tests::branch_editing_preserves_unicode_boundaries_and_rejects_invalid_pastes ... ok
test tty::tests::contradictory_mouse_replies_fall_back_or_roll_back ... ok
test projection::tests::unchanged_graphics_reuses_current_asset_and_bad_png_keeps_only_marker ... ok
test view::tab::agent_fork::notice::tests::notice_result_and_reason_precede_the_long_checkout_path ... ok
test view::tab::file_transfer::tests::confirmation_is_one_fresh_unmodified_key ... ok
test view::tab::file_transfer::tests::editor_add_delete_and_inspect_boundaries ... ok
test view::tab::agent_fork::tests::leaving_before_a_fork_result_is_drawn_preserves_the_receipt ... ok
test view::tab::file_transfer::tests::paste_keeps_complete_ordered_paths_and_quotes ... ok
test view::tab::agent_fork::worktree::tests::path_on_exit_is_escaped_and_branch_view_does_not_split_a_character ... ok
test view::tab::file_transfer::tests::sent_prefix_alone_gets_ack_or_unknown ... ok
test view::tab::file_transfer::tests::remote_hold_is_remaining_time_and_never_zero_or_late ... ok
test view::tab::file_transfer::tests::target_identity_allows_new_buffer_but_not_new_run_or_socket ... ok
test view::tab::git::tests::changing_mode_or_back_invalidates_all_older_reads ... ok
test view::tab::git::tests::distinct_same_path_rows_and_navigation_are_preserved ... ok
test view::tab::git::tests::history_pan_and_selection_survive_a_diff_round_trip ... ok
test view::tab::git::tests::local_project_invalidation_keeps_diff_back_then_close_and_notice ... ok
test view::tab::git::tests::diff_scroll_and_control_characters_are_safe ... ok
test view::tab::git::tests::remote_git_heading_identifies_the_selected_machine ... ok
test view::tab::git::tests::enter_then_escape_in_one_batch_clears_unsent_read ... ok
test view::tab::git::tests::repository_disappearance_clears_all_cached_content ... ok
test view::tab::git::tests::switching_diff_never_displays_previous_patch_while_loading ... ok
test file_source::tests::host_poll_reply_retains_partial_header_and_body_across_cancellation ... ok
test view::tab::git::tests::remote_refresh_keeps_the_same_diff_on_ordinary_failure_and_invalidates_on_owner_loss ... ok
test view::tab::graph::connection_render_tests::both_link_and_fork_connect_to_the_correct_side_after_nodes_are_drawn ... ok
test view::tab::graph::connection_render_tests::visible_node_text_keeps_child_counts_and_distinguishes_apps ... ok
test view::tab::graph::connection_render_tests::vertically_separated_nodes_keep_both_routes_visible_in_final_cells ... ok
test view::tab::graph::forms::tests::add_requires_separate_review_and_freezes_payload ... ok
test view::tab::graph::forms::tests::escape_during_add_closes_without_losing_payload_or_late_receipt ... ok
test view::tab::graph::forms::tests::late_update_reply_does_not_fence_current_form_input ... ok
test view::tab::graph::forms::tests::paste_only_edits_text_and_narrow_output_filters_controls ... ok
test view::tab::graph::forms::tests::conflict_reads_again_and_preserves_draft_without_resending ... ok
test view::tab::graph::forms::tests::review_transition_fences_the_tail_of_a_single_batch ... ok
test view::tab::graph::forms::tests::app_only_tabs_remain_targets_but_apps_never_become_endpoint_choices ... ok
test view::tab::graph::forms::tests::unknown_never_continues_and_partial_requires_explicit_action ... ok
test view::tab::graph::layout::tests::labels_strip_terminal_and_direction_controls_and_clip_wide_characters ... ok
test view::tab::graph::layout::tests::node_and_background_drags_survive_own_redraw_and_never_click_after_motion ... ok
test view::tab::graph::forms::tests::stale_graph_cannot_confirm_mutation ... ok
test view::tab::graph::layout::tests::resize_invalidates_gesture_and_extreme_segments_are_clipped ... ok
test view::tab::graph::forms::tests::text_cursor_edits_unicode_without_executing_pasted_enter ... ok
test view::tab::graph::window::tests::queued_mouse_requires_a_sent_press_and_current_generation ... ok
test view::tab::history::tests::changed_project_cannot_be_restored_by_changing_it_back ... ok
test view::tab::graph::tests::ids_names_keyboard_and_narrow_screen_are_visible_without_control_injection ... ok
test view::tab::history::tests::child_focus_then_explicit_return_to_original_is_not_overwritten ... ok
test view::tab::history::tests::focus_change_then_return_invalidates_the_original_selection ... ok
test view::tab::history::tests::display_treats_session_fields_as_text ... ok
test view::tab::history::tests::narrow_view_keeps_selected_title_path_tail_and_utc_time ... ok
test view::tab::history::tests::path_pages_distinguish_equal_tails_and_return_to_tail ... ok
test view::tab::graph::window::tests::mouse_coordinates_are_limited_to_the_window_and_exclude_history ... ok
test view::tab::inbox::tests::missing_and_future_occurrence_are_unknown ... ok
test view::tab::history::tests::selection_is_cleared_after_connection_failure ... ok
test view::tab::inbox::tests::identity_reconciliation_retains_selection_across_reordering ... ok
test view::tab::inbox::tests::details_extend_collisions_ignore_duplicates_and_obey_width ... ok
test view::tab::inbox::tests::moved_or_replaced_row_clears_selection_without_auto_selecting_another ... ok
test view::tab::inbox::tests::strips_terminal_controls_and_bidi_but_keeps_unicode ... ok
test projection::tests::enforces_frame_transaction_and_combined_retention_limits ... ok
test connection::git::tests::unsupported_remote_starts_no_git_or_status_or_project_connection ... ok
test connection::machine::tests::remote_legacy_http_rejects_before_connecting_to_a ... ok
test view::tab::agent_fork::tests::exiting_retires_the_notice_before_waiting_for_the_clipboard ... ok
test tty::tests::mouse_mismatched_verification_rolls_back_and_checks_previous_modes ... ok
test tty::tests::resize_reports_inside_a_paste_started_before_capability_are_ignored ... ok
test tty::tests::mouse_permanent_conflict_never_changes_the_terminal ... ok
test view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key ... ok
test projection::tests::large_wire_with_many_valid_spans_draws_within_metadata_budget ... ok
test projection::tests::selection_limit_does_not_allow_a_partial_copy ... ok
test connection::pane_arrangement::tests::http_sends_once_and_preserves_grant ... ok
test tty::tests::resize_discards_stale_replies_even_if_grid_returns_and_timeout_is_final ... ok
test tty::tests::pane_image_candidates_respect_other_panes_ownership ... ok
test view::tab::machine::ownership_tests::real_viewer_quarantines_the_whole_browse_boundary_read ... ok
test view::tab::machine::ownership_tests::file_returning_reserves_only_after_restored_frame_ack_and_starts_recheck ... ok
test view::tab::machine::ownership_tests::arrangement_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::ownership_tests::real_viewer_rail_drag_clamps_outside_and_does_not_mix_gestures ... ok
test view::tab::machine::ownership_tests::remote_git_capability_gates_open_before_input_is_suspended ... ok
test view::tab::machine::ownership_tests::managed_child_requires_exact_new_run_and_layout_before_display ... ok
test view::tab::machine::ownership_tests::overlay_return_republishes_current_owner_and_file_chord_reopens_after_input ... ok
test view::tab::machine::ownership_tests::tab_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::ownership_tests::redisplaying_same_tab_keeps_tab_return_but_changing_scope_clears_it ... ok
test view::tab::machine::ownership_tests::remote_unsupported_git_keeps_same_read_keys_for_the_current_pane ... ok
test view::tab::machine::ownership_tests::workspace_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::tests::catalog_failure_keeps_local_and_reconnect_distinguishes_offline_from_changed ... ok
test view::tab::machine::ownership_tests::transfer_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::tests::picker_transport_keeps_live_restorable_and_preserves_disconnected_reason ... ok
test view::tab::machine::tests::same_target_from_another_realm_is_not_the_same_clipboard_owner ... ok
test view::tab::machine::tests::unauthorized_while_picking_overrides_live_and_cancel_does_not_restore ... ok
test view::tab::pane_arrangement::tests::frame_identifies_source_peer_edge_and_scrolls_to_last_of_64 ... ok
test view::tab::machine::ownership_tests::file_chunk_and_credit_events_only_write_when_heading_changes ... ok
test view::tab::machine::tests::cancelled_candidate_keeps_disconnected_origin_reason_and_target ... ok
test view::tab::pane_arrangement::tests::phase_transition_drops_same_read_and_replace_requires_single_y ... ok
test view::tab::pane_arrangement::tests::ratio_uses_nearest_axis_and_draft ... ok
test view::tab::pane_arrangement::tests::replace_n_cancels_even_when_read_contains_other_keys ... ok
test view::tab::machine::tests::list_follows_cursor_and_filters_control_characters ... ok
test view::tab::machine::ownership_tests::workspace_management_start_quarantines_same_read ... ok
test view::tab::pane_management::tests::close_accepts_only_a_distinct_physical_y_read ... ok
test view::tab::pane_transfer::tests::confirmation_requires_one_fresh_key_and_rejects_paste ... ok
test view::tab::pane_transfer::tests::five_rows_show_identity_before_long_names_and_cancel_survives_small_size ... ok
test view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys ... ok
test view::tab::pane_transfer::tests::kind_transition_discards_tail_and_collision_ids_extend ... ok
test view::tab::questions::form::tests::empty_optional_text_is_omitted_without_dropping_empty_edit_or_showing_condition ... ok
test view::tab::pane_transfer::tests::colliding_ids_show_enlarge_and_block_confirmation_but_allow_cancel ... ok
test view::tab::machine::ownership_tests::file_reply_wakes_its_own_lane_and_unowned_reply_is_rejected ... ok
test view::tab::questions::form::tests::focused_choice_rank_and_table_rows_follow_keyboard ... ok
test view::tab::questions::form::tests::optional_empty_multi_is_omitted_and_blank_other_is_rejected ... ok
test view::tab::questions::form::tests::long_text_cursor_is_visible_after_edit_and_manual_scroll ... ok
test view::tab::questions::form::tests::oversize_paste_does_not_modify_draft_and_sets_error ... ok
test view::tab::questions::form::tests::same_read_edits_keep_draft_and_discard_decisions_without_validation ... ok
test view::tab::questions::form::tests::form_view_handles_conditions_other_comments_rank_table_and_paste ... ok
test view::tab::questions::form::tests::tiny_terminal_and_resize_preserve_draft_and_focus ... ok
test view::tab::questions::tests::question_text_wraps_to_cells_and_only_prints_text ... ok
test view::tab::schedule::tests::delete_confirmation_is_bound_to_selected_id ... ok
test view::tab::machine::ownership_tests::real_viewer_cursor_respects_the_shared_body_and_rail ... ok
test view::tab::schedule::tests::multiline_body_wraps_and_keeps_the_cursor_line_visible ... ok
test view::tab::tab_management::draft::tests::unicode_editing_rejects_whole_invalid_insert ... ok
test view::tab::schedule::tests::delayed_save_and_other_operations_do_not_close_a_new_draft ... ok
test view::tab::schedule::tests::multiline_paste_and_escape_are_local_to_edit ... ok
test view::tab::schedule::tests::save_reply_cannot_close_a_draft_changed_while_saving ... ok
test view::tab::tab_management::tests::confirmation_is_explicit_and_labels_cannot_inject_terminal_commands ... ok
test view::tab::tests::ack_waits_for_the_cursor_tail_of_the_same_frame ... ok
test view::tab::machine::ownership_tests::unsupported_workspace_management_keeps_same_read_keys ... ok
test view::tab::scrollback::tests::owner_distinguishes_realm_socket_scope_run_and_buffer ... ok
test view::tab::tests::graphics_frame_failure_or_signal_never_acknowledges ... ok
test view::tab::tests::history_admission_rejects_queued_run_events ... ok
test view::tab::waiting::tests::same_rank_cannot_select_a_different_live_notice ... ok
test view::tab::tests::frame_queue_allows_another_pane_but_rejects_same_owner_or_pause ... ok
test view::tab::workspace_management::tests::confirmation_shows_impact_and_sanitizes_label ... ok
test view::tests::an_expired_projection_is_ready_before_the_timer_driver_ticks ... ok
test view::tests::heading_marks_use_the_filtered_visible_width ... ok
test view::tests::pre_ack_rejects_queued_and_unexpected_frames_before_following_invalidation ... ok
test view::tab::workspace_management::tests::workspace_return_is_scoped_to_the_child_and_focus_races_fail ... ok
test view::tests::resize_during_ack_waits_for_the_same_send_once ... ok
test tty::tests::mouse_interrupted_setting_keeps_restoration_ledger ... ok
test view::tab::machine::ownership_tests::real_viewer_discards_browse_when_the_same_run_changes_buffer ... ok
test view::tab::machine::ownership_tests::real_viewer_preserves_same_read_key_and_mouse_order ... ok
test view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input ... ok
test view::tab::machine::ownership_tests::failed_remote_source_cancels_old_stage_and_keeps_normal_input_usable ... ok
test view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output ... ok
test projection::tests::copy_and_search_stop_at_their_independent_budgets ... ok
test tty::tests::mouse_unanswered_queries_do_not_start_a_lease ... ok
test tty::tests::osc_zero_byte_write_is_not_sent ... ok
test view::tab::tests::graphics_frame_writes_the_tty_tail_before_acknowledging ... ok
test tty::tests::osc_partial_write_is_unknown_and_terminates_the_string ... ok
test tty::tests::restores_the_actual_tty_after_a_blocked_draw ... ok

test result: ok. 346 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.50s


```

### t2-t3-negative-reopen-v5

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
   --> crates/tui/src/connection/tab.rs:895:19
    |
859 | impl TabConnection {
    | ------------------ method in this implementation
...
895 |     pub(crate) fn observes_questions(&self) -> bool {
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

warning: `sodashitsu-tui` (lib test) generated 12 warnings
    Finished `release` profile [optimized] target(s) in 48.32s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/a5c47deeab1c1069/out/sodashitsu_tui-a5c47deeab1c1069)

running 1 test

thread 'view::tab::machine::ownership_tests::overlay_return_republishes_current_owner_and_file_chord_reopens_after_input' (2593332) panicked at crates/tui/src/view/tab/machine/ownership_tests.rs:2465:5:
assertion `left == right` failed
  left: None
 right: Some(Owner { realm: None, connection_epoch: 8f263af6-edd1-4752-8a17-86169a7d343a, scope: TabScope { workspace: f81b8bbb-9d9b-4301-b8c8-a10b771bf255, tab: c87157d9-7be0-43be-a31e-50239dc4ee4d }, target: Target { pane_id: 78bfa4a8-6c0f-4ed4-b770-263eb629c1a9, run_id: c6df2355-c8f8-4a6a-a889-b77761fbe910 }, buffer: Normal })
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test view::tab::machine::ownership_tests::overlay_return_republishes_current_owner_and_file_chord_reopens_after_input ... FAILED

failures:

failures:
    view::tab::machine::ownership_tests::overlay_return_republishes_current_owner_and_file_chord_reopens_after_input

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 345 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`

```

### t2-t3-fixed-same-exact-v5

```text

running 1 test
test view::tab::machine::ownership_tests::overlay_return_republishes_current_owner_and_file_chord_reopens_after_input ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 345 filtered out; finished in 0.05s


```

### t2-t3-fixed-same-all-v5

```text

running 346 tests
test clipboard::tests::builds_the_wayland_commands_from_fixed_arguments ... ok
test clipboard::tests::chooses_the_supported_mime_in_preference_order ... ok
test clipboard::tests::requires_one_named_seat_from_the_compositor ... ok
test clipboard::tests::selects_the_declared_local_session_and_excludes_ssh_and_wsl ... ok
test connection::clipboard::tests::accepts_only_a_bounded_absolute_image_path_in_the_uploaded_format ... ok
test connection::dropped_file::tests::commit_receipt_loss_and_auth_change_keep_save_uncertain ... ok
test connection::dropped_file::tests::lane_bounds_inflight_chunks_and_cancel ... ok
test connection::dropped_file::tests::body_reports_premature_source_close_and_requires_credit ... ok
test connection::dropped_file::tests::retired_ids_are_consumed_without_reopening_lane_and_offsets_are_exact ... ok
test connection::dropped_file::tests::saved_path_requires_current_managed_directory_and_safe_name ... ok
test connection::git::tests::run_identity_and_unavailable_errors_fail_closed ... ok
test connection::git::tests::scoped_errors_distinguish_confirmed_loss_from_unavailable ... ok
test connection::git::tests::post_rejects_invalid_content_type_and_declared_oversize ... ok
test connection::git::tests::four_public_git_reads_send_scoped_correlated_bodies ... ok
test connection::git::tests::scoped_git_routes_pin_physical_connection_and_keep_body ... ok
test connection::git::tests::scoped_status_checks_run_and_pane_identity ... ok
test connection::git::tests::envelopes_and_payloads_are_correlated_and_bounded ... ok
test connection::git::tests::scoped_post_preserves_error_codes_and_bounds_streamed_body ... ok
test connection::machine::tests::catalog_rejects_duplicate_rows_and_noncanonical_ids ... ok
test connection::machine::tests::only_enabled_online_rows_produce_expected_physical_binding ... ok
test connection::machine::tests::owned_http_body_limit_and_cancel_drop_the_unix_stream ... ok
test connection::pane_arrangement::tests::begin_checks_owner_and_stopped_selection_with_other_live_run ... ok
test connection::machine::tests::scope_rejects_each_changed_identity_and_invalid_capabilities ... ok
test connection::pane_arrangement::tests::rejects_wrong_status_operation_and_unsorted_runs ... ok
test connection::pane_transfer::tests::malformed_and_wrong_operation_are_unknown ... ok
test connection::pane_transfer::tests::begun_rejects_duplicate_workspaces_and_long_labels ... ok
test connection::git::tests::status_404_is_not_a_stopped_pane_and_cancel_drops_the_socket ... ok
test connection::pane_arrangement::tests::http_accepts_large_valid_reply_and_rejects_above_128k ... ok
test connection::schedules::tests::only_a_valid_current_error_is_an_explicit_rejection ... ok
test connection::schedules::tests::revisions_reject_stale_snapshots_but_new_connections_start_fresh ... ok
test connection::pane_arrangement::tests::prepare_checks_runs_no_change_and_replace_hidden_live ... ok
test connection::tab::graph::tests::late_older_attempt_or_phase_cannot_replace_confirmed_receipt ... ok
test connection::pane_management::tests::strict_status_shape_operation_and_timeout_classification ... ok
test connection::pane_management::tests::before_requires_the_original_layout_selection_and_runs ... ok
test connection::tab::graph::tests::watch_coalesces_and_discards_a_read_older_than_the_notification ... ok
test connection::tab::inbox::sort_tests::occurred_time_descending_then_uuid_and_unknown_last ... ok
test connection::tab::questions::tests::changes_during_a_read_refresh_the_list_before_presenting ... ok
test connection::tab::graph::tests::timed_out_form_request_still_drains_its_late_reply ... ok
test connection::pane_transfer::tests::prepared_binds_owner_destination_reserved_and_selected_run ... ok
test connection::tab::questions::tests::invalid_input_retains_current_question_and_unknown_outcome_clears_it ... ok
test connection::tab::inbox::tests::closing_pending_then_reopening_ignores_both_old_replies_and_old_events ... ok
test connection::tab::inbox::tests::malformed_initial_and_active_events_are_not_empty_success ... ok
test connection::tab::questions::tests::current_id_and_origin_are_required_and_response_is_sent_once ... ok
test connection::tab::tests::input_requires_the_acknowledged_target_and_run ... ok
test connection::tab::tests::label_metadata_does_not_change_selection_proof ... ok
test connection::tab::inbox::tests::unsubscribe_ack_requires_exact_matching_watch_and_a_success_result ... ok
test connection::tab::tests::one_packet_header_borrows_event_and_identity_without_choosing_a_frame_target_early ... ok
test connection::tab::tests::pane_candidate_does_not_replace_original_run_proof ... ok
test connection::tab::questions::tests::replies_with_presentation_and_repeated_list_ids_are_rejected ... ok
test connection::tab::tests::restore_empty_and_changed_run_require_explicit_selection ... ok
test clipboard::tests::reaps_a_real_helper_before_returning_from_cancel ... ok
test connection::tab::waiting::decisions::tests::an_explicit_failure_waits_for_a_read_and_a_replacement_can_stay_blocked ... ok
test connection::tab::waiting::tests::labels_cover_all_workspaces_and_track_membership_changes ... ok
test connection::tab::waiting::decisions::tests::receipt_and_publication_must_both_arrive_in_either_order ... ok
test connection::tab::tests::tab_selection_uses_the_current_workspaces_order_and_wraps ... ok
test connection::tab::waiting::tests::waiting_subscribes_once_and_ignores_another_watch_and_older_snapshots ... ok
test connection::tests::response_requires_the_current_request_and_does_not_print_peer_messages ... ok
test connection::tab::tests::workspace_choices_use_the_rendered_order_and_keep_the_shown_identity ... ok
test connection::tab::tests::input_and_control_replies_do_not_consume_one_another ... ok
test connection::tab::tests::retired_file_reply_does_not_steal_input_or_frames_on_real_socket ... ok
test connection::tab::tests::an_exact_terminal_is_located_in_its_workspace_even_when_not_active ... ok
test connection::tab::waiting::decisions::tests::an_early_snapshot_after_timeout_cannot_release_the_write ... ok
test connection::tab_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::tab_management::tests::response_requires_status_and_operation_to_match ... ok
test connection::pane_management::tests::real_pane_http_preserves_grant_and_nullable_and_bounds_response ... ok
test connection::schedules::tests::timestamps_preserve_original_and_resolve_offsets_and_dst ... ok
test connection::tests::endpoint_accepts_only_a_numeric_loopback_origin_with_a_port ... ok
test connection::workspace_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::tab::tests::unrelated_tabs_do_not_rebind_the_selected_geometry ... ok
test file_source::tests::framed_protocol_handles_short_reads_and_limits ... ok
test connection::tab::tests::arrangement_candidate_can_verify_before_paint_without_replacing_expected_run ... ok
test connection::tests::input_reply_requires_the_exact_request_and_accepted_bytes ... ok
test graphics::tests::charges_are_shared_and_released_with_last_owner ... ok
test graphics::tests::kitty_chunks_are_bounded_and_place_below_text ... ok
test file_source::tests::invalid_start_does_not_occupy_source_slot ... ok
test graphics::tests::ancillary_and_indexed_transparency_are_decoded_without_metadata ... ok
test connection::workspace_management::tests::strict_context_and_result_classification ... ok
test input::scrollback::tests::sgr_is_bounded_and_retains_epoch ... ok
test input::tests::a_local_prefix_has_a_deadline_even_without_another_key ... ok
test graphics::tests::sixel_respects_pixel_bounds_and_transparency ... ok
test input::tests::a_split_paste_opener_or_utf8_key_is_unfinished_input ... ok
test connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit ... ok
test input::tests::all_lowercase_bracket_text_survives_a_stale_escape_probe ... ok
test input::tests::an_ambiguous_escape_probe_does_not_consume_new_bracket_text ... ok
test input::tests::an_incomplete_csi_from_before_activation_keeps_later_plain_text ... ok
test file_source::tests::source_recheck_rejects_change_and_non_regular ... ok
test graphics::tests::sixel_work_limit_applies_across_images ... ok
test input::tests::an_oversized_unconfirmed_string_releases_the_ordinary_bytes ... ok
test input::tests::an_unconfirmed_control_probe_releases_new_typing_and_keeps_local_quit ... ok
test file_source::tests::source_pins_inode_and_checks_empty_and_last_block ... ok
test graphics::tests::png_decode_rejects_trailing_bytes_and_preserves_alpha ... ok
test input::tests::committed_text_control_keys_and_utf8_survive_split_reads ... ok
test input::scrollback::tests::encodes_only_supported_tracking_and_coordinate_ranges ... ok
test input::tests::cycles_only_for_active_prefix_keys_and_discards_a_started_old_paste ... ok
test input::tests::another_typing_fragment_cannot_extend_the_ambiguous_control_deadline ... ok
test input::tests::even_the_two_byte_csi_introducer_can_hold_a_late_reply ... ok
test input::tests::delayed_paste_keeps_the_original_eligibility_and_its_body_boundary ... ok
test input::tests::extended_characters_drop_invalid_formats_and_do_not_copy_response_bytes ... ok
test input::tests::each_partial_paste_start_remains_blocked_at_activation_even_after_timeout ... ok
test input::tests::fragmented_terminal_string_replies_are_consumed_through_the_terminator ... ok
test input::tests::graph_window_extended_commands_are_not_folded_into_terminal_keys ... ok
test input::tests::encoding_uses_the_committed_pane_modes_and_a_single_paste_request ... ok
test input::tests::incomplete_keys_and_paste_from_before_the_first_paint_are_not_replayed ... ok
test input::tests::malformed_paste_has_no_transferable_body ... ok
test input::tests::overlong_terminal_replies_discard_their_tails_without_buffering ... ok
test input::tests::extended_characters_use_ordinary_terminal_bytes_at_every_split ... ok
test input::tests::extended_local_chords_use_the_original_modifiers_and_input_boundary ... ok
test input::tests::oversized_paste_discards_the_entire_body_and_recovers_once ... ok
test input::tests::delayed_reports_never_turn_into_pane_keys ... ok
test input::tests::paste_is_literal_even_across_a_split_end_marker ... ok
test input::tests::real_string_reports_can_still_complete_after_activation_in_separate_reads ... ok
test input::tests::extended_characters_started_before_activation_are_discarded_as_units ... ok
test input::tests::stale_escape_leaves_unrecognized_string_introducers_as_typing ... ok
test input::tests::ordinary_cursor_and_status_reports_are_not_keys ... ok
test input::tests::tab_management_overlay_escape_and_paste_remain_distinct ... ok
test input::tests::string_reports_keep_every_split_across_activation ... ok
test input::tests::only_live_unwrapped_control_v_is_a_clipboard_request ... ok
test input::tests::timing_out_an_activation_probe_preserves_a_split_utf8_character ... ok
test input::tests::split_malformed_extended_input_is_discarded_before_the_next_key ... ok
test input::tests::waits_for_escape_and_sequences_then_routes_only_keys ... ok
test interactive::tests::batch_keeps_first_boundary_candidates_in_order ... ok
test input::tests::split_sgr_uses_the_epoch_at_its_first_escape ... ok
test interactive::tests::focus_direction_requires_a_running_workspace_view_and_unmodified_keys ... ok
test interactive::tests::fork_modal_consumes_only_a_fresh_confirm_or_cancel_and_never_pastes ... ok
test interactive::tests::a_painted_stopped_tab_enables_only_local_navigation ... ok
test interactive::tests::an_unfinished_outer_paste_is_not_an_idle_input ... ok
test interactive::tests::batch_preserves_key_mouse_and_release_order_and_old_mouse_bytes ... ok
test interactive::tests::cancelling_reserved_file_preserves_only_queued_normal_input ... ok
test interactive::tests::clipboard_reserves_its_position_and_releases_unused_capacity ... ok
test interactive::tests::file_ack_and_rejection_release_reservation_unknown_discards_old_queue ... ok
test interactive::tests::file_chord_preserves_prior_read_and_reservation_orders_later_input ... ok
test interactive::tests::fills_the_byte_limit_without_truncating_or_merging_pastes ... ok
test interactive::tests::fixed_pane_chord_notifies_and_preserves_same_read_input ... ok
test interactive::tests::arrangement_chord_and_replace_confirmation_require_distinct_reads ... ok
test interactive::tests::graph_overlay_quarantines_existing_input_and_routes_paste_locally ... ok
test interactive::tests::graph_extended_entry_and_tag_keys_preserve_modifiers ... ok
test interactive::tests::machine_reopen_requires_both_chord_bytes_to_be_eligible ... ok
test interactive::tests::graph_extended_printable_keys_are_local_form_input ... ok
test interactive::tests::git_overlay_quarantines_paste_mouse_and_preexisting_input ... ok
test interactive::tests::only_enabled_ready_input_routes_unmodified_tab_navigation_keys ... ok
test interactive::tests::graph_window_keeps_split_paste_and_close_in_the_window_batch ... ok
test interactive::tests::opening_gate_discards_keys_but_keeps_quit_and_cancel ... ok
test interactive::tests::ownership_switch_clears_opening_gate_and_new_input_works ... ok
test interactive::tests::history_overlay_routes_keys_and_never_pastes_into_pane ... ok
test interactive::tests::pane_chord_and_confirmation_batches_are_distinct ... ok
test interactive::tests::machine_open_discards_the_whole_read_and_partial_paste ... ok
test interactive::tests::question_form_batches_keys_and_pastes_and_drops_pre_paint_bytes ... ok
test interactive::tests::machine_open_quarantines_partial_paste_and_utf8_across_reads ... ok
test interactive::tests::machine_picker_and_disconnected_keep_cancel_open_and_quit_local ... ok
test interactive::tests::question_form_extended_text_and_edit_keys_are_delivered_without_alt_or_meta ... ok
test interactive::tests::machine_reopen_rejects_backlog_and_keeps_fresh_disconnected_controls ... ok
test interactive::tests::question_form_redraw_preserves_edits_and_marks_old_decisions ... ok
test interactive::tests::mouse_budget_counts_in_flight_and_only_coalesces_adjacent_matching_moves ... ok
test interactive::tests::only_a_painted_workspace_tab_accepts_the_zoom_chord ... ok
test interactive::tests::question_form_stale_escape_and_split_extended_key_stay_stale ... ok
test interactive::tests::question_form_long_utf8_paste_across_reads_is_bounded ... ok
test connection::tab::graph::tests::obsolete_large_read_results_are_evicted_before_mutation_results ... ok
test interactive::tests::workspace_picker_consumes_only_local_keys_after_it_is_displayed ... ok
test interactive::tests::question_keys_use_the_painted_overlay_and_reject_modified_enter ... ok
test interactive::tests::worktree_branch_editor_preserves_key_order_and_consumes_bracketed_paste ... ok
test interactive::tests::queues_at_most_one_active_request_and_bounds_pending_jobs ... ok
test interactive::tests::schedule_overlay_keeps_keys_and_multiline_paste_out_of_pane ... ok
test navigation::tests::directional_neighbours_use_the_closest_matching_split_and_first_running_leaf ... ok
test interactive::tests::selection_pause_preserves_working_capacity_and_discards_queued_input ... ok
test interactive::tests::splits_require_a_painted_workspace_tab_and_unmodified_direction_keys ... ok
test navigation::tests::uses_the_split_order_and_skips_apps_in_the_current_tab ... ok
test interactive::tests::tab_management_chords_reach_fixed_and_stopped_tabs ... ok
test interactive::tests::tab_management_overlays_consume_keys_pastes_and_cancel ... ok
test interactive::tests::waiting_list_uses_the_existing_hotkey_and_a_separate_input_boundary ... ok
test projection::tests::compact_row_keys_preserve_the_exact_spelling_and_support_other_text_keys ... ok
test projection::tests::browse_geometry_uses_same_rows_for_hits_and_graphics ... ok
test projection::tests::graphics_browse_horizontal_clip_uses_source_and_destination_columns ... ok
test projection::tests::an_already_classified_frame_still_checks_its_tag_and_complete_transaction ... ok
test projection::tests::current_row_metadata_is_required_and_consistent ... ok
test projection::tests::commits_current_producer_rows_and_reuses_only_referenced_delta_rows ... ok
test projection::tests::graphics_plan_requires_complete_visible_cells_and_preserves_wide_text ... ok
test projection::tests::native_trailing_tab_is_trimmed_for_copy_search_and_line_end ... ok
test projection::tests::missing_graphics_clears_previously_drawable_image ... ok
test projection::tests::copy_distinguishes_padding_real_space_and_combining_glyphs ... ok
test projection::tests::rejects_wrong_run_incomplete_and_unsafe_rows_before_publishing ... ok
test projection::tests::decodes_the_event_independently_of_order_without_relaxing_the_object_format ... ok
test projection::tests::metadata_exhaustion_keeps_text_and_later_graphics_recover ... ok
test projection::tests::tab_cursor_maps_into_the_visible_region_and_respects_hidden_or_clipped_cells ... ok
test projection::tests::native_commit_ignores_optional_graphics_and_paints_text ... ok
test projection::tests::preserves_combining_marks_on_a_producer_tab_and_rejects_extra_base_glyphs ... ok
test projection::tests::selection_rejects_changed_intermediate_row_and_clamps_top_after_resize ... ok
test projection::tests::graphics_plan_uses_active_buffer_and_excludes_history ... ok
test projection::tests::tab_pane_paints_only_its_assigned_cells_and_clips_a_wide_edge ... ok
test projection::tests::search_wraps_back_to_a_single_match ... ok
test tab_layout::tests::splits_nested_axes_with_the_existing_rounding_and_keeps_one_global_header ... ok
test tab_layout::tests::zoom_uses_the_entire_grid_and_tiny_regions_never_underflow ... ok
test projection::tests::uses_the_active_buffer_and_keeps_the_cursor_in_a_short_viewport ... ok
test projection::tests::invalid_or_missing_graphics_does_not_discard_text_commit ... ok
test tty::tests::an_incomplete_cursor_reply_does_not_consume_the_quit_prefix ... ok
test tty::tests::capability_evidence_is_bounded_and_exact ... ok
test tty::tests::aborted_frame_ledger_retains_only_targeted_cleanup ... ok
test projection::tests::search_repeats_in_both_directions_and_wraps ... ok
test projection::tests::unchanged_graphics_reuses_current_asset_and_bad_png_keeps_only_marker ... ok
test tty::tests::kitty_probe_is_a_decodable_png ... ok
test tty::tests::mode_queries_ignore_partial_and_unrelated_input ... ok
test tty::tests::image_candidates_require_explicit_sixel_and_no_multiplexer ... ok
test projection::tests::scrollback_selection_copy_wrap_unicode_search_and_stale_keys ... ok
test tty::tests::mouse_replies_keep_unsupported_and_permanent_states_distinct ... ok
test tty::tests::contradictory_mouse_replies_fall_back_or_roll_back ... ok
test tty::tests::mouse_permanent_conflict_never_changes_the_terminal ... ok
test projection::tests::invalid_reused_width_and_repeated_keys_leave_the_previous_snapshot_available ... ok
test tty::tests::mouse_lease_restores_exclusive_tracking_and_encoding ... ok
test tty::tests::mouse_mismatched_verification_rolls_back_and_checks_previous_modes ... ok
test tty::tests::osc_copy_survives_caller_cancellation_before_restore ... ok
test tty::tests::pane_image_candidates_respect_other_panes_ownership ... ok
test tty::tests::resize_reports_inside_a_paste_started_before_capability_are_ignored ... ok
test view::tab::agent_fork::branch::tests::branch_editing_preserves_unicode_boundaries_and_rejects_invalid_pastes ... ok
test view::tab::agent_fork::tests::exiting_retires_the_notice_before_waiting_for_the_clipboard ... ok
test view::tab::agent_fork::tests::leaving_before_a_fork_result_is_drawn_preserves_the_receipt ... ok
test view::tab::agent_fork::worktree::tests::path_on_exit_is_escaped_and_branch_view_does_not_split_a_character ... ok
test view::tab::agent_fork::notice::tests::notice_result_and_reason_precede_the_long_checkout_path ... ok
test view::tab::file_transfer::tests::confirmation_is_one_fresh_unmodified_key ... ok
test view::tab::file_transfer::tests::editor_add_delete_and_inspect_boundaries ... ok
test view::tab::file_transfer::tests::paste_keeps_complete_ordered_paths_and_quotes ... ok
test view::tab::file_transfer::tests::target_identity_allows_new_buffer_but_not_new_run_or_socket ... ok
test view::tab::git::tests::changing_mode_or_back_invalidates_all_older_reads ... ok
test view::tab::git::tests::diff_scroll_and_control_characters_are_safe ... ok
test view::tab::file_transfer::tests::remote_hold_is_remaining_time_and_never_zero_or_late ... ok
test view::tab::git::tests::distinct_same_path_rows_and_navigation_are_preserved ... ok
test projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe ... ok
test view::tab::git::tests::enter_then_escape_in_one_batch_clears_unsent_read ... ok
test view::tab::git::tests::repository_disappearance_clears_all_cached_content ... ok
test view::tab::git::tests::switching_diff_never_displays_previous_patch_while_loading ... ok
test view::tab::graph::connection_render_tests::both_link_and_fork_connect_to_the_correct_side_after_nodes_are_drawn ... ok
test view::tab::git::tests::history_pan_and_selection_survive_a_diff_round_trip ... ok
test view::tab::graph::connection_render_tests::vertically_separated_nodes_keep_both_routes_visible_in_final_cells ... ok
test view::tab::git::tests::local_project_invalidation_keeps_diff_back_then_close_and_notice ... ok
test file_source::tests::host_poll_reply_retains_partial_header_and_body_across_cancellation ... ok
test view::tab::git::tests::remote_refresh_keeps_the_same_diff_on_ordinary_failure_and_invalidates_on_owner_loss ... ok
test view::tab::file_transfer::tests::sent_prefix_alone_gets_ack_or_unknown ... ok
test view::tab::graph::connection_render_tests::visible_node_text_keeps_child_counts_and_distinguishes_apps ... ok
test view::tab::graph::forms::tests::add_requires_separate_review_and_freezes_payload ... ok
test view::tab::graph::forms::tests::app_only_tabs_remain_targets_but_apps_never_become_endpoint_choices ... ok
test view::tab::git::tests::remote_git_heading_identifies_the_selected_machine ... ok
test view::tab::graph::forms::tests::review_transition_fences_the_tail_of_a_single_batch ... ok
test view::tab::graph::forms::tests::conflict_reads_again_and_preserves_draft_without_resending ... ok
test view::tab::graph::forms::tests::escape_during_add_closes_without_losing_payload_or_late_receipt ... ok
test view::tab::graph::forms::tests::unknown_never_continues_and_partial_requires_explicit_action ... ok
test view::tab::graph::layout::tests::labels_strip_terminal_and_direction_controls_and_clip_wide_characters ... ok
test view::tab::graph::forms::tests::paste_only_edits_text_and_narrow_output_filters_controls ... ok
test view::tab::graph::layout::tests::node_and_background_drags_survive_own_redraw_and_never_click_after_motion ... ok
test view::tab::graph::layout::tests::resize_invalidates_gesture_and_extreme_segments_are_clipped ... ok
test view::tab::graph::forms::tests::stale_graph_cannot_confirm_mutation ... ok
test view::tab::graph::forms::tests::text_cursor_edits_unicode_without_executing_pasted_enter ... ok
test view::tab::graph::tests::ids_names_keyboard_and_narrow_screen_are_visible_without_control_injection ... ok
test view::tab::graph::window::tests::mouse_coordinates_are_limited_to_the_window_and_exclude_history ... ok
test view::tab::graph::window::tests::queued_mouse_requires_a_sent_press_and_current_generation ... ok
test view::tab::graph::forms::tests::late_update_reply_does_not_fence_current_form_input ... ok
test view::tab::history::tests::child_focus_then_explicit_return_to_original_is_not_overwritten ... ok
test view::tab::history::tests::display_treats_session_fields_as_text ... ok
test view::tab::history::tests::focus_change_then_return_invalidates_the_original_selection ... ok
test view::tab::history::tests::narrow_view_keeps_selected_title_path_tail_and_utc_time ... ok
test view::tab::inbox::tests::details_extend_collisions_ignore_duplicates_and_obey_width ... ok
test view::tab::history::tests::changed_project_cannot_be_restored_by_changing_it_back ... ok
test view::tab::inbox::tests::identity_reconciliation_retains_selection_across_reordering ... ok
test view::tab::history::tests::path_pages_distinguish_equal_tails_and_return_to_tail ... ok
test view::tab::history::tests::selection_is_cleared_after_connection_failure ... ok
test view::tab::inbox::tests::moved_or_replaced_row_clears_selection_without_auto_selecting_another ... ok
test view::tab::inbox::tests::missing_and_future_occurrence_are_unknown ... ok
test view::tab::inbox::tests::strips_terminal_controls_and_bidi_but_keeps_unicode ... ok
test projection::tests::enforces_frame_transaction_and_combined_retention_limits ... ok
test connection::git::tests::unsupported_remote_starts_no_git_or_status_or_project_connection ... ok
test connection::machine::tests::remote_legacy_http_rejects_before_connecting_to_a ... ok
test tty::tests::resize_discards_stale_replies_even_if_grid_returns_and_timeout_is_final ... ok
test projection::tests::large_wire_with_many_valid_spans_draws_within_metadata_budget ... ok
test view::tab::machine::ownership_tests::managed_child_requires_exact_new_run_and_layout_before_display ... ok
test view::tab::machine::ownership_tests::redisplaying_same_tab_keeps_tab_return_but_changing_scope_clears_it ... ok
test view::tab::machine::ownership_tests::remote_git_capability_gates_open_before_input_is_suspended ... ok
test view::tab::machine::ownership_tests::file_returning_reserves_only_after_restored_frame_ack_and_starts_recheck ... ok
test view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key ... ok
test view::tab::machine::ownership_tests::arrangement_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::ownership_tests::tab_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::ownership_tests::real_viewer_quarantines_the_whole_browse_boundary_read ... ok
test connection::pane_arrangement::tests::http_sends_once_and_preserves_grant ... ok
test view::tab::machine::ownership_tests::file_chunk_and_credit_events_only_write_when_heading_changes ... ok
test view::tab::machine::ownership_tests::transfer_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::ownership_tests::remote_unsupported_git_keeps_same_read_keys_for_the_current_pane ... ok
test view::tab::machine::ownership_tests::workspace_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::tests::cancelled_candidate_keeps_disconnected_origin_reason_and_target ... ok
test view::tab::machine::tests::catalog_failure_keeps_local_and_reconnect_distinguishes_offline_from_changed ... ok
test view::tab::machine::ownership_tests::real_viewer_cursor_respects_the_shared_body_and_rail ... ok
test view::tab::machine::tests::list_follows_cursor_and_filters_control_characters ... ok
test view::tab::machine::tests::picker_transport_keeps_live_restorable_and_preserves_disconnected_reason ... ok
test view::tab::machine::ownership_tests::workspace_management_start_quarantines_same_read ... ok
test view::tab::machine::tests::unauthorized_while_picking_overrides_live_and_cancel_does_not_restore ... ok
test view::tab::machine::tests::same_target_from_another_realm_is_not_the_same_clipboard_owner ... ok
test view::tab::pane_arrangement::tests::frame_identifies_source_peer_edge_and_scrolls_to_last_of_64 ... ok
test view::tab::machine::ownership_tests::real_viewer_rail_drag_clamps_outside_and_does_not_mix_gestures ... ok
test view::tab::pane_arrangement::tests::ratio_uses_nearest_axis_and_draft ... ok
test view::tab::pane_arrangement::tests::replace_n_cancels_even_when_read_contains_other_keys ... ok
test view::tab::pane_arrangement::tests::phase_transition_drops_same_read_and_replace_requires_single_y ... ok
test view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys ... ok
test view::tab::pane_transfer::tests::colliding_ids_show_enlarge_and_block_confirmation_but_allow_cancel ... ok
test view::tab::pane_transfer::tests::confirmation_requires_one_fresh_key_and_rejects_paste ... ok
test view::tab::machine::ownership_tests::unsupported_workspace_management_keeps_same_read_keys ... ok
test view::tab::pane_management::tests::close_accepts_only_a_distinct_physical_y_read ... ok
test view::tab::pane_transfer::tests::kind_transition_discards_tail_and_collision_ids_extend ... ok
test view::tab::pane_transfer::tests::five_rows_show_identity_before_long_names_and_cancel_survives_small_size ... ok
test view::tab::questions::form::tests::long_text_cursor_is_visible_after_edit_and_manual_scroll ... ok
test view::tab::questions::form::tests::optional_empty_multi_is_omitted_and_blank_other_is_rejected ... ok
test view::tab::questions::form::tests::oversize_paste_does_not_modify_draft_and_sets_error ... ok
test view::tab::questions::form::tests::same_read_edits_keep_draft_and_discard_decisions_without_validation ... ok
test view::tab::questions::form::tests::form_view_handles_conditions_other_comments_rank_table_and_paste ... ok
test view::tab::questions::form::tests::focused_choice_rank_and_table_rows_follow_keyboard ... ok
test view::tab::questions::tests::question_text_wraps_to_cells_and_only_prints_text ... ok
test view::tab::questions::form::tests::empty_optional_text_is_omitted_without_dropping_empty_edit_or_showing_condition ... ok
test view::tab::schedule::tests::delayed_save_and_other_operations_do_not_close_a_new_draft ... ok
test view::tab::schedule::tests::delete_confirmation_is_bound_to_selected_id ... ok
test view::tab::questions::form::tests::tiny_terminal_and_resize_preserve_draft_and_focus ... ok
test view::tab::schedule::tests::multiline_body_wraps_and_keeps_the_cursor_line_visible ... ok
test view::tab::schedule::tests::save_reply_cannot_close_a_draft_changed_while_saving ... ok
test view::tab::scrollback::tests::owner_distinguishes_realm_socket_scope_run_and_buffer ... ok
test view::tab::schedule::tests::multiline_paste_and_escape_are_local_to_edit ... ok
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
test projection::tests::selection_limit_does_not_allow_a_partial_copy ... ok
test tty::tests::mouse_interrupted_setting_keeps_restoration_ledger ... ok
test view::tab::machine::ownership_tests::file_reply_wakes_its_own_lane_and_unowned_reply_is_rejected ... ok
test view::tab::machine::ownership_tests::overlay_return_republishes_current_owner_and_file_chord_reopens_after_input ... ok
test view::tab::machine::ownership_tests::real_viewer_discards_browse_when_the_same_run_changes_buffer ... ok
test view::tab::machine::ownership_tests::real_viewer_preserves_same_read_key_and_mouse_order ... ok
test view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input ... ok
test view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output ... ok
test tty::tests::mouse_unanswered_queries_do_not_start_a_lease ... ok
test projection::tests::copy_and_search_stop_at_their_independent_budgets ... ok
test view::tab::machine::ownership_tests::failed_remote_source_cancels_old_stage_and_keeps_normal_input_usable ... ok
test view::tab::tests::graphics_frame_writes_the_tty_tail_before_acknowledging ... ok
test tty::tests::osc_zero_byte_write_is_not_sent ... ok
test tty::tests::osc_partial_write_is_unknown_and_terminates_the_string ... ok
test tty::tests::restores_the_actual_tty_after_a_blocked_draw ... ok

test result: ok. 346 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.48s


```

## T3 保存通常pair v4の容量境界・ローカル成功とSSH未完了

通常buildv6成功216.896秒、HEADbac188a4、soda a50fee57feca5d8e2cfdc21a5f8be9f566973e7453237f402712cfb4897d08fe（77,392,208B/0755）、sodactl389735afe91c3aede5c7c6f8b0237feb9abaf3d9845ade0476ec5708bef09a96（12,770,936B/0755）。localの合計256MiB sparse2行は送信確定操作から結果見出し観測まで5.162秒、その後の同fixture readiness修正再実行は5.217秒で成功。state配下のsize/stream SHA、quote順/noEnter/同run/PID/input、合計+1の事前検査拒否と取消後再表示も確認。通常pairで新しい全量読み込みは追加せず、試験側のhashも1MiB単位。

一回目のSSH試験は転送前、初期A入力が準備前に送られた可能性により停止。startedはbodyのmarkerまでしか待たないため、既存send_when_readyに沿った初期probeを追加した。probeは初期だけ最大8回/300ms、実receiptが1文字増えることを確認し、転送/後続キーは再送しない。描画marker後のstyle終端観測はframe全体のACKの代用ではなく、実入力probeも使う。

その修正後はA/Bの初期probeと+1拒否を通ってSSH容量送信へ到達したが、row1Sendingのまま20秒deadlineとなった。rawTTY8709d5dc0543fd5137407854314f277aa174204b4b0e91fa14cafae8f2dc5d71、40,370Bで、旧2MiB記録上限の問題はここでは起きていない。まだSSH容量は未受入。root/作者がコードで1chunkずつACK後に次source readを出す直列性を確認し、既存max4のFileLaneを実利用する有界pipelineをT2で検討・実装する。112chunks/秒・20秒・lane5の上限は維持する。

### t3-boundaries-fixed-v4

```text
256 MiB transfer completed in 5.162 seconds
ok 256 MiB total boundary: two saved files matched size and streamed SHA-256
ok ordinary entry, two saved files and same-run input
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/graph-ssh-file-transfer-ox4dsp7a.tty sha256=309d8b8f303e10ce176e375c696c9bb60ff3608e562dffa8faae59071b8ea349
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 281, in <module>
    main(soda, cli)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 275, in main
    remote_entry(soda, remote)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 244, in remote_entry
    pump_until(terminal, lambda: local_receipt.read_bytes() == b'A')
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 36, in pump_until
    assert remaining > 0, 'timed out waiting for recorded input'
           ^^^^^^^^^^^^^
AssertionError: timed out waiting for recorded input
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 283, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v4/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v4/sodactl', '--isolated']' returned non-zero exit status 1.

```

### t3-boundaries-fixed-v4-ready-v2

```text
256 MiB transfer completed in 5.217 seconds
ok 256 MiB total boundary: two saved files matched size and streamed SHA-256
ok ordinary entry, two saved files and same-run input
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/graph-ssh-file-transfer-txcwo0eh.tty sha256=8709d5dc0543fd5137407854314f277aa174204b4b0e91fa14cafae8f2dc5d71
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 306, in <module>
    main(soda, cli)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 300, in main
    remote_entry(soda, remote)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 279, in remote_entry
    boundary_case(terminal, receipts / remote, bstate, burl, bcookie, remote, run, root)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 136, in boundary_case
    transfer(terminal, record, [large, one], expected, state, url, cookie, pane, run,
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 173, in transfer
    terminal.until(b'Files: 2 saved', after, timeout=25)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'Files: 2 saved'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 308, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v4/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v4/sodactl', '--isolated']' returned non-zero exit status 1.

```

## T3 SSH容量不足に対する最大4未応答の結線（T2差分）

既存FileLaneの4chunk・ID/offset検証を使い、chunk書込後に次のsource読取一件を要求する。送信済みpayloadは保持せず、次block一件と保留source read一件、未応答ID/offsetだけを所有する。最終blockを送出して全ACKが消費された後に一度commitする。20秒と112chunks/秒、lane5上限は変えない。FileSourceHostの追加はcfg(test)のrequest完了fixtureだけ。

fmt5.214秒/check4.841秒、TUI347/347成功57.268秒、source1864件31a8cccbae32bb8d5678db9fe594ec05c553452d145f158b592bfd0be36caf4c不変。実socket試験で5blockと4未応答枠、順不同ACK、最後のACK前にcommitなし、一度だけcommit、空のchunkなしを確認。保存fixed test binary SHA5c5af9d2f40ba960840625a3490218f49b9cede02d9612ec618447882b330ef9 /0755。実SSHの旧通常pair v4は同じT3容量assertでdeadline失敗済み。修正した通常pairでの同試験再成功はまだで、これから実行する。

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
   --> crates/tui/src/connection/tab.rs:895:19
    |
859 | impl TabConnection {
    | ------------------ method in this implementation
...
895 |     pub(crate) fn observes_questions(&self) -> bool {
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

warning: `sodashitsu-tui` (lib test) generated 12 warnings
    Finished `release` profile [optimized] target(s) in 54.76s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/a5c47deeab1c1069/out/sodashitsu_tui-a5c47deeab1c1069)

running 347 tests
test clipboard::tests::builds_the_wayland_commands_from_fixed_arguments ... ok
test clipboard::tests::chooses_the_supported_mime_in_preference_order ... ok
test clipboard::tests::requires_one_named_seat_from_the_compositor ... ok
test connection::clipboard::tests::accepts_only_a_bounded_absolute_image_path_in_the_uploaded_format ... ok
test connection::dropped_file::tests::commit_receipt_loss_and_auth_change_keep_save_uncertain ... ok
test connection::dropped_file::tests::saved_path_requires_current_managed_directory_and_safe_name ... ok
test clipboard::tests::selects_the_declared_local_session_and_excludes_ssh_and_wsl ... ok
test connection::dropped_file::tests::body_reports_premature_source_close_and_requires_credit ... ok
test connection::git::tests::run_identity_and_unavailable_errors_fail_closed ... ok
test connection::dropped_file::tests::retired_ids_are_consumed_without_reopening_lane_and_offsets_are_exact ... ok
test connection::dropped_file::tests::lane_bounds_inflight_chunks_and_cancel ... ok
test connection::git::tests::scoped_errors_distinguish_confirmed_loss_from_unavailable ... ok
test connection::git::tests::post_rejects_invalid_content_type_and_declared_oversize ... ok
test connection::git::tests::four_public_git_reads_send_scoped_correlated_bodies ... ok
test connection::git::tests::scoped_post_preserves_error_codes_and_bounds_streamed_body ... ok
test connection::machine::tests::catalog_rejects_duplicate_rows_and_noncanonical_ids ... ok
test connection::git::tests::scoped_git_routes_pin_physical_connection_and_keep_body ... ok
test connection::machine::tests::only_enabled_online_rows_produce_expected_physical_binding ... ok
test connection::git::tests::status_404_is_not_a_stopped_pane_and_cancel_drops_the_socket ... ok
test connection::machine::tests::owned_http_body_limit_and_cancel_drop_the_unix_stream ... ok
test connection::machine::tests::scope_rejects_each_changed_identity_and_invalid_capabilities ... ok
test connection::pane_arrangement::tests::begin_checks_owner_and_stopped_selection_with_other_live_run ... ok
test connection::git::tests::scoped_status_checks_run_and_pane_identity ... ok
test connection::pane_arrangement::tests::prepare_checks_runs_no_change_and_replace_hidden_live ... ok
test connection::pane_arrangement::tests::rejects_wrong_status_operation_and_unsorted_runs ... ok
test connection::pane_management::tests::before_requires_the_original_layout_selection_and_runs ... ok
test connection::pane_management::tests::strict_status_shape_operation_and_timeout_classification ... ok
test connection::pane_transfer::tests::begun_rejects_duplicate_workspaces_and_long_labels ... ok
test connection::schedules::tests::only_a_valid_current_error_is_an_explicit_rejection ... ok
test connection::pane_transfer::tests::malformed_and_wrong_operation_are_unknown ... ok
test connection::tab::graph::tests::late_older_attempt_or_phase_cannot_replace_confirmed_receipt ... ok
test connection::pane_transfer::tests::prepared_binds_owner_destination_reserved_and_selected_run ... ok
test connection::tab::inbox::sort_tests::occurred_time_descending_then_uuid_and_unknown_last ... ok
test connection::tab::inbox::tests::closing_pending_then_reopening_ignores_both_old_replies_and_old_events ... ok
test connection::tab::graph::tests::watch_coalesces_and_discards_a_read_older_than_the_notification ... ok
test connection::tab::inbox::tests::malformed_initial_and_active_events_are_not_empty_success ... ok
test connection::tab::questions::tests::invalid_input_retains_current_question_and_unknown_outcome_clears_it ... ok
test connection::schedules::tests::revisions_reject_stale_snapshots_but_new_connections_start_fresh ... ok
test connection::tab::inbox::tests::unsubscribe_ack_requires_exact_matching_watch_and_a_success_result ... ok
test connection::tab::questions::tests::changes_during_a_read_refresh_the_list_before_presenting ... ok
test connection::tab::tests::input_and_control_replies_do_not_consume_one_another ... ok
test connection::tab::questions::tests::current_id_and_origin_are_required_and_response_is_sent_once ... ok
test connection::tab::tests::input_requires_the_acknowledged_target_and_run ... ok
test connection::tab::graph::tests::timed_out_form_request_still_drains_its_late_reply ... ok
test connection::tab::tests::label_metadata_does_not_change_selection_proof ... ok
test clipboard::tests::reaps_a_real_helper_before_returning_from_cancel ... ok
test connection::tab::questions::tests::replies_with_presentation_and_repeated_list_ids_are_rejected ... ok
test connection::tab::tests::one_packet_header_borrows_event_and_identity_without_choosing_a_frame_target_early ... ok
test connection::tab::tests::restore_empty_and_changed_run_require_explicit_selection ... ok
test connection::tab::waiting::decisions::tests::receipt_and_publication_must_both_arrive_in_either_order ... ok
test connection::tab::waiting::tests::labels_cover_all_workspaces_and_track_membership_changes ... ok
test connection::tab::waiting::tests::waiting_subscribes_once_and_ignores_another_watch_and_older_snapshots ... ok
test connection::tests::endpoint_accepts_only_a_numeric_loopback_origin_with_a_port ... ok
test connection::tab::tests::tab_selection_uses_the_current_workspaces_order_and_wraps ... ok
test connection::tests::input_reply_requires_the_exact_request_and_accepted_bytes ... ok
test connection::tab::tests::arrangement_candidate_can_verify_before_paint_without_replacing_expected_run ... ok
test connection::tests::response_requires_the_current_request_and_does_not_print_peer_messages ... ok
test connection::tab::tests::unrelated_tabs_do_not_rebind_the_selected_geometry ... ok
test connection::tab::tests::retired_file_reply_does_not_steal_input_or_frames_on_real_socket ... ok
test connection::git::tests::envelopes_and_payloads_are_correlated_and_bounded ... ok
test connection::tab::tests::workspace_choices_use_the_rendered_order_and_keep_the_shown_identity ... ok
test connection::tab::waiting::decisions::tests::an_early_snapshot_after_timeout_cannot_release_the_write ... ok
test connection::tab::waiting::decisions::tests::an_explicit_failure_waits_for_a_read_and_a_replacement_can_stay_blocked ... ok
test connection::tab::tests::pane_candidate_does_not_replace_original_run_proof ... ok
test connection::tab_management::tests::response_requires_status_and_operation_to_match ... ok
test connection::tab_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::workspace_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::tab::tests::an_exact_terminal_is_located_in_its_workspace_even_when_not_active ... ok
test file_source::tests::invalid_start_does_not_occupy_source_slot ... ok
test connection::workspace_management::tests::strict_context_and_result_classification ... ok
test graphics::tests::charges_are_shared_and_released_with_last_owner ... ok
test graphics::tests::sixel_respects_pixel_bounds_and_transparency ... ok
test graphics::tests::kitty_chunks_are_bounded_and_place_below_text ... ok
test input::tests::a_local_prefix_has_a_deadline_even_without_another_key ... ok
test input::tests::a_split_paste_opener_or_utf8_key_is_unfinished_input ... ok
test file_source::tests::framed_protocol_handles_short_reads_and_limits ... ok
test connection::schedules::tests::timestamps_preserve_original_and_resolve_offsets_and_dst ... ok
test input::tests::all_lowercase_bracket_text_survives_a_stale_escape_probe ... ok
test input::scrollback::tests::sgr_is_bounded_and_retains_epoch ... ok
test graphics::tests::sixel_work_limit_applies_across_images ... ok
test graphics::tests::ancillary_and_indexed_transparency_are_decoded_without_metadata ... ok
test graphics::tests::png_decode_rejects_trailing_bytes_and_preserves_alpha ... ok
test input::tests::an_ambiguous_escape_probe_does_not_consume_new_bracket_text ... ok
test input::tests::an_incomplete_csi_from_before_activation_keeps_later_plain_text ... ok
test file_source::tests::source_recheck_rejects_change_and_non_regular ... ok
test input::tests::an_oversized_unconfirmed_string_releases_the_ordinary_bytes ... ok
test input::scrollback::tests::encodes_only_supported_tracking_and_coordinate_ranges ... ok
test input::tests::committed_text_control_keys_and_utf8_survive_split_reads ... ok
test input::tests::cycles_only_for_active_prefix_keys_and_discards_a_started_old_paste ... ok
test file_source::tests::source_pins_inode_and_checks_empty_and_last_block ... ok
test input::tests::delayed_paste_keeps_the_original_eligibility_and_its_body_boundary ... ok
test input::tests::even_the_two_byte_csi_introducer_can_hold_a_late_reply ... ok
test input::tests::extended_characters_drop_invalid_formats_and_do_not_copy_response_bytes ... ok
test connection::pane_arrangement::tests::http_accepts_large_valid_reply_and_rejects_above_128k ... ok
test input::tests::extended_characters_started_before_activation_are_discarded_as_units ... ok
test input::tests::another_typing_fragment_cannot_extend_the_ambiguous_control_deadline ... ok
test input::tests::extended_local_chords_use_the_original_modifiers_and_input_boundary ... ok
test input::tests::extended_characters_use_ordinary_terminal_bytes_at_every_split ... ok
test input::tests::fragmented_terminal_string_replies_are_consumed_through_the_terminator ... ok
test input::tests::an_unconfirmed_control_probe_releases_new_typing_and_keeps_local_quit ... ok
test input::tests::delayed_reports_never_turn_into_pane_keys ... ok
test connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit ... ok
test input::tests::incomplete_keys_and_paste_from_before_the_first_paint_are_not_replayed ... ok
test input::tests::malformed_paste_has_no_transferable_body ... ok
test input::tests::encoding_uses_the_committed_pane_modes_and_a_single_paste_request ... ok
test input::tests::only_live_unwrapped_control_v_is_a_clipboard_request ... ok
test input::tests::each_partial_paste_start_remains_blocked_at_activation_even_after_timeout ... ok
test input::tests::oversized_paste_discards_the_entire_body_and_recovers_once ... ok
test input::tests::ordinary_cursor_and_status_reports_are_not_keys ... ok
test input::tests::real_string_reports_can_still_complete_after_activation_in_separate_reads ... ok
test input::tests::graph_window_extended_commands_are_not_folded_into_terminal_keys ... ok
test input::tests::split_malformed_extended_input_is_discarded_before_the_next_key ... ok
test input::tests::split_sgr_uses_the_epoch_at_its_first_escape ... ok
test input::tests::stale_escape_leaves_unrecognized_string_introducers_as_typing ... ok
test input::tests::paste_is_literal_even_across_a_split_end_marker ... ok
test connection::pane_management::tests::real_pane_http_preserves_grant_and_nullable_and_bounds_response ... ok
test input::tests::string_reports_keep_every_split_across_activation ... ok
test input::tests::overlong_terminal_replies_discard_their_tails_without_buffering ... ok
test input::tests::waits_for_escape_and_sequences_then_routes_only_keys ... ok
test interactive::tests::a_painted_stopped_tab_enables_only_local_navigation ... ok
test input::tests::tab_management_overlay_escape_and_paste_remain_distinct ... ok
test interactive::tests::clipboard_reserves_its_position_and_releases_unused_capacity ... ok
test interactive::tests::batch_preserves_key_mouse_and_release_order_and_old_mouse_bytes ... ok
test interactive::tests::cancelling_reserved_file_preserves_only_queued_normal_input ... ok
test interactive::tests::batch_keeps_first_boundary_candidates_in_order ... ok
test interactive::tests::file_ack_and_rejection_release_reservation_unknown_discards_old_queue ... ok
test interactive::tests::file_chord_preserves_prior_read_and_reservation_orders_later_input ... ok
test input::tests::timing_out_an_activation_probe_preserves_a_split_utf8_character ... ok
test interactive::tests::fills_the_byte_limit_without_truncating_or_merging_pastes ... ok
test interactive::tests::focus_direction_requires_a_running_workspace_view_and_unmodified_keys ... ok
test interactive::tests::fixed_pane_chord_notifies_and_preserves_same_read_input ... ok
test interactive::tests::an_unfinished_outer_paste_is_not_an_idle_input ... ok
test interactive::tests::arrangement_chord_and_replace_confirmation_require_distinct_reads ... ok
test interactive::tests::graph_extended_printable_keys_are_local_form_input ... ok
test interactive::tests::fork_modal_consumes_only_a_fresh_confirm_or_cancel_and_never_pastes ... ok
test interactive::tests::opening_gate_discards_keys_but_keeps_quit_and_cancel ... ok
test interactive::tests::graph_overlay_quarantines_existing_input_and_routes_paste_locally ... ok
test interactive::tests::graph_window_keeps_split_paste_and_close_in_the_window_batch ... ok
test interactive::tests::ownership_switch_clears_opening_gate_and_new_input_works ... ok
test interactive::tests::machine_open_discards_the_whole_read_and_partial_paste ... ok
test interactive::tests::git_overlay_quarantines_paste_mouse_and_preexisting_input ... ok
test interactive::tests::question_form_redraw_preserves_edits_and_marks_old_decisions ... ok
test interactive::tests::machine_open_quarantines_partial_paste_and_utf8_across_reads ... ok
test interactive::tests::question_form_stale_escape_and_split_extended_key_stay_stale ... ok
test interactive::tests::graph_extended_entry_and_tag_keys_preserve_modifiers ... ok
test interactive::tests::machine_picker_and_disconnected_keep_cancel_open_and_quit_local ... ok
test interactive::tests::question_keys_use_the_painted_overlay_and_reject_modified_enter ... ok
test interactive::tests::machine_reopen_rejects_backlog_and_keeps_fresh_disconnected_controls ... ok
test interactive::tests::queues_at_most_one_active_request_and_bounds_pending_jobs ... ok
test interactive::tests::machine_reopen_requires_both_chord_bytes_to_be_eligible ... ok
test interactive::tests::schedule_overlay_keeps_keys_and_multiline_paste_out_of_pane ... ok
test interactive::tests::mouse_budget_counts_in_flight_and_only_coalesces_adjacent_matching_moves ... ok
test interactive::tests::only_a_painted_workspace_tab_accepts_the_zoom_chord ... ok
test interactive::tests::question_form_long_utf8_paste_across_reads_is_bounded ... ok
test interactive::tests::only_enabled_ready_input_routes_unmodified_tab_navigation_keys ... ok
test interactive::tests::pane_chord_and_confirmation_batches_are_distinct ... ok
test interactive::tests::splits_require_a_painted_workspace_tab_and_unmodified_direction_keys ... ok
test interactive::tests::question_form_extended_text_and_edit_keys_are_delivered_without_alt_or_meta ... ok
test interactive::tests::history_overlay_routes_keys_and_never_pastes_into_pane ... ok
test interactive::tests::tab_management_chords_reach_fixed_and_stopped_tabs ... ok
test connection::tab::graph::tests::obsolete_large_read_results_are_evicted_before_mutation_results ... ok
test interactive::tests::selection_pause_preserves_working_capacity_and_discards_queued_input ... ok
test interactive::tests::question_form_batches_keys_and_pastes_and_drops_pre_paint_bytes ... ok
test interactive::tests::tab_management_overlays_consume_keys_pastes_and_cancel ... ok
test interactive::tests::waiting_list_uses_the_existing_hotkey_and_a_separate_input_boundary ... ok
test interactive::tests::workspace_picker_consumes_only_local_keys_after_it_is_displayed ... ok
test navigation::tests::directional_neighbours_use_the_closest_matching_split_and_first_running_leaf ... ok
test navigation::tests::uses_the_split_order_and_skips_apps_in_the_current_tab ... ok
test interactive::tests::worktree_branch_editor_preserves_key_order_and_consumes_bracketed_paste ... ok
test projection::tests::invalid_or_missing_graphics_does_not_discard_text_commit ... ok
test projection::tests::decodes_the_event_independently_of_order_without_relaxing_the_object_format ... ok
test projection::tests::an_already_classified_frame_still_checks_its_tag_and_complete_transaction ... ok
test projection::tests::current_row_metadata_is_required_and_consistent ... ok
test projection::tests::compact_row_keys_preserve_the_exact_spelling_and_support_other_text_keys ... ok
test projection::tests::native_trailing_tab_is_trimmed_for_copy_search_and_line_end ... ok
test projection::tests::native_commit_ignores_optional_graphics_and_paints_text ... ok
test projection::tests::preserves_combining_marks_on_a_producer_tab_and_rejects_extra_base_glyphs ... ok
test projection::tests::graphics_plan_requires_complete_visible_cells_and_preserves_wide_text ... ok
test projection::tests::search_repeats_in_both_directions_and_wraps ... ok
test projection::tests::graphics_browse_horizontal_clip_uses_source_and_destination_columns ... ok
test projection::tests::copy_distinguishes_padding_real_space_and_combining_glyphs ... ok
test projection::tests::browse_geometry_uses_same_rows_for_hits_and_graphics ... ok
test projection::tests::search_wraps_back_to_a_single_match ... ok
test projection::tests::tab_pane_paints_only_its_assigned_cells_and_clips_a_wide_edge ... ok
test projection::tests::metadata_exhaustion_keeps_text_and_later_graphics_recover ... ok
test projection::tests::scrollback_selection_copy_wrap_unicode_search_and_stale_keys ... ok
test projection::tests::graphics_plan_uses_active_buffer_and_excludes_history ... ok
test projection::tests::rejects_wrong_run_incomplete_and_unsafe_rows_before_publishing ... ok
test projection::tests::tab_cursor_maps_into_the_visible_region_and_respects_hidden_or_clipped_cells ... ok
test tab_layout::tests::splits_nested_axes_with_the_existing_rounding_and_keeps_one_global_header ... ok
test projection::tests::missing_graphics_clears_previously_drawable_image ... ok
test tab_layout::tests::zoom_uses_the_entire_grid_and_tiny_regions_never_underflow ... ok
test projection::tests::commits_current_producer_rows_and_reuses_only_referenced_delta_rows ... ok
test projection::tests::uses_the_active_buffer_and_keeps_the_cursor_in_a_short_viewport ... ok
test tty::tests::an_incomplete_cursor_reply_does_not_consume_the_quit_prefix ... ok
test tty::tests::capability_evidence_is_bounded_and_exact ... ok
test tty::tests::aborted_frame_ledger_retains_only_targeted_cleanup ... ok
test tty::tests::image_candidates_require_explicit_sixel_and_no_multiplexer ... ok
test tty::tests::kitty_probe_is_a_decodable_png ... ok
test tty::tests::mode_queries_ignore_partial_and_unrelated_input ... ok
test tty::tests::mouse_replies_keep_unsupported_and_permanent_states_distinct ... ok
test tty::tests::contradictory_mouse_replies_fall_back_or_roll_back ... ok
test projection::tests::unchanged_graphics_reuses_current_asset_and_bad_png_keeps_only_marker ... ok
test projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe ... ok
test file_source::tests::host_poll_reply_retains_partial_header_and_body_across_cancellation ... ok
test tty::tests::mouse_permanent_conflict_never_changes_the_terminal ... ok
test tty::tests::mouse_lease_restores_exclusive_tracking_and_encoding ... ok
test tty::tests::mouse_mismatched_verification_rolls_back_and_checks_previous_modes ... ok
test view::tab::agent_fork::branch::tests::branch_editing_preserves_unicode_boundaries_and_rejects_invalid_pastes ... ok
test view::tab::agent_fork::notice::tests::notice_result_and_reason_precede_the_long_checkout_path ... ok
test view::tab::agent_fork::tests::exiting_retires_the_notice_before_waiting_for_the_clipboard ... ok
test view::tab::agent_fork::tests::leaving_before_a_fork_result_is_drawn_preserves_the_receipt ... ok
test view::tab::agent_fork::worktree::tests::path_on_exit_is_escaped_and_branch_view_does_not_split_a_character ... ok
test view::tab::file_transfer::tests::confirmation_is_one_fresh_unmodified_key ... ok
test view::tab::file_transfer::tests::editor_add_delete_and_inspect_boundaries ... ok
test projection::tests::selection_rejects_changed_intermediate_row_and_clamps_top_after_resize ... ok
test view::tab::file_transfer::tests::paste_keeps_complete_ordered_paths_and_quotes ... ok
test view::tab::file_transfer::tests::remote_hold_is_remaining_time_and_never_zero_or_late ... ok
test view::tab::git::tests::changing_mode_or_back_invalidates_all_older_reads ... ok
test view::tab::git::tests::diff_scroll_and_control_characters_are_safe ... ok
test view::tab::git::tests::distinct_same_path_rows_and_navigation_are_preserved ... ok
test view::tab::file_transfer::tests::sent_prefix_alone_gets_ack_or_unknown ... ok
test view::tab::git::tests::enter_then_escape_in_one_batch_clears_unsent_read ... ok
test projection::tests::invalid_reused_width_and_repeated_keys_leave_the_previous_snapshot_available ... ok
test view::tab::git::tests::local_project_invalidation_keeps_diff_back_then_close_and_notice ... ok
test view::tab::file_transfer::tests::target_identity_allows_new_buffer_but_not_new_run_or_socket ... ok
test view::tab::git::tests::remote_git_heading_identifies_the_selected_machine ... ok
test view::tab::git::tests::remote_refresh_keeps_the_same_diff_on_ordinary_failure_and_invalidates_on_owner_loss ... ok
test view::tab::git::tests::history_pan_and_selection_survive_a_diff_round_trip ... ok
test view::tab::git::tests::repository_disappearance_clears_all_cached_content ... ok
test view::tab::git::tests::switching_diff_never_displays_previous_patch_while_loading ... ok
test view::tab::graph::connection_render_tests::vertically_separated_nodes_keep_both_routes_visible_in_final_cells ... ok
test view::tab::graph::connection_render_tests::visible_node_text_keeps_child_counts_and_distinguishes_apps ... ok
test view::tab::graph::connection_render_tests::both_link_and_fork_connect_to_the_correct_side_after_nodes_are_drawn ... ok
test view::tab::graph::forms::tests::app_only_tabs_remain_targets_but_apps_never_become_endpoint_choices ... ok
test view::tab::graph::forms::tests::conflict_reads_again_and_preserves_draft_without_resending ... ok
test view::tab::graph::forms::tests::add_requires_separate_review_and_freezes_payload ... ok
test view::tab::graph::forms::tests::escape_during_add_closes_without_losing_payload_or_late_receipt ... ok
test view::tab::graph::forms::tests::late_update_reply_does_not_fence_current_form_input ... ok
test view::tab::graph::forms::tests::paste_only_edits_text_and_narrow_output_filters_controls ... ok
test view::tab::graph::forms::tests::stale_graph_cannot_confirm_mutation ... ok
test view::tab::graph::forms::tests::review_transition_fences_the_tail_of_a_single_batch ... ok
test view::tab::graph::forms::tests::unknown_never_continues_and_partial_requires_explicit_action ... ok
test view::tab::graph::forms::tests::text_cursor_edits_unicode_without_executing_pasted_enter ... ok
test view::tab::graph::layout::tests::labels_strip_terminal_and_direction_controls_and_clip_wide_characters ... ok
test view::tab::graph::layout::tests::node_and_background_drags_survive_own_redraw_and_never_click_after_motion ... ok
test view::tab::graph::layout::tests::resize_invalidates_gesture_and_extreme_segments_are_clipped ... ok
test view::tab::graph::tests::ids_names_keyboard_and_narrow_screen_are_visible_without_control_injection ... ok
test view::tab::graph::window::tests::mouse_coordinates_are_limited_to_the_window_and_exclude_history ... ok
test view::tab::history::tests::changed_project_cannot_be_restored_by_changing_it_back ... ok
test view::tab::history::tests::child_focus_then_explicit_return_to_original_is_not_overwritten ... ok
test view::tab::history::tests::focus_change_then_return_invalidates_the_original_selection ... ok
test view::tab::graph::window::tests::queued_mouse_requires_a_sent_press_and_current_generation ... ok
test view::tab::history::tests::narrow_view_keeps_selected_title_path_tail_and_utc_time ... ok
test view::tab::history::tests::path_pages_distinguish_equal_tails_and_return_to_tail ... ok
test view::tab::history::tests::selection_is_cleared_after_connection_failure ... ok
test view::tab::inbox::tests::details_extend_collisions_ignore_duplicates_and_obey_width ... ok
test view::tab::inbox::tests::identity_reconciliation_retains_selection_across_reordering ... ok
test view::tab::inbox::tests::missing_and_future_occurrence_are_unknown ... ok
test view::tab::history::tests::display_treats_session_fields_as_text ... ok
test view::tab::inbox::tests::moved_or_replaced_row_clears_selection_without_auto_selecting_another ... ok
test view::tab::inbox::tests::strips_terminal_controls_and_bidi_but_keeps_unicode ... ok
test tty::tests::pane_image_candidates_respect_other_panes_ownership ... ok
test tty::tests::osc_copy_survives_caller_cancellation_before_restore ... ok
test tty::tests::resize_discards_stale_replies_even_if_grid_returns_and_timeout_is_final ... ok
test tty::tests::resize_reports_inside_a_paste_started_before_capability_are_ignored ... ok
test view::tab::machine::ownership_tests::managed_child_requires_exact_new_run_and_layout_before_display ... ok
test connection::git::tests::unsupported_remote_starts_no_git_or_status_or_project_connection ... ok
test connection::machine::tests::remote_legacy_http_rejects_before_connecting_to_a ... ok
test view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key ... ok
test view::tab::machine::ownership_tests::file_chunk_and_credit_events_only_write_when_heading_changes ... ok
test view::tab::machine::ownership_tests::arrangement_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::ownership_tests::file_returning_reserves_only_after_restored_frame_ack_and_starts_recheck ... ok
test view::tab::machine::ownership_tests::remote_git_capability_gates_open_before_input_is_suspended ... ok
test view::tab::machine::ownership_tests::real_viewer_rail_drag_clamps_outside_and_does_not_mix_gestures ... ok
test projection::tests::enforces_frame_transaction_and_combined_retention_limits ... ok
test view::tab::machine::ownership_tests::tab_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::ownership_tests::redisplaying_same_tab_keeps_tab_return_but_changing_scope_clears_it ... ok
test view::tab::machine::ownership_tests::remote_unsupported_git_keeps_same_read_keys_for_the_current_pane ... ok
test view::tab::machine::ownership_tests::transfer_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::ownership_tests::real_viewer_quarantines_the_whole_browse_boundary_read ... ok
test view::tab::machine::tests::cancelled_candidate_keeps_disconnected_origin_reason_and_target ... ok
test view::tab::machine::tests::catalog_failure_keeps_local_and_reconnect_distinguishes_offline_from_changed ... ok
test view::tab::machine::ownership_tests::workspace_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::tests::list_follows_cursor_and_filters_control_characters ... ok
test view::tab::machine::ownership_tests::workspace_management_start_quarantines_same_read ... ok
test view::tab::machine::tests::same_target_from_another_realm_is_not_the_same_clipboard_owner ... ok
test view::tab::machine::tests::picker_transport_keeps_live_restorable_and_preserves_disconnected_reason ... ok
test view::tab::machine::tests::unauthorized_while_picking_overrides_live_and_cancel_does_not_restore ... ok
test view::tab::pane_arrangement::tests::frame_identifies_source_peer_edge_and_scrolls_to_last_of_64 ... ok
test view::tab::pane_arrangement::tests::phase_transition_drops_same_read_and_replace_requires_single_y ... ok
test view::tab::pane_arrangement::tests::replace_n_cancels_even_when_read_contains_other_keys ... ok
test view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys ... ok
test view::tab::machine::ownership_tests::unsupported_workspace_management_keeps_same_read_keys ... ok
test view::tab::pane_transfer::tests::colliding_ids_show_enlarge_and_block_confirmation_but_allow_cancel ... ok
test view::tab::pane_management::tests::close_accepts_only_a_distinct_physical_y_read ... ok
test view::tab::pane_arrangement::tests::ratio_uses_nearest_axis_and_draft ... ok
test view::tab::pane_transfer::tests::confirmation_requires_one_fresh_key_and_rejects_paste ... ok
test view::tab::pane_transfer::tests::kind_transition_discards_tail_and_collision_ids_extend ... ok
test view::tab::machine::ownership_tests::real_viewer_cursor_respects_the_shared_body_and_rail ... ok
test view::tab::questions::form::tests::empty_optional_text_is_omitted_without_dropping_empty_edit_or_showing_condition ... ok
test view::tab::pane_transfer::tests::five_rows_show_identity_before_long_names_and_cancel_survives_small_size ... ok
test view::tab::questions::form::tests::long_text_cursor_is_visible_after_edit_and_manual_scroll ... ok
test view::tab::questions::form::tests::optional_empty_multi_is_omitted_and_blank_other_is_rejected ... ok
test view::tab::questions::form::tests::focused_choice_rank_and_table_rows_follow_keyboard ... ok
test view::tab::questions::form::tests::oversize_paste_does_not_modify_draft_and_sets_error ... ok
test view::tab::questions::form::tests::form_view_handles_conditions_other_comments_rank_table_and_paste ... ok
test view::tab::questions::tests::question_text_wraps_to_cells_and_only_prints_text ... ok
test view::tab::questions::form::tests::same_read_edits_keep_draft_and_discard_decisions_without_validation ... ok
test view::tab::questions::form::tests::tiny_terminal_and_resize_preserve_draft_and_focus ... ok
test view::tab::schedule::tests::multiline_body_wraps_and_keeps_the_cursor_line_visible ... ok
test view::tab::schedule::tests::multiline_paste_and_escape_are_local_to_edit ... ok
test view::tab::schedule::tests::delete_confirmation_is_bound_to_selected_id ... ok
test view::tab::schedule::tests::save_reply_cannot_close_a_draft_changed_while_saving ... ok
test view::tab::scrollback::tests::owner_distinguishes_realm_socket_scope_run_and_buffer ... ok
test view::tab::schedule::tests::delayed_save_and_other_operations_do_not_close_a_new_draft ... ok
test view::tab::tab_management::tests::confirmation_is_explicit_and_labels_cannot_inject_terminal_commands ... ok
test view::tab::tests::ack_waits_for_the_cursor_tail_of_the_same_frame ... ok
test view::tab::tests::frame_queue_allows_another_pane_but_rejects_same_owner_or_pause ... ok
test view::tab::tests::graphics_frame_failure_or_signal_never_acknowledges ... ok
test view::tab::tab_management::draft::tests::unicode_editing_rejects_whole_invalid_insert ... ok
test view::tab::waiting::tests::same_rank_cannot_select_a_different_live_notice ... ok
test view::tab::tests::history_admission_rejects_queued_run_events ... ok
test view::tab::workspace_management::tests::confirmation_shows_impact_and_sanitizes_label ... ok
test view::tab::workspace_management::tests::workspace_return_is_scoped_to_the_child_and_focus_races_fail ... ok
test view::tests::an_expired_projection_is_ready_before_the_timer_driver_ticks ... ok
test view::tests::heading_marks_use_the_filtered_visible_width ... ok
test view::tests::pre_ack_rejects_queued_and_unexpected_frames_before_following_invalidation ... ok
test view::tests::resize_during_ack_waits_for_the_same_send_once ... ok
test projection::tests::large_wire_with_many_valid_spans_draws_within_metadata_budget ... ok
test view::tab::machine::ownership_tests::file_reply_wakes_its_own_lane_and_unowned_reply_is_rejected ... ok
test connection::pane_arrangement::tests::http_sends_once_and_preserves_grant ... ok
test view::tab::machine::ownership_tests::overlay_return_republishes_current_owner_and_file_chord_reopens_after_input ... ok
test view::tab::machine::ownership_tests::real_viewer_discards_browse_when_the_same_run_changes_buffer ... ok
test projection::tests::selection_limit_does_not_allow_a_partial_copy ... ok
test tty::tests::mouse_interrupted_setting_keeps_restoration_ledger ... ok
test view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output ... ok
test view::tab::machine::ownership_tests::real_viewer_preserves_same_read_key_and_mouse_order ... ok
test view::tab::machine::ownership_tests::remote_file_pipeline_waits_for_all_chunk_acks_before_one_commit ... ok
test view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input ... ok
test view::tab::machine::ownership_tests::failed_remote_source_cancels_old_stage_and_keeps_normal_input_usable ... ok
test tty::tests::mouse_unanswered_queries_do_not_start_a_lease ... ok
test view::tab::tests::graphics_frame_writes_the_tty_tail_before_acknowledging ... ok
test projection::tests::copy_and_search_stop_at_their_independent_budgets ... ok
test tty::tests::osc_zero_byte_write_is_not_sent ... ok
test tty::tests::osc_partial_write_is_unknown_and_terminates_the_string ... ok
test tty::tests::restores_the_actual_tty_after_a_blocked_draw ... ok

test result: ok. 347 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.46s


```

## T3 通常pair v5と原因切り分け（debug coding R1）

通常buildv7成功209.634秒。HEADe3974f9e、soda35bcec5438b64a0ffbbb23dcb945b8f1035ae6f9ee64a8a9e9243b9bce91a8b6（77,389,800B/0755）、sodactl389735afe91c3aede5c7c6f8b0237feb9abaf3d9845ade0476ec5708bef09a96（12,770,936B/0755）。source1864件31a8cccbae32bb8d5678db9fe594ec05c553452d145f158b592bfd0be36caf4cは実行後も一致。通常容量再実行はlocal4.825秒成功、SSHは未完了で通常headingへ戻り結果が消えた。

受動診断v5はbegin1、chunk221送信/応答221（最後1件error）、57,933,824B、commit0、parse error0。error codeを追加したimmutable診断script SHA5d7c5887f53ae05e8227a72af7fd95b9e061ac265dba67453184c6d84a1a9572では約19.9秒でrun_changed、chunk219/応答219（error2）、commit0だった。到着間隔75〜111msに対してBで全chunk受信後のACK遅延は主に1〜5msで、単にACK待ち枠不足だけとは確定できない。

同一pair・同一診断scriptに既存fixture TCP_NODELAY=1だけを追加すると20秒までのchunkは494へ増えたが未完了。そのTCP設定で重いWS全量デコード観測を外し、同一通常試験を走らせるとlocal4.431秒・SSH16.919秒で双方256MiBが成功した（total49.297秒）。双方のsize/streamSHA、+1の送信前拒否、引用列/noEnter/同run/PID/後続input、A入力不変を確認。これはOpenSSHクライアントとprivate Paramiko対向/native bridgeの隔離fixtureでの値であり、実sshdサーバーを追加起動した測定や一般環境の速度保証ではない。

主担当がOpenSSH9.6p1 upstream primary sourceを直読し、noPTY経路のpacket_set_interactive呼出と、interactive値によらないTCP_NODELAY=1設定を確認した（primary-notes参照）。今回の容量不達の主因はfixture設定と重い診断の干渉と判断し、期限/容量/creditは緩めない。一方、期限/transport復帰時の結果喪失は製品不具合として残り、aidev debug R1の新規Sol原因究明→CLI report(test_defect/retry)→新規Terra実装へ渡した。最初の旧clientエラー分岐自体は未採取であり、表示喪失の分岐推定とは区別する。

### t3-boundaries-fixed-v5

```text
256 MiB transfer completed in 4.825 seconds
ok 256 MiB total boundary: two saved files matched size and streamed SHA-256
ok ordinary entry, two saved files and same-run input
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/graph-ssh-file-transfer-oyx1aib8.tty sha256=8d066dff9c71d1abc439d5121901de4921512158c3168fe37fa0e9e66c5b8adf
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 306, in <module>
    main(soda, cli)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 300, in main
    remote_entry(soda, remote)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 279, in remote_entry
    boundary_case(terminal, receipts / remote, bstate, burl, bcookie, remote, run, root)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 136, in boundary_case
    transfer(terminal, record, [large, one], expected, state, url, cookie, pane, run,
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 173, in transfer
    terminal.until(b'Files: 2 saved', after, timeout=25)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'Files: 2 saved'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 308, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v5/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v5/sodactl', '--isolated']' returned non-zero exit status 1.

```

### t3-ssh-wire-v5-diagnostic-v1

```text
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/graph-ssh-file-transfer-_5zixs_h.tty sha256=fc523f30cdb41fb7f10e8477e284701adab0cb04a3c7831862e92e41c198c937
passive file wire: {"case_result": "failed", "operations": {"begin": {"sent": 1, "acked": 1, "errors": 0, "bytes": 0, "max_pending": 1, "latency_ms_max": 0.6264530238695443, "latency_ms_total": 0.6264530238695443}, "chunk": {"sent": 221, "acked": 221, "errors": 1, "bytes": 57933824, "max_pending": 1, "latency_ms_max": 16.286358993966132, "latency_ms_total": 955.2653881255537}, "commit": {"sent": 0, "acked": 0, "errors": 0, "bytes": 0, "max_pending": 0, "latency_ms_max": 0.0, "latency_ms_total": 0.0}, "cancel": {"sent": 0, "acked": 0, "errors": 0, "bytes": 0, "max_pending": 0, "latency_ms_max": 0.0, "latency_ms_total": 0.0}}, "pending": 0, "parse_errors": 0, "closes": 0}
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-ssh-file-wire.py", line 230, in <module>
    isolated(soda, artifact)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-ssh-file-wire.py", line 209, in isolated
    case.remote_entry(soda, Path(directory))
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 279, in remote_entry
    boundary_case(terminal, receipts / remote, bstate, burl, bcookie, remote, run, root)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 136, in boundary_case
    transfer(terminal, record, [large, one], expected, state, url, cookie, pane, run,
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 173, in transfer
    terminal.until(b'Files: 2 saved', after, timeout=25)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'Files: 2 saved'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-ssh-file-wire.py", line 232, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-ssh-file-wire.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v5/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v5/sodactl', '--isolated']' returned non-zero exit status 1.

```

### t3-ssh-wire-v5-code-diagnostic-v2

```text
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/graph-ssh-file-transfer-lkmykpha.tty sha256=0be26d8b07d419e9da53ebcb00deb14827d12cb8326a6005ae0f8f311302232a
passive file wire: {"case_result": "failed", "operations": {"begin": {"sent": 1, "acked": 1, "errors": 0, "bytes": 0, "max_pending": 1, "latency_ms_max": 0.8916420047171414, "latency_ms_total": 0.8916420047171414, "first_elapsed_ms": 0.003, "last_elapsed_ms": 0.928}, "chunk": {"sent": 219, "acked": 219, "errors": 2, "bytes": 57409536, "max_pending": 1, "latency_ms_max": 17.82509102486074, "latency_ms_total": 950.9858129313216, "first_elapsed_ms": 126.589, "last_elapsed_ms": 19993.666}, "commit": {"sent": 0, "acked": 0, "errors": 0, "bytes": 0, "max_pending": 0, "latency_ms_max": 0.0, "latency_ms_total": 0.0, "first_elapsed_ms": null, "last_elapsed_ms": null}, "cancel": {"sent": 1, "acked": 1, "errors": 1, "bytes": 0, "max_pending": 1, "latency_ms_max": 1.8172140116803348, "latency_ms_total": 1.8172140116803348, "first_elapsed_ms": 19992.54, "last_elapsed_ms": 19994.385}}, "pending": 0, "parse_errors": 0, "closes": 0}
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-ssh-file-wire-code-v2.py", line 251, in <module>
    isolated(soda, artifact)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-ssh-file-wire-code-v2.py", line 230, in isolated
    case.remote_entry(soda, Path(directory))
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 279, in remote_entry
    boundary_case(terminal, receipts / remote, bstate, burl, bcookie, remote, run, root)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 136, in boundary_case
    transfer(terminal, record, [large, one], expected, state, url, cookie, pane, run,
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 173, in transfer
    terminal.until(b'Files: 2 saved', after, timeout=25)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'Files: 2 saved'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-ssh-file-wire-code-v2.py", line 253, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-ssh-file-wire-code-v2.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v5/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v5/sodactl', '--isolated']' returned non-zero exit status 1.

```

### t3-ssh-wire-v5-nodelay-diagnostic-v3

```text
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/graph-ssh-file-transfer-mnpt0wey.tty sha256=e454a1a73408c3569482b036f093a570a2aeb03bbeb961980febb937d51de8be
passive file wire: {"case_result": "failed", "operations": {"begin": {"sent": 1, "acked": 1, "errors": 0, "bytes": 0, "max_pending": 1, "latency_ms_max": 0.752874999307096, "latency_ms_total": 0.752874999307096, "first_elapsed_ms": 0.003, "last_elapsed_ms": 0.788}, "chunk": {"sent": 494, "acked": 494, "errors": 1, "bytes": 129499136, "max_pending": 1, "latency_ms_max": 19.952189992181957, "latency_ms_total": 2323.050546227023, "first_elapsed_ms": 35.3, "last_elapsed_ms": 19923.019}, "commit": {"sent": 0, "acked": 0, "errors": 0, "bytes": 0, "max_pending": 0, "latency_ms_max": 0.0, "latency_ms_total": 0.0, "first_elapsed_ms": null, "last_elapsed_ms": null}, "cancel": {"sent": 0, "acked": 0, "errors": 0, "bytes": 0, "max_pending": 0, "latency_ms_max": 0.0, "latency_ms_total": 0.0, "first_elapsed_ms": null, "last_elapsed_ms": null}}, "pending": 0, "parse_errors": 0, "closes": 0}
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-ssh-file-wire-code-v2.py", line 251, in <module>
    isolated(soda, artifact)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-ssh-file-wire-code-v2.py", line 230, in isolated
    case.remote_entry(soda, Path(directory))
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 279, in remote_entry
    boundary_case(terminal, receipts / remote, bstate, burl, bcookie, remote, run, root)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 136, in boundary_case
    transfer(terminal, record, [large, one], expected, state, url, cookie, pane, run,
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 173, in transfer
    terminal.until(b'Files: 2 saved', after, timeout=25)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'Files: 2 saved'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-ssh-file-wire-code-v2.py", line 253, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-ssh-file-wire-code-v2.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v5/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v5/sodactl', '--isolated']' returned non-zero exit status 1.

```

### t3-boundaries-fixed-v5-nodelay-v2

```text
256 MiB transfer completed in 4.431 seconds
ok 256 MiB total boundary: two saved files matched size and streamed SHA-256
ok ordinary entry, two saved files and same-run input
256 MiB transfer completed in 16.919 seconds
ok 256 MiB total boundary: two saved files matched size and streamed SHA-256
ok registered SSH entry saved both files on B and kept A input unchanged

```

## 同じ局所描画診断での負対照と同一保存済み正例

oversize/reopen/SSHを除いた局所容量/描画のcontrolled診断であり、全ACの代用ではない。同じprivate wrapperと同じcurrent input scriptで旧通常pairv3は4.664秒で既存2MiB記録assertに実失敗（rawTTY40fa71b28851fc4479aec8d36590bafdbe5d4899a72968c1c15dadec4169348c）。保存済みfixed pairv5で同じ操作が9.411秒で通り、256MiB完了5.168秒、通常終了前の外側TTY出力26,317 bytes。記録上限は変更していない。両pairのSHA/modeは不変。前者は途中で上限に達した値、後者は完了までの値なので単純な全転送量の比率として報告しない。

### t3-repaint-local-old-v3-control-v2

```text
DIAGNOSTIC ONLY: isolated local capacity/rendering check; oversize/reopen and SSH checked separately
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/graph-file-transfer-44hlhhqz.tty sha256=40fa71b28851fc4479aec8d36590bafdbe5d4899a72968c1c15dadec4169348c
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-local-repaint-only.py", line 18, in <module>
    probe.main(soda,cli)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 297, in main
    one_entry(soda, other, True)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 226, in one_entry
    boundary_case(terminal, record, state, url, cookie, pane, run, root)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 136, in boundary_case
    transfer(terminal, record, [large, one], expected, state, url, cookie, pane, run,
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 173, in transfer
    terminal.until(b'Files: 2 saved', after, timeout=25)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 433, in receive
    self.record(chunk)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 437, in record
    assert len(self.data) < 2 * 1024 * 1024
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-local-repaint-only.py", line 20, in <module>
    subprocess.run(['unshare','--user','--map-root-user','--mount','--net','--pid','--fork','--kill-child','--mount-proc','--propagation','private',sys.executable,str(Path(__file__).resolve()),soda,cli,'--isolated'],check=True)
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-local-repaint-only.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v3/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v3/sodactl', '--isolated']' returned non-zero exit status 1.

```

### t3-repaint-local-same-fixed-v5-positive-v2

```text
DIAGNOSTIC ONLY: isolated local capacity/rendering check; oversize/reopen and SSH checked separately
256 MiB transfer completed in 5.168 seconds
ok 256 MiB total boundary: two saved files matched size and streamed SHA-256
DIAGNOSTIC outer TTY bytes before normal exit: 26317
ok ordinary entry, two saved files and same-run input
DIAGNOSTIC ONLY: isolated local capacity/rendering check; oversize/reopen and SSH checked separately

```

## Debug D1 retry: disconnect result ownership and negative control

All source authors STOP before execution. Source freeze `t2-t3-debug-retry-v7`: 1864 files, SHA-256 `a75b1d8bfaf45e95a917de992e3ff4d9355bd94c75c81af1c359f961b2173176`. Saved positive libtest SHA-256 `ee42c98aeec815b4d80c0e5a0b13b192913025382a97ac215db2b3e41864fab1`, mode 0755. The 347 existing tests include expanded actual WS/PTY assertions for sealed input, saved-only display data, commit reply loss and deadline classification. No T3 or overall acceptance is claimed.

Negative control: insert an unconditional runtime return at the start of `seal_file_for_disconnect` only, rebuild release libtest, and observe the real pending-input assertion failure below. Restore exact bytes SHA `edf8abdecbaf86979def8237bef92cbde35289327c92f6bfef673a3f854bda74` and mode 0644, verify the full source freeze, and replay the SAME saved positive binary. The negative is exit 101 from the assertion, not a compile/setup error. Shared target libtest now contains the negative; use saved positive for replay until the next positive test build.

### t2-t3-debug-retry-fmt-v7

```json
{
  "argv": [
    "/home/asaomaro/.cargo/bin/cargo",
    "fmt",
    "--",
    "--check"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 5.746,
  "log_sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
}
```

```text

```

### t2-t3-debug-retry-tui-v7

```json
{
  "argv": [
    "/usr/bin/timeout",
    "240s",
    "/home/asaomaro/.cargo/bin/cargo",
    "test",
    "--release",
    "--locked",
    "-p",
    "sodashitsu-tui",
    "--lib"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 62.056,
  "log_sha256": "1062bffcf50cf1dbbd3eed94736da2d31dadea525c443fa7b308fba605aac471"
}
```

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
   --> crates/tui/src/connection/tab.rs:895:19
    |
859 | impl TabConnection {
    | ------------------ method in this implementation
...
895 |     pub(crate) fn observes_questions(&self) -> bool {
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

warning: `sodashitsu-tui` (lib test) generated 12 warnings
    Finished `release` profile [optimized] target(s) in 59.55s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/a5c47deeab1c1069/out/sodashitsu_tui-a5c47deeab1c1069)

running 347 tests
test clipboard::tests::chooses_the_supported_mime_in_preference_order ... ok
test clipboard::tests::requires_one_named_seat_from_the_compositor ... ok
test clipboard::tests::builds_the_wayland_commands_from_fixed_arguments ... ok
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
test connection::git::tests::four_public_git_reads_send_scoped_correlated_bodies ... ok
test connection::git::tests::status_404_is_not_a_stopped_pane_and_cancel_drops_the_socket ... ok
test connection::git::tests::envelopes_and_payloads_are_correlated_and_bounded ... ok
test connection::git::tests::scoped_git_routes_pin_physical_connection_and_keep_body ... ok
test connection::git::tests::scoped_status_checks_run_and_pane_identity ... ok
test connection::git::tests::scoped_post_preserves_error_codes_and_bounds_streamed_body ... ok
test connection::machine::tests::only_enabled_online_rows_produce_expected_physical_binding ... ok
test connection::machine::tests::owned_http_body_limit_and_cancel_drop_the_unix_stream ... ok
test connection::machine::tests::scope_rejects_each_changed_identity_and_invalid_capabilities ... ok
test connection::machine::tests::catalog_rejects_duplicate_rows_and_noncanonical_ids ... ok
test connection::pane_arrangement::tests::begin_checks_owner_and_stopped_selection_with_other_live_run ... ok
test connection::pane_arrangement::tests::prepare_checks_runs_no_change_and_replace_hidden_live ... ok
test connection::pane_arrangement::tests::rejects_wrong_status_operation_and_unsorted_runs ... ok
test connection::pane_management::tests::before_requires_the_original_layout_selection_and_runs ... ok
test connection::pane_arrangement::tests::http_accepts_large_valid_reply_and_rejects_above_128k ... ok
test connection::pane_management::tests::strict_status_shape_operation_and_timeout_classification ... ok
test connection::pane_transfer::tests::malformed_and_wrong_operation_are_unknown ... ok
test connection::pane_transfer::tests::begun_rejects_duplicate_workspaces_and_long_labels ... ok
test connection::schedules::tests::only_a_valid_current_error_is_an_explicit_rejection ... ok
test connection::pane_transfer::tests::prepared_binds_owner_destination_reserved_and_selected_run ... ok
test connection::tab::graph::tests::late_older_attempt_or_phase_cannot_replace_confirmed_receipt ... ok
test connection::tab::graph::tests::timed_out_form_request_still_drains_its_late_reply ... ok
test connection::tab::graph::tests::watch_coalesces_and_discards_a_read_older_than_the_notification ... ok
test connection::schedules::tests::revisions_reject_stale_snapshots_but_new_connections_start_fresh ... ok
test connection::pane_management::tests::real_pane_http_preserves_grant_and_nullable_and_bounds_response ... ok
test connection::tab::inbox::tests::closing_pending_then_reopening_ignores_both_old_replies_and_old_events ... ok
test connection::tab::inbox::tests::malformed_initial_and_active_events_are_not_empty_success ... ok
test connection::tab::inbox::sort_tests::occurred_time_descending_then_uuid_and_unknown_last ... ok
test connection::tab::questions::tests::current_id_and_origin_are_required_and_response_is_sent_once ... ok
test connection::tab::questions::tests::invalid_input_retains_current_question_and_unknown_outcome_clears_it ... ok
test connection::tab::questions::tests::replies_with_presentation_and_repeated_list_ids_are_rejected ... ok
test connection::tab::inbox::tests::unsubscribe_ack_requires_exact_matching_watch_and_a_success_result ... ok
test connection::tab::tests::an_exact_terminal_is_located_in_its_workspace_even_when_not_active ... ok
test connection::tab::tests::one_packet_header_borrows_event_and_identity_without_choosing_a_frame_target_early ... ok
test connection::tab::tests::pane_candidate_does_not_replace_original_run_proof ... ok
test connection::tab::tests::input_and_control_replies_do_not_consume_one_another ... ok
test connection::tab::questions::tests::changes_during_a_read_refresh_the_list_before_presenting ... ok
test connection::tab::tests::restore_empty_and_changed_run_require_explicit_selection ... ok
test connection::tab::tests::tab_selection_uses_the_current_workspaces_order_and_wraps ... ok
test clipboard::tests::reaps_a_real_helper_before_returning_from_cancel ... ok
test connection::tab::tests::workspace_choices_use_the_rendered_order_and_keep_the_shown_identity ... ok
test connection::tab::tests::input_requires_the_acknowledged_target_and_run ... ok
test connection::tab::waiting::decisions::tests::an_early_snapshot_after_timeout_cannot_release_the_write ... ok
test connection::tab::waiting::decisions::tests::an_explicit_failure_waits_for_a_read_and_a_replacement_can_stay_blocked ... ok
test connection::tab::tests::label_metadata_does_not_change_selection_proof ... ok
test connection::tab::waiting::decisions::tests::receipt_and_publication_must_both_arrive_in_either_order ... ok
test connection::tab::waiting::tests::labels_cover_all_workspaces_and_track_membership_changes ... ok
test connection::tab::waiting::tests::waiting_subscribes_once_and_ignores_another_watch_and_older_snapshots ... ok
test connection::tab_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::tab::tests::arrangement_candidate_can_verify_before_paint_without_replacing_expected_run ... ok
test connection::tab::tests::unrelated_tabs_do_not_rebind_the_selected_geometry ... ok
test connection::tab_management::tests::response_requires_status_and_operation_to_match ... ok
test connection::tab::tests::retired_file_reply_does_not_steal_input_or_frames_on_real_socket ... ok
test connection::tests::endpoint_accepts_only_a_numeric_loopback_origin_with_a_port ... ok
test connection::schedules::tests::timestamps_preserve_original_and_resolve_offsets_and_dst ... ok
test connection::tests::input_reply_requires_the_exact_request_and_accepted_bytes ... ok
test connection::tests::response_requires_the_current_request_and_does_not_print_peer_messages ... ok
test connection::workspace_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test file_source::tests::framed_protocol_handles_short_reads_and_limits ... ok
test connection::workspace_management::tests::strict_context_and_result_classification ... ok
test file_source::tests::invalid_start_does_not_occupy_source_slot ... ok
test graphics::tests::charges_are_shared_and_released_with_last_owner ... ok
test graphics::tests::kitty_chunks_are_bounded_and_place_below_text ... ok
test graphics::tests::ancillary_and_indexed_transparency_are_decoded_without_metadata ... ok
test connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit ... ok
test graphics::tests::png_decode_rejects_trailing_bytes_and_preserves_alpha ... ok
test graphics::tests::sixel_work_limit_applies_across_images ... ok
test input::scrollback::tests::encodes_only_supported_tracking_and_coordinate_ranges ... ok
test input::scrollback::tests::sgr_is_bounded_and_retains_epoch ... ok
test input::tests::a_local_prefix_has_a_deadline_even_without_another_key ... ok
test input::tests::a_split_paste_opener_or_utf8_key_is_unfinished_input ... ok
test input::tests::an_ambiguous_escape_probe_does_not_consume_new_bracket_text ... ok
test input::tests::all_lowercase_bracket_text_survives_a_stale_escape_probe ... ok
test input::tests::an_incomplete_csi_from_before_activation_keeps_later_plain_text ... ok
test file_source::tests::source_pins_inode_and_checks_empty_and_last_block ... ok
test input::tests::an_unconfirmed_control_probe_releases_new_typing_and_keeps_local_quit ... ok
test input::tests::an_oversized_unconfirmed_string_releases_the_ordinary_bytes ... ok
test input::tests::another_typing_fragment_cannot_extend_the_ambiguous_control_deadline ... ok
test input::tests::committed_text_control_keys_and_utf8_survive_split_reads ... ok
test input::tests::cycles_only_for_active_prefix_keys_and_discards_a_started_old_paste ... ok
test file_source::tests::source_recheck_rejects_change_and_non_regular ... ok
test input::tests::delayed_paste_keeps_the_original_eligibility_and_its_body_boundary ... ok
test input::tests::extended_characters_use_ordinary_terminal_bytes_at_every_split ... ok
test input::tests::extended_local_chords_use_the_original_modifiers_and_input_boundary ... ok
test input::tests::delayed_reports_never_turn_into_pane_keys ... ok
test input::tests::fragmented_terminal_string_replies_are_consumed_through_the_terminator ... ok
test input::tests::each_partial_paste_start_remains_blocked_at_activation_even_after_timeout ... ok
test input::tests::graph_window_extended_commands_are_not_folded_into_terminal_keys ... ok
test input::tests::encoding_uses_the_committed_pane_modes_and_a_single_paste_request ... ok
test input::tests::incomplete_keys_and_paste_from_before_the_first_paint_are_not_replayed ... ok
test input::tests::even_the_two_byte_csi_introducer_can_hold_a_late_reply ... ok
test input::tests::malformed_paste_has_no_transferable_body ... ok
test input::tests::extended_characters_drop_invalid_formats_and_do_not_copy_response_bytes ... ok
test input::tests::paste_is_literal_even_across_a_split_end_marker ... ok
test input::tests::ordinary_cursor_and_status_reports_are_not_keys ... ok
test input::tests::split_sgr_uses_the_epoch_at_its_first_escape ... ok
test input::tests::stale_escape_leaves_unrecognized_string_introducers_as_typing ... ok
test input::tests::overlong_terminal_replies_discard_their_tails_without_buffering ... ok
test graphics::tests::sixel_respects_pixel_bounds_and_transparency ... ok
test input::tests::extended_characters_started_before_activation_are_discarded_as_units ... ok
test input::tests::oversized_paste_discards_the_entire_body_and_recovers_once ... ok
test input::tests::string_reports_keep_every_split_across_activation ... ok
test input::tests::only_live_unwrapped_control_v_is_a_clipboard_request ... ok
test interactive::tests::arrangement_chord_and_replace_confirmation_require_distinct_reads ... ok
test input::tests::real_string_reports_can_still_complete_after_activation_in_separate_reads ... ok
test interactive::tests::batch_preserves_key_mouse_and_release_order_and_old_mouse_bytes ... ok
test input::tests::tab_management_overlay_escape_and_paste_remain_distinct ... ok
test interactive::tests::cancelling_reserved_file_preserves_only_queued_normal_input ... ok
test interactive::tests::clipboard_reserves_its_position_and_releases_unused_capacity ... ok
test interactive::tests::file_ack_and_rejection_release_reservation_unknown_discards_old_queue ... ok
test interactive::tests::file_chord_preserves_prior_read_and_reservation_orders_later_input ... ok
test input::tests::timing_out_an_activation_probe_preserves_a_split_utf8_character ... ok
test interactive::tests::fills_the_byte_limit_without_truncating_or_merging_pastes ... ok
test interactive::tests::fixed_pane_chord_notifies_and_preserves_same_read_input ... ok
test connection::tab::graph::tests::obsolete_large_read_results_are_evicted_before_mutation_results ... ok
test input::tests::waits_for_escape_and_sequences_then_routes_only_keys ... ok
test interactive::tests::a_painted_stopped_tab_enables_only_local_navigation ... ok
test interactive::tests::fork_modal_consumes_only_a_fresh_confirm_or_cancel_and_never_pastes ... ok
test interactive::tests::an_unfinished_outer_paste_is_not_an_idle_input ... ok
test interactive::tests::git_overlay_quarantines_paste_mouse_and_preexisting_input ... ok
test interactive::tests::graph_extended_printable_keys_are_local_form_input ... ok
test input::tests::split_malformed_extended_input_is_discarded_before_the_next_key ... ok
test interactive::tests::graph_window_keeps_split_paste_and_close_in_the_window_batch ... ok
test interactive::tests::graph_extended_entry_and_tag_keys_preserve_modifiers ... ok
test interactive::tests::history_overlay_routes_keys_and_never_pastes_into_pane ... ok
test interactive::tests::graph_overlay_quarantines_existing_input_and_routes_paste_locally ... ok
test interactive::tests::machine_open_discards_the_whole_read_and_partial_paste ... ok
test interactive::tests::focus_direction_requires_a_running_workspace_view_and_unmodified_keys ... ok
test interactive::tests::batch_keeps_first_boundary_candidates_in_order ... ok
test interactive::tests::machine_reopen_rejects_backlog_and_keeps_fresh_disconnected_controls ... ok
test interactive::tests::machine_reopen_requires_both_chord_bytes_to_be_eligible ... ok
test interactive::tests::mouse_budget_counts_in_flight_and_only_coalesces_adjacent_matching_moves ... ok
test interactive::tests::only_a_painted_workspace_tab_accepts_the_zoom_chord ... ok
test interactive::tests::machine_open_quarantines_partial_paste_and_utf8_across_reads ... ok
test interactive::tests::ownership_switch_clears_opening_gate_and_new_input_works ... ok
test interactive::tests::machine_picker_and_disconnected_keep_cancel_open_and_quit_local ... ok
test interactive::tests::pane_chord_and_confirmation_batches_are_distinct ... ok
test interactive::tests::question_form_extended_text_and_edit_keys_are_delivered_without_alt_or_meta ... ok
test interactive::tests::only_enabled_ready_input_routes_unmodified_tab_navigation_keys ... ok
test interactive::tests::opening_gate_discards_keys_but_keeps_quit_and_cancel ... ok
test interactive::tests::question_form_redraw_preserves_edits_and_marks_old_decisions ... ok
test interactive::tests::queues_at_most_one_active_request_and_bounds_pending_jobs ... ok
test interactive::tests::question_keys_use_the_painted_overlay_and_reject_modified_enter ... ok
test interactive::tests::question_form_stale_escape_and_split_extended_key_stay_stale ... ok
test interactive::tests::question_form_batches_keys_and_pastes_and_drops_pre_paint_bytes ... ok
test interactive::tests::selection_pause_preserves_working_capacity_and_discards_queued_input ... ok
test interactive::tests::question_form_long_utf8_paste_across_reads_is_bounded ... ok
test interactive::tests::schedule_overlay_keeps_keys_and_multiline_paste_out_of_pane ... ok
test interactive::tests::tab_management_chords_reach_fixed_and_stopped_tabs ... ok
test interactive::tests::splits_require_a_painted_workspace_tab_and_unmodified_direction_keys ... ok
test interactive::tests::waiting_list_uses_the_existing_hotkey_and_a_separate_input_boundary ... ok
test interactive::tests::workspace_picker_consumes_only_local_keys_after_it_is_displayed ... ok
test navigation::tests::directional_neighbours_use_the_closest_matching_split_and_first_running_leaf ... ok
test navigation::tests::uses_the_split_order_and_skips_apps_in_the_current_tab ... ok
test interactive::tests::worktree_branch_editor_preserves_key_order_and_consumes_bracketed_paste ... ok
test interactive::tests::tab_management_overlays_consume_keys_pastes_and_cancel ... ok
test projection::tests::current_row_metadata_is_required_and_consistent ... ok
test projection::tests::native_commit_ignores_optional_graphics_and_paints_text ... ok
test projection::tests::decodes_the_event_independently_of_order_without_relaxing_the_object_format ... ok
test projection::tests::native_trailing_tab_is_trimmed_for_copy_search_and_line_end ... ok
test projection::tests::compact_row_keys_preserve_the_exact_spelling_and_support_other_text_keys ... ok
test projection::tests::missing_graphics_clears_previously_drawable_image ... ok
test projection::tests::rejects_wrong_run_incomplete_and_unsafe_rows_before_publishing ... ok
test projection::tests::metadata_exhaustion_keeps_text_and_later_graphics_recover ... ok
test projection::tests::search_repeats_in_both_directions_and_wraps ... ok
test projection::tests::search_wraps_back_to_a_single_match ... ok
test projection::tests::graphics_plan_requires_complete_visible_cells_and_preserves_wide_text ... ok
test projection::tests::tab_cursor_maps_into_the_visible_region_and_respects_hidden_or_clipped_cells ... ok
test projection::tests::browse_geometry_uses_same_rows_for_hits_and_graphics ... ok
test projection::tests::uses_the_active_buffer_and_keeps_the_cursor_in_a_short_viewport ... ok
test projection::tests::commits_current_producer_rows_and_reuses_only_referenced_delta_rows ... ok
test projection::tests::tab_pane_paints_only_its_assigned_cells_and_clips_a_wide_edge ... ok
test projection::tests::copy_distinguishes_padding_real_space_and_combining_glyphs ... ok
test projection::tests::an_already_classified_frame_still_checks_its_tag_and_complete_transaction ... ok
test projection::tests::scrollback_selection_copy_wrap_unicode_search_and_stale_keys ... ok
test tab_layout::tests::splits_nested_axes_with_the_existing_rounding_and_keeps_one_global_header ... ok
test tab_layout::tests::zoom_uses_the_entire_grid_and_tiny_regions_never_underflow ... ok
test projection::tests::preserves_combining_marks_on_a_producer_tab_and_rejects_extra_base_glyphs ... ok
test tty::tests::aborted_frame_ledger_retains_only_targeted_cleanup ... ok
test tty::tests::an_incomplete_cursor_reply_does_not_consume_the_quit_prefix ... ok
test tty::tests::capability_evidence_is_bounded_and_exact ... ok
test projection::tests::unchanged_graphics_reuses_current_asset_and_bad_png_keeps_only_marker ... ok
test tty::tests::image_candidates_require_explicit_sixel_and_no_multiplexer ... ok
test tty::tests::kitty_probe_is_a_decodable_png ... ok
test tty::tests::mode_queries_ignore_partial_and_unrelated_input ... ok
test projection::tests::graphics_plan_uses_active_buffer_and_excludes_history ... ok
test projection::tests::selection_rejects_changed_intermediate_row_and_clamps_top_after_resize ... ok
test projection::tests::graphics_browse_horizontal_clip_uses_source_and_destination_columns ... ok
test tty::tests::mouse_lease_restores_exclusive_tracking_and_encoding ... ok
test tty::tests::contradictory_mouse_replies_fall_back_or_roll_back ... ok
test tty::tests::mouse_replies_keep_unsupported_and_permanent_states_distinct ... ok
test projection::tests::invalid_or_missing_graphics_does_not_discard_text_commit ... ok
test projection::tests::invalid_reused_width_and_repeated_keys_leave_the_previous_snapshot_available ... ok
test tty::tests::mouse_permanent_conflict_never_changes_the_terminal ... ok
test tty::tests::osc_copy_survives_caller_cancellation_before_restore ... ok
test tty::tests::mouse_mismatched_verification_rolls_back_and_checks_previous_modes ... ok
test file_source::tests::host_poll_reply_retains_partial_header_and_body_across_cancellation ... ok
test tty::tests::pane_image_candidates_respect_other_panes_ownership ... ok
test view::tab::agent_fork::branch::tests::branch_editing_preserves_unicode_boundaries_and_rejects_invalid_pastes ... ok
test view::tab::agent_fork::notice::tests::notice_result_and_reason_precede_the_long_checkout_path ... ok
test view::tab::agent_fork::tests::exiting_retires_the_notice_before_waiting_for_the_clipboard ... ok
test view::tab::agent_fork::tests::leaving_before_a_fork_result_is_drawn_preserves_the_receipt ... ok
test tty::tests::resize_discards_stale_replies_even_if_grid_returns_and_timeout_is_final ... ok
test view::tab::agent_fork::worktree::tests::path_on_exit_is_escaped_and_branch_view_does_not_split_a_character ... ok
test tty::tests::resize_reports_inside_a_paste_started_before_capability_are_ignored ... ok
test view::tab::file_transfer::tests::confirmation_is_one_fresh_unmodified_key ... ok
test view::tab::file_transfer::tests::remote_hold_is_remaining_time_and_never_zero_or_late ... ok
test projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe ... ok
test view::tab::file_transfer::tests::editor_add_delete_and_inspect_boundaries ... ok
test view::tab::file_transfer::tests::sent_prefix_alone_gets_ack_or_unknown ... ok
test view::tab::git::tests::distinct_same_path_rows_and_navigation_are_preserved ... ok
test view::tab::file_transfer::tests::paste_keeps_complete_ordered_paths_and_quotes ... ok
test view::tab::git::tests::enter_then_escape_in_one_batch_clears_unsent_read ... ok
test view::tab::file_transfer::tests::target_identity_allows_new_buffer_but_not_new_run_or_socket ... ok
test view::tab::git::tests::history_pan_and_selection_survive_a_diff_round_trip ... ok
test view::tab::git::tests::remote_refresh_keeps_the_same_diff_on_ordinary_failure_and_invalidates_on_owner_loss ... ok
test view::tab::git::tests::diff_scroll_and_control_characters_are_safe ... ok
test view::tab::git::tests::repository_disappearance_clears_all_cached_content ... ok
test view::tab::git::tests::changing_mode_or_back_invalidates_all_older_reads ... ok
test view::tab::git::tests::switching_diff_never_displays_previous_patch_while_loading ... ok
test view::tab::graph::connection_render_tests::both_link_and_fork_connect_to_the_correct_side_after_nodes_are_drawn ... ok
test view::tab::git::tests::remote_git_heading_identifies_the_selected_machine ... ok
test view::tab::graph::forms::tests::add_requires_separate_review_and_freezes_payload ... ok
test view::tab::graph::forms::tests::app_only_tabs_remain_targets_but_apps_never_become_endpoint_choices ... ok
test view::tab::graph::forms::tests::conflict_reads_again_and_preserves_draft_without_resending ... ok
test view::tab::git::tests::local_project_invalidation_keeps_diff_back_then_close_and_notice ... ok
test view::tab::graph::connection_render_tests::vertically_separated_nodes_keep_both_routes_visible_in_final_cells ... ok
test view::tab::graph::forms::tests::escape_during_add_closes_without_losing_payload_or_late_receipt ... ok
test view::tab::graph::forms::tests::paste_only_edits_text_and_narrow_output_filters_controls ... ok
test view::tab::graph::forms::tests::review_transition_fences_the_tail_of_a_single_batch ... ok
test view::tab::graph::connection_render_tests::visible_node_text_keeps_child_counts_and_distinguishes_apps ... ok
test view::tab::graph::forms::tests::late_update_reply_does_not_fence_current_form_input ... ok
test view::tab::graph::forms::tests::stale_graph_cannot_confirm_mutation ... ok
test view::tab::graph::forms::tests::text_cursor_edits_unicode_without_executing_pasted_enter ... ok
test view::tab::graph::layout::tests::labels_strip_terminal_and_direction_controls_and_clip_wide_characters ... ok
test view::tab::graph::layout::tests::resize_invalidates_gesture_and_extreme_segments_are_clipped ... ok
test view::tab::graph::forms::tests::unknown_never_continues_and_partial_requires_explicit_action ... ok
test view::tab::graph::window::tests::mouse_coordinates_are_limited_to_the_window_and_exclude_history ... ok
test view::tab::graph::tests::ids_names_keyboard_and_narrow_screen_are_visible_without_control_injection ... ok
test view::tab::graph::window::tests::queued_mouse_requires_a_sent_press_and_current_generation ... ok
test view::tab::history::tests::changed_project_cannot_be_restored_by_changing_it_back ... ok
test view::tab::graph::layout::tests::node_and_background_drags_survive_own_redraw_and_never_click_after_motion ... ok
test view::tab::history::tests::child_focus_then_explicit_return_to_original_is_not_overwritten ... ok
test view::tab::history::tests::display_treats_session_fields_as_text ... ok
test view::tab::history::tests::focus_change_then_return_invalidates_the_original_selection ... ok
test view::tab::history::tests::selection_is_cleared_after_connection_failure ... ok
test view::tab::inbox::tests::details_extend_collisions_ignore_duplicates_and_obey_width ... ok
test view::tab::inbox::tests::identity_reconciliation_retains_selection_across_reordering ... ok
test view::tab::history::tests::path_pages_distinguish_equal_tails_and_return_to_tail ... ok
test view::tab::history::tests::narrow_view_keeps_selected_title_path_tail_and_utc_time ... ok
test view::tab::inbox::tests::strips_terminal_controls_and_bidi_but_keeps_unicode ... ok
test view::tab::inbox::tests::missing_and_future_occurrence_are_unknown ... ok
test view::tab::inbox::tests::moved_or_replaced_row_clears_selection_without_auto_selecting_another ... ok
test projection::tests::enforces_frame_transaction_and_combined_retention_limits ... ok
test connection::machine::tests::remote_legacy_http_rejects_before_connecting_to_a ... ok
test connection::git::tests::unsupported_remote_starts_no_git_or_status_or_project_connection ... ok
test view::tab::machine::ownership_tests::managed_child_requires_exact_new_run_and_layout_before_display ... ok
test connection::pane_arrangement::tests::http_sends_once_and_preserves_grant ... ok
test view::tab::machine::ownership_tests::remote_git_capability_gates_open_before_input_is_suspended ... ok
test view::tab::machine::ownership_tests::file_returning_reserves_only_after_restored_frame_ack_and_starts_recheck ... ok
test view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key ... ok
test view::tab::machine::ownership_tests::remote_unsupported_git_keeps_same_read_keys_for_the_current_pane ... ok
test view::tab::machine::ownership_tests::file_chunk_and_credit_events_only_write_when_heading_changes ... ok
test view::tab::machine::ownership_tests::arrangement_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::ownership_tests::redisplaying_same_tab_keeps_tab_return_but_changing_scope_clears_it ... ok
test view::tab::machine::ownership_tests::tab_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys ... ok
test view::tab::machine::ownership_tests::workspace_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::ownership_tests::real_viewer_quarantines_the_whole_browse_boundary_read ... ok
test view::tab::machine::ownership_tests::workspace_management_start_quarantines_same_read ... ok
test view::tab::machine::ownership_tests::unsupported_workspace_management_keeps_same_read_keys ... ok
test tty::tests::mouse_interrupted_setting_keeps_restoration_ledger ... ok
test view::tab::machine::ownership_tests::real_viewer_rail_drag_clamps_outside_and_does_not_mix_gestures ... ok
test view::tab::machine::ownership_tests::transfer_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::tests::cancelled_candidate_keeps_disconnected_origin_reason_and_target ... ok
test view::tab::machine::tests::catalog_failure_keeps_local_and_reconnect_distinguishes_offline_from_changed ... ok
test view::tab::machine::tests::list_follows_cursor_and_filters_control_characters ... ok
test view::tab::machine::tests::unauthorized_while_picking_overrides_live_and_cancel_does_not_restore ... ok
test view::tab::machine::tests::picker_transport_keeps_live_restorable_and_preserves_disconnected_reason ... ok
test view::tab::pane_arrangement::tests::phase_transition_drops_same_read_and_replace_requires_single_y ... ok
test view::tab::pane_arrangement::tests::frame_identifies_source_peer_edge_and_scrolls_to_last_of_64 ... ok
test view::tab::pane_arrangement::tests::ratio_uses_nearest_axis_and_draft ... ok
test view::tab::machine::tests::same_target_from_another_realm_is_not_the_same_clipboard_owner ... ok
test view::tab::pane_management::tests::close_accepts_only_a_distinct_physical_y_read ... ok
test view::tab::pane_transfer::tests::confirmation_requires_one_fresh_key_and_rejects_paste ... ok
test view::tab::pane_transfer::tests::colliding_ids_show_enlarge_and_block_confirmation_but_allow_cancel ... ok
test view::tab::pane_transfer::tests::five_rows_show_identity_before_long_names_and_cancel_survives_small_size ... ok
test view::tab::questions::form::tests::empty_optional_text_is_omitted_without_dropping_empty_edit_or_showing_condition ... ok
test view::tab::pane_arrangement::tests::replace_n_cancels_even_when_read_contains_other_keys ... ok
test view::tab::pane_transfer::tests::kind_transition_discards_tail_and_collision_ids_extend ... ok
test view::tab::questions::form::tests::form_view_handles_conditions_other_comments_rank_table_and_paste ... ok
test view::tab::questions::form::tests::optional_empty_multi_is_omitted_and_blank_other_is_rejected ... ok
test view::tab::questions::form::tests::long_text_cursor_is_visible_after_edit_and_manual_scroll ... ok
test view::tab::questions::form::tests::same_read_edits_keep_draft_and_discard_decisions_without_validation ... ok
test view::tab::questions::form::tests::tiny_terminal_and_resize_preserve_draft_and_focus ... ok
test view::tab::questions::form::tests::oversize_paste_does_not_modify_draft_and_sets_error ... ok
test view::tab::questions::form::tests::focused_choice_rank_and_table_rows_follow_keyboard ... ok
test view::tab::schedule::tests::multiline_body_wraps_and_keeps_the_cursor_line_visible ... ok
test view::tab::schedule::tests::delete_confirmation_is_bound_to_selected_id ... ok
test view::tab::schedule::tests::multiline_paste_and_escape_are_local_to_edit ... ok
test view::tab::questions::tests::question_text_wraps_to_cells_and_only_prints_text ... ok
test view::tab::schedule::tests::save_reply_cannot_close_a_draft_changed_while_saving ... ok
test view::tab::scrollback::tests::owner_distinguishes_realm_socket_scope_run_and_buffer ... ok
test view::tab::schedule::tests::delayed_save_and_other_operations_do_not_close_a_new_draft ... ok
test view::tab::tab_management::draft::tests::unicode_editing_rejects_whole_invalid_insert ... ok
test view::tab::tests::frame_queue_allows_another_pane_but_rejects_same_owner_or_pause ... ok
test view::tab::waiting::tests::same_rank_cannot_select_a_different_live_notice ... ok
test view::tab::workspace_management::tests::confirmation_shows_impact_and_sanitizes_label ... ok
test view::tab::tests::ack_waits_for_the_cursor_tail_of_the_same_frame ... ok
test view::tab::tests::graphics_frame_failure_or_signal_never_acknowledges ... ok
test view::tab::tab_management::tests::confirmation_is_explicit_and_labels_cannot_inject_terminal_commands ... ok
test view::tab::tests::history_admission_rejects_queued_run_events ... ok
test view::tab::machine::ownership_tests::file_reply_wakes_its_own_lane_and_unowned_reply_is_rejected ... ok
test view::tab::workspace_management::tests::workspace_return_is_scoped_to_the_child_and_focus_races_fail ... ok
test view::tests::heading_marks_use_the_filtered_visible_width ... ok
test view::tests::an_expired_projection_is_ready_before_the_timer_driver_ticks ... ok
test view::tests::resize_during_ack_waits_for_the_same_send_once ... ok
test view::tests::pre_ack_rejects_queued_and_unexpected_frames_before_following_invalidation ... ok
test view::tab::machine::ownership_tests::real_viewer_discards_browse_when_the_same_run_changes_buffer ... ok
test view::tab::machine::ownership_tests::overlay_return_republishes_current_owner_and_file_chord_reopens_after_input ... ok
test view::tab::machine::ownership_tests::real_viewer_cursor_respects_the_shared_body_and_rail ... ok
test view::tab::machine::ownership_tests::real_viewer_preserves_same_read_key_and_mouse_order ... ok
test projection::tests::large_wire_with_many_valid_spans_draws_within_metadata_budget ... ok
test view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input ... ok
test view::tab::machine::ownership_tests::remote_file_pipeline_waits_for_all_chunk_acks_before_one_commit ... ok
test tty::tests::mouse_unanswered_queries_do_not_start_a_lease ... ok
test view::tab::machine::ownership_tests::failed_remote_source_cancels_old_stage_and_keeps_normal_input_usable ... ok
test projection::tests::selection_limit_does_not_allow_a_partial_copy ... ok
test tty::tests::osc_zero_byte_write_is_not_sent ... ok
test view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output ... ok
test view::tab::tests::graphics_frame_writes_the_tty_tail_before_acknowledging ... ok
test tty::tests::osc_partial_write_is_unknown_and_terminates_the_string ... ok
test projection::tests::copy_and_search_stop_at_their_independent_budgets ... ok
test tty::tests::restores_the_actual_tty_after_a_blocked_draw ... ok

test result: ok. 347 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.44s


```

### t2-t3-negative-seal-v7

```json
{
  "argv": [
    "/usr/bin/timeout",
    "180s",
    "/home/asaomaro/.cargo/bin/cargo",
    "test",
    "--release",
    "--locked",
    "-p",
    "sodashitsu-tui",
    "--lib",
    "view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output",
    "--",
    "--exact"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 101,
  "elapsed_seconds": 50.865,
  "log_sha256": "5b50837dee71e0e81375ab433b66b0ca51d6ffc5b822b01c0f1693904651b411"
}
```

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
   --> crates/tui/src/connection/tab.rs:895:19
    |
859 | impl TabConnection {
    | ------------------ method in this implementation
...
895 |     pub(crate) fn observes_questions(&self) -> bool {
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

warning: `sodashitsu-tui` (lib test) generated 12 warnings
    Finished `release` profile [optimized] target(s) in 50.67s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/a5c47deeab1c1069/out/sodashitsu_tui-a5c47deeab1c1069)

running 1 test
test view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output ... FAILED

failures:

---- view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output stdout ----

thread 'view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output' (2620843) panicked at crates/tui/src/view/tab/machine/ownership_tests.rs:2386:13:
assertion failed: viewer.signals.input.as_ref().unwrap().input_idle()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 346 filtered out; finished in 0.13s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`

```

### t2-t3-same-fixed-seal-v7

```json
{
  "argv": [
    ".git/aidev-notification-fixtures/tui-file-transfer-primary/t2-t3-fixed-tests-v7/tui-tests",
    "view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output",
    "--exact"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 0.194,
  "log_sha256": "6ed89f80af4451cea81eab63f8ab1f43b3e4963a7ca86cb3f38087a616bc2c92"
}
```

```text

running 1 test
test view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 346 filtered out; finished in 0.19s


```

### t2-t3-file-exit-code-v7

```json
{
  "argv": [
    "/usr/bin/timeout",
    "360s",
    "/home/asaomaro/.cargo/bin/cargo",
    "test",
    "--release",
    "--locked",
    "-p",
    "sodashitsu-server",
    "--bin",
    "soda",
    "file_exit_tests::file_report_preserves_original_error_exit_code",
    "--",
    "--exact"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 138.825,
  "log_sha256": "cf913f033fc64a3a465e68e2ae688d99968de584079447512e17349e9657f534"
}
```

```text
   Compiling sodashitsu-workspace-files v0.1.0 (/workspaces/sodashiitsu-rust/crates/workspace-files)
warning: unused import: `STANDARD`
 --> third_party/alacritty_terminal/src/term/kitty_graphics.rs:5:69
  |
5 |     engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
  |                                                                     ^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

   Compiling sodashitsu-artifacts v0.1.0 (/workspaces/sodashiitsu-rust/crates/artifacts)
   Compiling sodashitsu-agent-usage v0.1.0 (/workspaces/sodashiitsu-rust/crates/agent-usage)
warning: `alacritty_terminal` (lib) generated 1 warning (run `cargo fix --lib -p alacritty_terminal` to apply 1 suggestion)
   Compiling sodashitsu-management-client v0.1.0 (/workspaces/sodashiitsu-rust/crates/management-client)
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
   Compiling sodashitsu-agent-observation v0.1.0 (/workspaces/sodashiitsu-rust/crates/agent-observation)
   Compiling sodashitsu-preview-helper v0.1.0 (/workspaces/sodashiitsu-rust/crates/preview-helper)
   Compiling sodashitsu-work-inspection v0.1.0 (/workspaces/sodashiitsu-rust/crates/work-inspection)
   Compiling sodashitsu-tui v0.1.0 (/workspaces/sodashiitsu-rust/crates/tui)
   Compiling sodashitsu-tasks v0.1.0 (/workspaces/sodashiitsu-rust/crates/tasks)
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
   --> crates/tui/src/connection/tab.rs:895:19
    |
859 | impl TabConnection {
    | ------------------ method in this implementation
...
895 |     pub(crate) fn observes_questions(&self) -> bool {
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

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
warning: unused import: `OriginHints`
 --> crates/server/src/runtime/panes/pane_management.rs:7:43
  |
7 |     CloseImpact, ClosePlan, DisplayedRun, OriginHints, PaneLabelCheck,
  |                                           ^^^^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-tui` (lib) generated 14 warnings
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
    Finished `release` profile [optimized] target(s) in 2m 18s
     Running unittests src/bin/soda.rs (target/release/build/sodashitsu-server/879f2bfbd2e9f71f/out/soda-879f2bfbd2e9f71f)

running 1 test
test file_exit_tests::file_report_preserves_original_error_exit_code ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s


```

## Debug D1 retry: switch cancellation transport failure

Root found an early return from `suspend_for_switch` before display-only result preservation when WS cancel send fails. The localized catch seals the live file reservation and returns the original Transport. Frozen source `t2-t3-debug-retry-v8`: 1864 files, SHA `f40699b0cda1b50823c4578cf830b7d2b6c694be4ab99dc391cfa06ac31aa21b`. TUI348 passed. Saved SAME positive libtest SHA `70d21033cd513a0f2b215faf00a5a241d1c0b031b6a49c919c9b449b54452de8`, mode0755.

Negative control removes ONLY the localized error catch and restores the preceding `cancel_file(...).await?`. Actual WS begin/commit/close precedes the failure; the expected `viewer.file.is_none()` assertion fails. Restore exact tab.rs bytes SHA `4e13afa88cc9e7b720b62b87995b2be87712571c0eb4044583367996b40bf166` and mode0644, full frozen-manifest check passes, and replay the SAME saved fixed binary. Target libtest now contains the negative; saved v8 is the positive. The existing server-bin exit-code test from v7 tests unchanged report classification; no duplicate full server test was run for the localized TUI catch. All authors stopped before execution.

### t2-t3-debug-retry-tui-v8

```json
{
  "argv": [
    "/usr/bin/timeout",
    "180s",
    "/home/asaomaro/.cargo/bin/cargo",
    "test",
    "--release",
    "--locked",
    "-p",
    "sodashitsu-tui",
    "--lib"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 62.026,
  "log_sha256": "f9489509f6ba99110eb5b0c355bd3760011a8c596ab0c84559ec8e45b94c7bd7"
}
```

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
   --> crates/tui/src/connection/tab.rs:895:19
    |
859 | impl TabConnection {
    | ------------------ method in this implementation
...
895 |     pub(crate) fn observes_questions(&self) -> bool {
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

warning: `sodashitsu-tui` (lib test) generated 12 warnings
    Finished `release` profile [optimized] target(s) in 59.49s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/a5c47deeab1c1069/out/sodashitsu_tui-a5c47deeab1c1069)

running 348 tests
test clipboard::tests::builds_the_wayland_commands_from_fixed_arguments ... ok
test clipboard::tests::chooses_the_supported_mime_in_preference_order ... ok
test clipboard::tests::requires_one_named_seat_from_the_compositor ... ok
test clipboard::tests::selects_the_declared_local_session_and_excludes_ssh_and_wsl ... ok
test connection::clipboard::tests::accepts_only_a_bounded_absolute_image_path_in_the_uploaded_format ... ok
test connection::dropped_file::tests::body_reports_premature_source_close_and_requires_credit ... ok
test connection::dropped_file::tests::lane_bounds_inflight_chunks_and_cancel ... ok
test connection::dropped_file::tests::commit_receipt_loss_and_auth_change_keep_save_uncertain ... ok
test connection::dropped_file::tests::saved_path_requires_current_managed_directory_and_safe_name ... ok
test connection::dropped_file::tests::retired_ids_are_consumed_without_reopening_lane_and_offsets_are_exact ... ok
test connection::git::tests::run_identity_and_unavailable_errors_fail_closed ... ok
test connection::git::tests::scoped_errors_distinguish_confirmed_loss_from_unavailable ... ok
test connection::git::tests::post_rejects_invalid_content_type_and_declared_oversize ... ok
test connection::git::tests::scoped_git_routes_pin_physical_connection_and_keep_body ... ok
test connection::git::tests::scoped_status_checks_run_and_pane_identity ... ok
test connection::git::tests::four_public_git_reads_send_scoped_correlated_bodies ... ok
test connection::git::tests::envelopes_and_payloads_are_correlated_and_bounded ... ok
test connection::git::tests::scoped_post_preserves_error_codes_and_bounds_streamed_body ... ok
test connection::git::tests::status_404_is_not_a_stopped_pane_and_cancel_drops_the_socket ... ok
test connection::machine::tests::catalog_rejects_duplicate_rows_and_noncanonical_ids ... ok
test connection::pane_arrangement::tests::begin_checks_owner_and_stopped_selection_with_other_live_run ... ok
test connection::pane_arrangement::tests::prepare_checks_runs_no_change_and_replace_hidden_live ... ok
test connection::machine::tests::only_enabled_online_rows_produce_expected_physical_binding ... ok
test connection::pane_management::tests::before_requires_the_original_layout_selection_and_runs ... ok
test connection::machine::tests::scope_rejects_each_changed_identity_and_invalid_capabilities ... ok
test connection::pane_management::tests::strict_status_shape_operation_and_timeout_classification ... ok
test connection::machine::tests::owned_http_body_limit_and_cancel_drop_the_unix_stream ... ok
test connection::pane_arrangement::tests::rejects_wrong_status_operation_and_unsorted_runs ... ok
test connection::pane_transfer::tests::begun_rejects_duplicate_workspaces_and_long_labels ... ok
test connection::pane_transfer::tests::malformed_and_wrong_operation_are_unknown ... ok
test connection::schedules::tests::only_a_valid_current_error_is_an_explicit_rejection ... ok
test connection::tab::graph::tests::late_older_attempt_or_phase_cannot_replace_confirmed_receipt ... ok
test connection::tab::graph::tests::timed_out_form_request_still_drains_its_late_reply ... ok
test connection::pane_transfer::tests::prepared_binds_owner_destination_reserved_and_selected_run ... ok
test connection::tab::inbox::tests::closing_pending_then_reopening_ignores_both_old_replies_and_old_events ... ok
test connection::tab::inbox::tests::malformed_initial_and_active_events_are_not_empty_success ... ok
test connection::tab::inbox::tests::unsubscribe_ack_requires_exact_matching_watch_and_a_success_result ... ok
test connection::tab::graph::tests::watch_coalesces_and_discards_a_read_older_than_the_notification ... ok
test connection::schedules::tests::revisions_reject_stale_snapshots_but_new_connections_start_fresh ... ok
test connection::tab::questions::tests::replies_with_presentation_and_repeated_list_ids_are_rejected ... ok
test connection::tab::tests::an_exact_terminal_is_located_in_its_workspace_even_when_not_active ... ok
test connection::pane_arrangement::tests::http_accepts_large_valid_reply_and_rejects_above_128k ... ok
test connection::tab::tests::input_and_control_replies_do_not_consume_one_another ... ok
test connection::tab::tests::input_requires_the_acknowledged_target_and_run ... ok
test connection::tab::tests::label_metadata_does_not_change_selection_proof ... ok
test connection::tab::tests::one_packet_header_borrows_event_and_identity_without_choosing_a_frame_target_early ... ok
test connection::tab::inbox::sort_tests::occurred_time_descending_then_uuid_and_unknown_last ... ok
test connection::tab::questions::tests::current_id_and_origin_are_required_and_response_is_sent_once ... ok
test connection::tab::tests::tab_selection_uses_the_current_workspaces_order_and_wraps ... ok
test connection::tab::tests::unrelated_tabs_do_not_rebind_the_selected_geometry ... ok
test connection::tab::tests::pane_candidate_does_not_replace_original_run_proof ... ok
test connection::tab::tests::workspace_choices_use_the_rendered_order_and_keep_the_shown_identity ... ok
test connection::tab::waiting::tests::waiting_subscribes_once_and_ignores_another_watch_and_older_snapshots ... ok
test connection::tab::tests::restore_empty_and_changed_run_require_explicit_selection ... ok
test connection::tab::questions::tests::changes_during_a_read_refresh_the_list_before_presenting ... ok
test connection::tab::tests::retired_file_reply_does_not_steal_input_or_frames_on_real_socket ... ok
test connection::tab::waiting::decisions::tests::an_early_snapshot_after_timeout_cannot_release_the_write ... ok
test connection::schedules::tests::timestamps_preserve_original_and_resolve_offsets_and_dst ... ok
test connection::pane_management::tests::real_pane_http_preserves_grant_and_nullable_and_bounds_response ... ok
test connection::tab_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::tab::waiting::decisions::tests::an_explicit_failure_waits_for_a_read_and_a_replacement_can_stay_blocked ... ok
test clipboard::tests::reaps_a_real_helper_before_returning_from_cancel ... ok
test connection::tab_management::tests::response_requires_status_and_operation_to_match ... ok
test connection::tab::waiting::decisions::tests::receipt_and_publication_must_both_arrive_in_either_order ... ok
test connection::tab::tests::arrangement_candidate_can_verify_before_paint_without_replacing_expected_run ... ok
test connection::tests::endpoint_accepts_only_a_numeric_loopback_origin_with_a_port ... ok
test connection::tests::input_reply_requires_the_exact_request_and_accepted_bytes ... ok
test connection::tests::response_requires_the_current_request_and_does_not_print_peer_messages ... ok
test connection::tab::waiting::tests::labels_cover_all_workspaces_and_track_membership_changes ... ok
test connection::tab::questions::tests::invalid_input_retains_current_question_and_unknown_outcome_clears_it ... ok
test connection::workspace_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::workspace_management::tests::strict_context_and_result_classification ... ok
test file_source::tests::invalid_start_does_not_occupy_source_slot ... ok
test graphics::tests::charges_are_shared_and_released_with_last_owner ... ok
test file_source::tests::framed_protocol_handles_short_reads_and_limits ... ok
test input::scrollback::tests::encodes_only_supported_tracking_and_coordinate_ranges ... ok
test graphics::tests::sixel_work_limit_applies_across_images ... ok
test graphics::tests::sixel_respects_pixel_bounds_and_transparency ... ok
test graphics::tests::ancillary_and_indexed_transparency_are_decoded_without_metadata ... ok
test input::tests::a_split_paste_opener_or_utf8_key_is_unfinished_input ... ok
test graphics::tests::kitty_chunks_are_bounded_and_place_below_text ... ok
test connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit ... ok
test input::scrollback::tests::sgr_is_bounded_and_retains_epoch ... ok
test input::tests::a_local_prefix_has_a_deadline_even_without_another_key ... ok
test file_source::tests::source_pins_inode_and_checks_empty_and_last_block ... ok
test input::tests::all_lowercase_bracket_text_survives_a_stale_escape_probe ... ok
test input::tests::an_incomplete_csi_from_before_activation_keeps_later_plain_text ... ok
test input::tests::an_ambiguous_escape_probe_does_not_consume_new_bracket_text ... ok
test input::tests::an_oversized_unconfirmed_string_releases_the_ordinary_bytes ... ok
test file_source::tests::source_recheck_rejects_change_and_non_regular ... ok
test input::tests::committed_text_control_keys_and_utf8_survive_split_reads ... ok
test input::tests::cycles_only_for_active_prefix_keys_and_discards_a_started_old_paste ... ok
test graphics::tests::png_decode_rejects_trailing_bytes_and_preserves_alpha ... ok
test input::tests::delayed_paste_keeps_the_original_eligibility_and_its_body_boundary ... ok
test input::tests::an_unconfirmed_control_probe_releases_new_typing_and_keeps_local_quit ... ok
test input::tests::delayed_reports_never_turn_into_pane_keys ... ok
test input::tests::each_partial_paste_start_remains_blocked_at_activation_even_after_timeout ... ok
test input::tests::extended_characters_started_before_activation_are_discarded_as_units ... ok
test input::tests::another_typing_fragment_cannot_extend_the_ambiguous_control_deadline ... ok
test input::tests::extended_characters_use_ordinary_terminal_bytes_at_every_split ... ok
test input::tests::extended_local_chords_use_the_original_modifiers_and_input_boundary ... ok
test input::tests::fragmented_terminal_string_replies_are_consumed_through_the_terminator ... ok
test input::tests::malformed_paste_has_no_transferable_body ... ok
test input::tests::even_the_two_byte_csi_introducer_can_hold_a_late_reply ... ok
test input::tests::extended_characters_drop_invalid_formats_and_do_not_copy_response_bytes ... ok
test input::tests::only_live_unwrapped_control_v_is_a_clipboard_request ... ok
test input::tests::incomplete_keys_and_paste_from_before_the_first_paint_are_not_replayed ... ok
test input::tests::paste_is_literal_even_across_a_split_end_marker ... ok
test input::tests::real_string_reports_can_still_complete_after_activation_in_separate_reads ... ok
test input::tests::encoding_uses_the_committed_pane_modes_and_a_single_paste_request ... ok
test input::tests::split_malformed_extended_input_is_discarded_before_the_next_key ... ok
test input::tests::split_sgr_uses_the_epoch_at_its_first_escape ... ok
test input::tests::ordinary_cursor_and_status_reports_are_not_keys ... ok
test input::tests::stale_escape_leaves_unrecognized_string_introducers_as_typing ... ok
test input::tests::overlong_terminal_replies_discard_their_tails_without_buffering ... ok
test input::tests::string_reports_keep_every_split_across_activation ... ok
test interactive::tests::an_unfinished_outer_paste_is_not_an_idle_input ... ok
test input::tests::graph_window_extended_commands_are_not_folded_into_terminal_keys ... ok
test input::tests::tab_management_overlay_escape_and_paste_remain_distinct ... ok
test interactive::tests::arrangement_chord_and_replace_confirmation_require_distinct_reads ... ok
test interactive::tests::batch_keeps_first_boundary_candidates_in_order ... ok
test interactive::tests::batch_preserves_key_mouse_and_release_order_and_old_mouse_bytes ... ok
test interactive::tests::file_chord_preserves_prior_read_and_reservation_orders_later_input ... ok
test input::tests::waits_for_escape_and_sequences_then_routes_only_keys ... ok
test interactive::tests::fills_the_byte_limit_without_truncating_or_merging_pastes ... ok
test interactive::tests::fixed_pane_chord_notifies_and_preserves_same_read_input ... ok
test interactive::tests::focus_direction_requires_a_running_workspace_view_and_unmodified_keys ... ok
test interactive::tests::a_painted_stopped_tab_enables_only_local_navigation ... ok
test input::tests::timing_out_an_activation_probe_preserves_a_split_utf8_character ... ok
test interactive::tests::fork_modal_consumes_only_a_fresh_confirm_or_cancel_and_never_pastes ... ok
test input::tests::oversized_paste_discards_the_entire_body_and_recovers_once ... ok
test interactive::tests::cancelling_reserved_file_preserves_only_queued_normal_input ... ok
test interactive::tests::clipboard_reserves_its_position_and_releases_unused_capacity ... ok
test interactive::tests::file_ack_and_rejection_release_reservation_unknown_discards_old_queue ... ok
test interactive::tests::graph_extended_entry_and_tag_keys_preserve_modifiers ... ok
test interactive::tests::machine_open_discards_the_whole_read_and_partial_paste ... ok
test interactive::tests::git_overlay_quarantines_paste_mouse_and_preexisting_input ... ok
test interactive::tests::machine_open_quarantines_partial_paste_and_utf8_across_reads ... ok
test interactive::tests::machine_picker_and_disconnected_keep_cancel_open_and_quit_local ... ok
test interactive::tests::machine_reopen_rejects_backlog_and_keeps_fresh_disconnected_controls ... ok
test interactive::tests::graph_extended_printable_keys_are_local_form_input ... ok
test interactive::tests::machine_reopen_requires_both_chord_bytes_to_be_eligible ... ok
test interactive::tests::mouse_budget_counts_in_flight_and_only_coalesces_adjacent_matching_moves ... ok
test interactive::tests::graph_overlay_quarantines_existing_input_and_routes_paste_locally ... ok
test interactive::tests::history_overlay_routes_keys_and_never_pastes_into_pane ... ok
test interactive::tests::only_a_painted_workspace_tab_accepts_the_zoom_chord ... ok
test interactive::tests::only_enabled_ready_input_routes_unmodified_tab_navigation_keys ... ok
test interactive::tests::opening_gate_discards_keys_but_keeps_quit_and_cancel ... ok
test interactive::tests::question_form_batches_keys_and_pastes_and_drops_pre_paint_bytes ... ok
test interactive::tests::ownership_switch_clears_opening_gate_and_new_input_works ... ok
test interactive::tests::queues_at_most_one_active_request_and_bounds_pending_jobs ... ok
test interactive::tests::waiting_list_uses_the_existing_hotkey_and_a_separate_input_boundary ... ok
test interactive::tests::graph_window_keeps_split_paste_and_close_in_the_window_batch ... ok
test interactive::tests::workspace_picker_consumes_only_local_keys_after_it_is_displayed ... ok
test interactive::tests::question_form_extended_text_and_edit_keys_are_delivered_without_alt_or_meta ... ok
test interactive::tests::worktree_branch_editor_preserves_key_order_and_consumes_bracketed_paste ... ok
test navigation::tests::directional_neighbours_use_the_closest_matching_split_and_first_running_leaf ... ok
test interactive::tests::question_form_redraw_preserves_edits_and_marks_old_decisions ... ok
test navigation::tests::uses_the_split_order_and_skips_apps_in_the_current_tab ... ok
test interactive::tests::question_form_stale_escape_and_split_extended_key_stay_stale ... ok
test interactive::tests::question_keys_use_the_painted_overlay_and_reject_modified_enter ... ok
test interactive::tests::pane_chord_and_confirmation_batches_are_distinct ... ok
test interactive::tests::question_form_long_utf8_paste_across_reads_is_bounded ... ok
test connection::tab::graph::tests::obsolete_large_read_results_are_evicted_before_mutation_results ... ok
test interactive::tests::selection_pause_preserves_working_capacity_and_discards_queued_input ... ok
test interactive::tests::splits_require_a_painted_workspace_tab_and_unmodified_direction_keys ... ok
test interactive::tests::tab_management_chords_reach_fixed_and_stopped_tabs ... ok
test interactive::tests::schedule_overlay_keeps_keys_and_multiline_paste_out_of_pane ... ok
test interactive::tests::tab_management_overlays_consume_keys_pastes_and_cancel ... ok
test projection::tests::decodes_the_event_independently_of_order_without_relaxing_the_object_format ... ok
test projection::tests::invalid_or_missing_graphics_does_not_discard_text_commit ... ok
test projection::tests::browse_geometry_uses_same_rows_for_hits_and_graphics ... ok
test projection::tests::graphics_plan_requires_complete_visible_cells_and_preserves_wide_text ... ok
test projection::tests::an_already_classified_frame_still_checks_its_tag_and_complete_transaction ... ok
test projection::tests::native_trailing_tab_is_trimmed_for_copy_search_and_line_end ... ok
test projection::tests::current_row_metadata_is_required_and_consistent ... ok
test projection::tests::rejects_wrong_run_incomplete_and_unsafe_rows_before_publishing ... ok
test projection::tests::commits_current_producer_rows_and_reuses_only_referenced_delta_rows ... ok
test projection::tests::compact_row_keys_preserve_the_exact_spelling_and_support_other_text_keys ... ok
test projection::tests::search_repeats_in_both_directions_and_wraps ... ok
test projection::tests::copy_distinguishes_padding_real_space_and_combining_glyphs ... ok
test projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe ... ok
test projection::tests::graphics_browse_horizontal_clip_uses_source_and_destination_columns ... ok
test projection::tests::preserves_combining_marks_on_a_producer_tab_and_rejects_extra_base_glyphs ... ok
test projection::tests::search_wraps_back_to_a_single_match ... ok
test projection::tests::missing_graphics_clears_previously_drawable_image ... ok
test projection::tests::tab_pane_paints_only_its_assigned_cells_and_clips_a_wide_edge ... ok
test projection::tests::tab_cursor_maps_into_the_visible_region_and_respects_hidden_or_clipped_cells ... ok
test projection::tests::uses_the_active_buffer_and_keeps_the_cursor_in_a_short_viewport ... ok
test projection::tests::native_commit_ignores_optional_graphics_and_paints_text ... ok
test projection::tests::invalid_reused_width_and_repeated_keys_leave_the_previous_snapshot_available ... ok
test tab_layout::tests::splits_nested_axes_with_the_existing_rounding_and_keeps_one_global_header ... ok
test tty::tests::an_incomplete_cursor_reply_does_not_consume_the_quit_prefix ... ok
test tty::tests::capability_evidence_is_bounded_and_exact ... ok
test projection::tests::unchanged_graphics_reuses_current_asset_and_bad_png_keeps_only_marker ... ok
test tab_layout::tests::zoom_uses_the_entire_grid_and_tiny_regions_never_underflow ... ok
test projection::tests::metadata_exhaustion_keeps_text_and_later_graphics_recover ... ok
test tty::tests::image_candidates_require_explicit_sixel_and_no_multiplexer ... ok
test projection::tests::selection_rejects_changed_intermediate_row_and_clamps_top_after_resize ... ok
test tty::tests::aborted_frame_ledger_retains_only_targeted_cleanup ... ok
test tty::tests::kitty_probe_is_a_decodable_png ... ok
test tty::tests::mode_queries_ignore_partial_and_unrelated_input ... ok
test projection::tests::scrollback_selection_copy_wrap_unicode_search_and_stale_keys ... ok
test tty::tests::mouse_lease_restores_exclusive_tracking_and_encoding ... ok
test tty::tests::contradictory_mouse_replies_fall_back_or_roll_back ... ok
test tty::tests::mouse_permanent_conflict_never_changes_the_terminal ... ok
test view::tab::agent_fork::branch::tests::branch_editing_preserves_unicode_boundaries_and_rejects_invalid_pastes ... ok
test view::tab::agent_fork::notice::tests::notice_result_and_reason_precede_the_long_checkout_path ... ok
test tty::tests::mouse_replies_keep_unsupported_and_permanent_states_distinct ... ok
test view::tab::agent_fork::worktree::tests::path_on_exit_is_escaped_and_branch_view_does_not_split_a_character ... ok
test view::tab::file_transfer::tests::confirmation_is_one_fresh_unmodified_key ... ok
test view::tab::agent_fork::tests::leaving_before_a_fork_result_is_drawn_preserves_the_receipt ... ok
test view::tab::file_transfer::tests::paste_keeps_complete_ordered_paths_and_quotes ... ok
test view::tab::file_transfer::tests::editor_add_delete_and_inspect_boundaries ... ok
test view::tab::file_transfer::tests::remote_hold_is_remaining_time_and_never_zero_or_late ... ok
test view::tab::file_transfer::tests::sent_prefix_alone_gets_ack_or_unknown ... ok
test view::tab::git::tests::changing_mode_or_back_invalidates_all_older_reads ... ok
test view::tab::git::tests::diff_scroll_and_control_characters_are_safe ... ok
test view::tab::file_transfer::tests::target_identity_allows_new_buffer_but_not_new_run_or_socket ... ok
test view::tab::git::tests::enter_then_escape_in_one_batch_clears_unsent_read ... ok
test view::tab::git::tests::history_pan_and_selection_survive_a_diff_round_trip ... ok
test view::tab::git::tests::distinct_same_path_rows_and_navigation_are_preserved ... ok
test projection::tests::graphics_plan_uses_active_buffer_and_excludes_history ... ok
test view::tab::git::tests::local_project_invalidation_keeps_diff_back_then_close_and_notice ... ok
test view::tab::git::tests::remote_git_heading_identifies_the_selected_machine ... ok
test view::tab::git::tests::repository_disappearance_clears_all_cached_content ... ok
test view::tab::git::tests::switching_diff_never_displays_previous_patch_while_loading ... ok
test view::tab::git::tests::remote_refresh_keeps_the_same_diff_on_ordinary_failure_and_invalidates_on_owner_loss ... ok
test file_source::tests::host_poll_reply_retains_partial_header_and_body_across_cancellation ... ok
test view::tab::graph::connection_render_tests::both_link_and_fork_connect_to_the_correct_side_after_nodes_are_drawn ... ok
test view::tab::graph::connection_render_tests::visible_node_text_keeps_child_counts_and_distinguishes_apps ... ok
test view::tab::graph::forms::tests::add_requires_separate_review_and_freezes_payload ... ok
test view::tab::graph::connection_render_tests::vertically_separated_nodes_keep_both_routes_visible_in_final_cells ... ok
test view::tab::graph::forms::tests::escape_during_add_closes_without_losing_payload_or_late_receipt ... ok
test view::tab::graph::forms::tests::app_only_tabs_remain_targets_but_apps_never_become_endpoint_choices ... ok
test view::tab::graph::forms::tests::late_update_reply_does_not_fence_current_form_input ... ok
test view::tab::graph::forms::tests::review_transition_fences_the_tail_of_a_single_batch ... ok
test view::tab::graph::forms::tests::stale_graph_cannot_confirm_mutation ... ok
test view::tab::graph::forms::tests::conflict_reads_again_and_preserves_draft_without_resending ... ok
test view::tab::graph::forms::tests::text_cursor_edits_unicode_without_executing_pasted_enter ... ok
test view::tab::graph::forms::tests::unknown_never_continues_and_partial_requires_explicit_action ... ok
test view::tab::graph::forms::tests::paste_only_edits_text_and_narrow_output_filters_controls ... ok
test view::tab::graph::layout::tests::node_and_background_drags_survive_own_redraw_and_never_click_after_motion ... ok
test view::tab::graph::layout::tests::resize_invalidates_gesture_and_extreme_segments_are_clipped ... ok
test view::tab::graph::layout::tests::labels_strip_terminal_and_direction_controls_and_clip_wide_characters ... ok
test view::tab::graph::window::tests::mouse_coordinates_are_limited_to_the_window_and_exclude_history ... ok
test view::tab::graph::tests::ids_names_keyboard_and_narrow_screen_are_visible_without_control_injection ... ok
test view::tab::history::tests::changed_project_cannot_be_restored_by_changing_it_back ... ok
test view::tab::graph::window::tests::queued_mouse_requires_a_sent_press_and_current_generation ... ok
test view::tab::history::tests::display_treats_session_fields_as_text ... ok
test view::tab::history::tests::focus_change_then_return_invalidates_the_original_selection ... ok
test view::tab::history::tests::path_pages_distinguish_equal_tails_and_return_to_tail ... ok
test view::tab::history::tests::selection_is_cleared_after_connection_failure ... ok
test view::tab::history::tests::child_focus_then_explicit_return_to_original_is_not_overwritten ... ok
test view::tab::inbox::tests::details_extend_collisions_ignore_duplicates_and_obey_width ... ok
test view::tab::inbox::tests::missing_and_future_occurrence_are_unknown ... ok
test view::tab::history::tests::narrow_view_keeps_selected_title_path_tail_and_utc_time ... ok
test view::tab::inbox::tests::moved_or_replaced_row_clears_selection_without_auto_selecting_another ... ok
test view::tab::inbox::tests::identity_reconciliation_retains_selection_across_reordering ... ok
test view::tab::inbox::tests::strips_terminal_controls_and_bidi_but_keeps_unicode ... ok
test projection::tests::enforces_frame_transaction_and_combined_retention_limits ... ok
test connection::git::tests::unsupported_remote_starts_no_git_or_status_or_project_connection ... ok
test connection::machine::tests::remote_legacy_http_rejects_before_connecting_to_a ... ok
test view::tab::agent_fork::tests::exiting_retires_the_notice_before_waiting_for_the_clipboard ... ok
test tty::tests::osc_copy_survives_caller_cancellation_before_restore ... ok
test tty::tests::pane_image_candidates_respect_other_panes_ownership ... ok
test tty::tests::resize_reports_inside_a_paste_started_before_capability_are_ignored ... ok
test tty::tests::mouse_mismatched_verification_rolls_back_and_checks_previous_modes ... ok
test tty::tests::resize_discards_stale_replies_even_if_grid_returns_and_timeout_is_final ... ok
test view::tab::machine::ownership_tests::managed_child_requires_exact_new_run_and_layout_before_display ... ok
test view::tab::machine::ownership_tests::file_switch_cancel_send_failure_preserves_typed_unknown_result ... ok
test view::tab::machine::ownership_tests::file_returning_reserves_only_after_restored_frame_ack_and_starts_recheck ... ok
test view::tab::machine::ownership_tests::remote_git_capability_gates_open_before_input_is_suspended ... ok
test view::tab::machine::ownership_tests::file_chunk_and_credit_events_only_write_when_heading_changes ... ok
test projection::tests::large_wire_with_many_valid_spans_draws_within_metadata_budget ... ok
test projection::tests::selection_limit_does_not_allow_a_partial_copy ... ok
test connection::pane_arrangement::tests::http_sends_once_and_preserves_grant ... ok
test view::tab::machine::ownership_tests::file_reply_wakes_its_own_lane_and_unowned_reply_is_rejected ... ok
test view::tab::machine::ownership_tests::overlay_return_republishes_current_owner_and_file_chord_reopens_after_input ... ok
test view::tab::machine::ownership_tests::tab_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key ... ok
test view::tab::machine::ownership_tests::remote_unsupported_git_keeps_same_read_keys_for_the_current_pane ... ok
test view::tab::machine::tests::cancelled_candidate_keeps_disconnected_origin_reason_and_target ... ok
test view::tab::machine::ownership_tests::workspace_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::ownership_tests::arrangement_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::tests::list_follows_cursor_and_filters_control_characters ... ok
test view::tab::machine::ownership_tests::real_viewer_quarantines_the_whole_browse_boundary_read ... ok
test view::tab::machine::ownership_tests::redisplaying_same_tab_keeps_tab_return_but_changing_scope_clears_it ... ok
test view::tab::machine::ownership_tests::transfer_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::tests::catalog_failure_keeps_local_and_reconnect_distinguishes_offline_from_changed ... ok
test view::tab::machine::tests::unauthorized_while_picking_overrides_live_and_cancel_does_not_restore ... ok
test view::tab::machine::tests::picker_transport_keeps_live_restorable_and_preserves_disconnected_reason ... ok
test view::tab::machine::ownership_tests::workspace_management_start_quarantines_same_read ... ok
test view::tab::machine::ownership_tests::unsupported_workspace_management_keeps_same_read_keys ... ok
test view::tab::machine::ownership_tests::real_viewer_cursor_respects_the_shared_body_and_rail ... ok
test view::tab::machine::tests::same_target_from_another_realm_is_not_the_same_clipboard_owner ... ok
test view::tab::pane_arrangement::tests::frame_identifies_source_peer_edge_and_scrolls_to_last_of_64 ... ok
test view::tab::pane_arrangement::tests::phase_transition_drops_same_read_and_replace_requires_single_y ... ok
test view::tab::pane_arrangement::tests::ratio_uses_nearest_axis_and_draft ... ok
test view::tab::pane_arrangement::tests::replace_n_cancels_even_when_read_contains_other_keys ... ok
test view::tab::pane_management::tests::close_accepts_only_a_distinct_physical_y_read ... ok
test view::tab::pane_transfer::tests::five_rows_show_identity_before_long_names_and_cancel_survives_small_size ... ok
test view::tab::pane_transfer::tests::colliding_ids_show_enlarge_and_block_confirmation_but_allow_cancel ... ok
test view::tab::pane_transfer::tests::kind_transition_discards_tail_and_collision_ids_extend ... ok
test view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys ... ok
test view::tab::pane_transfer::tests::confirmation_requires_one_fresh_key_and_rejects_paste ... ok
test view::tab::questions::form::tests::long_text_cursor_is_visible_after_edit_and_manual_scroll ... ok
test view::tab::questions::form::tests::form_view_handles_conditions_other_comments_rank_table_and_paste ... ok
test view::tab::questions::form::tests::focused_choice_rank_and_table_rows_follow_keyboard ... ok
test view::tab::questions::form::tests::optional_empty_multi_is_omitted_and_blank_other_is_rejected ... ok
test view::tab::questions::form::tests::oversize_paste_does_not_modify_draft_and_sets_error ... ok
test view::tab::questions::form::tests::same_read_edits_keep_draft_and_discard_decisions_without_validation ... ok
test view::tab::questions::form::tests::empty_optional_text_is_omitted_without_dropping_empty_edit_or_showing_condition ... ok
test view::tab::questions::tests::question_text_wraps_to_cells_and_only_prints_text ... ok
test view::tab::schedule::tests::delayed_save_and_other_operations_do_not_close_a_new_draft ... ok
test view::tab::schedule::tests::delete_confirmation_is_bound_to_selected_id ... ok
test view::tab::schedule::tests::save_reply_cannot_close_a_draft_changed_while_saving ... ok
test view::tab::scrollback::tests::owner_distinguishes_realm_socket_scope_run_and_buffer ... ok
test view::tab::schedule::tests::multiline_paste_and_escape_are_local_to_edit ... ok
test view::tab::tab_management::draft::tests::unicode_editing_rejects_whole_invalid_insert ... ok
test view::tab::questions::form::tests::tiny_terminal_and_resize_preserve_draft_and_focus ... ok
test view::tab::schedule::tests::multiline_body_wraps_and_keeps_the_cursor_line_visible ... ok
test view::tab::tests::frame_queue_allows_another_pane_but_rejects_same_owner_or_pause ... ok
test view::tab::tests::graphics_frame_failure_or_signal_never_acknowledges ... ok
test view::tab::tests::history_admission_rejects_queued_run_events ... ok
test view::tab::tab_management::tests::confirmation_is_explicit_and_labels_cannot_inject_terminal_commands ... ok
test view::tab::waiting::tests::same_rank_cannot_select_a_different_live_notice ... ok
test view::tab::workspace_management::tests::confirmation_shows_impact_and_sanitizes_label ... ok
test view::tab::machine::ownership_tests::real_viewer_rail_drag_clamps_outside_and_does_not_mix_gestures ... ok
test view::tab::tests::ack_waits_for_the_cursor_tail_of_the_same_frame ... ok
test view::tests::an_expired_projection_is_ready_before_the_timer_driver_ticks ... ok
test view::tab::workspace_management::tests::workspace_return_is_scoped_to_the_child_and_focus_races_fail ... ok
test view::tests::pre_ack_rejects_queued_and_unexpected_frames_before_following_invalidation ... ok
test view::tests::resize_during_ack_waits_for_the_same_send_once ... ok
test view::tests::heading_marks_use_the_filtered_visible_width ... ok
test tty::tests::mouse_interrupted_setting_keeps_restoration_ledger ... ok
test view::tab::machine::ownership_tests::remote_file_pipeline_waits_for_all_chunk_acks_before_one_commit ... ok
test view::tab::machine::ownership_tests::real_viewer_discards_browse_when_the_same_run_changes_buffer ... ok
test view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input ... ok
test view::tab::machine::ownership_tests::real_viewer_preserves_same_read_key_and_mouse_order ... ok
test tty::tests::mouse_unanswered_queries_do_not_start_a_lease ... ok
test view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output ... ok
test view::tab::machine::ownership_tests::failed_remote_source_cancels_old_stage_and_keeps_normal_input_usable ... ok
test projection::tests::copy_and_search_stop_at_their_independent_budgets ... ok
test view::tab::tests::graphics_frame_writes_the_tty_tail_before_acknowledging ... ok
test tty::tests::osc_zero_byte_write_is_not_sent ... ok
test tty::tests::osc_partial_write_is_unknown_and_terminates_the_string ... ok
test tty::tests::restores_the_actual_tty_after_a_blocked_draw ... ok

test result: ok. 348 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.47s


```

### t2-t3-negative-switch-seal-v8

```json
{
  "argv": [
    "/usr/bin/timeout",
    "180s",
    "/home/asaomaro/.cargo/bin/cargo",
    "test",
    "--release",
    "--locked",
    "-p",
    "sodashitsu-tui",
    "--lib",
    "view::tab::machine::ownership_tests::file_switch_cancel_send_failure_preserves_typed_unknown_result",
    "--",
    "--exact"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 101,
  "elapsed_seconds": 55.386,
  "log_sha256": "e4fd917915a357df9baa6fd1a5f0b7410231f0a93d299a4cb6519c599aa69c4a"
}
```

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
   --> crates/tui/src/connection/tab.rs:895:19
    |
859 | impl TabConnection {
    | ------------------ method in this implementation
...
895 |     pub(crate) fn observes_questions(&self) -> bool {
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

warning: `sodashitsu-tui` (lib test) generated 12 warnings
    Finished `release` profile [optimized] target(s) in 55.31s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/a5c47deeab1c1069/out/sodashitsu_tui-a5c47deeab1c1069)

running 1 test
test view::tab::machine::ownership_tests::file_switch_cancel_send_failure_preserves_typed_unknown_result ... FAILED

failures:

---- view::tab::machine::ownership_tests::file_switch_cancel_send_failure_preserves_typed_unknown_result stdout ----

thread 'view::tab::machine::ownership_tests::file_switch_cancel_send_failure_preserves_typed_unknown_result' (2625910) panicked at crates/tui/src/view/tab/machine/ownership_tests.rs:2843:5:
assertion failed: viewer.file.is_none()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::machine::ownership_tests::file_switch_cancel_send_failure_preserves_typed_unknown_result

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 347 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`

```

### t2-t3-same-fixed-switch-seal-v8

```json
{
  "argv": [
    ".git/aidev-notification-fixtures/tui-file-transfer-primary/t2-t3-fixed-tests-v8/tui-tests",
    "view::tab::machine::ownership_tests::file_switch_cancel_send_failure_preserves_typed_unknown_result",
    "--exact"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 0.005,
  "log_sha256": "ded14ad05025914311f07a4d9f4f825135cab6f04ecaa7adbb8c9b8d87f3bb89"
}
```

```text

running 1 test
test view::tab::machine::ownership_tests::file_switch_cancel_send_failure_preserves_typed_unknown_result ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 347 filtered out; finished in 0.00s


```

### t2-t3-debug-retry-fmt-v8

```json
{
  "argv": [
    "/home/asaomaro/.cargo/bin/cargo",
    "fmt",
    "--",
    "--check"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 6.339,
  "log_sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
}
```

```text

```

## Normal candidate v6 and editor fixture readiness

All authors STOP. Source `t3-preflight-v9`:1865 files SHA `df0e712e69a4b2514ca1c092dfd61750ef99d982d5c204a26000c4cbe04f3c91`. Normal build v8 PASS221.540sec, no SIGTERM captured. Saved pair at HEAD eaf65e30: soda SHA `de20410b7524620c3c7cefbcc976879fe92da8fd9c07ab6ee810f85c75bc166c`,77476440bytes/0755; sodactl SHA `389735afe91c3aede5c7c6f8b0237feb9abaf3d9845ade0476ec5708bef09a96`,12770936bytes/0755. All six embedded web assets are tracked/frozen and recorded in the saved manifest.

The first full basic run passed the no-argument two-file flow, then failed waiting for EDGE after explicit-entry editor cancellation. Actual TTY SHA `75b86b3d16367b1a1c571180aa5da514ac4b898a26ad61cabbfb646acd015010` shows the form closing and pane marker; the receipt itself was not retained in that first failure. SAME saved pair and unchanged script in an isolated explicit-entry diagnostic passed editor, 8-file/preflight, two-file flow and local256MiB (4.323sec). The first failure cause is not fully proven by that replay. A marker alone is insufficient to establish input readiness, so the fixture now asserts no stale X/mouse delivery, obtains a fresh actual R receipt, and sends EDGE exactly once. ACK status parsing also accepts actual TTY CR duplication. These are scripts-only changes; no product rebuild or claim of full acceptance. Source v10 SHA `2f1ccfca3b3c66d494821f76620faab15c21bf0cb33f1527c5149ff8205fb828`; root full retry pending.

### t3-build-normal-v8

```json
{
  "argv": [
    "/home/asaomaro/.cargo/bin/cargo",
    "build",
    "--release",
    "--locked",
    "-p",
    "sodashitsu-server",
    "--bin",
    "soda",
    "-p",
    "sodactl",
    "--bin",
    "sodactl"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 221.54,
  "log_sha256": "e9af20d492659a5811a1636582a0303808017e33d2c683df334990a5017858d6",
  "signal_audit": false
}
```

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
   --> crates/tui/src/connection/tab.rs:895:19
    |
859 | impl TabConnection {
    | ------------------ method in this implementation
...
895 |     pub(crate) fn observes_questions(&self) -> bool {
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

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
warning: unused import: `OriginHints`
 --> crates/server/src/runtime/panes/pane_management.rs:7:43
  |
7 |     CloseImpact, ClosePlan, DisplayedRun, OriginHints, PaneLabelCheck,
  |                                           ^^^^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-tui` (lib) generated 14 warnings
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
    Finished `release` profile [optimized] target(s) in 3m 40s

```

### t3-basic-fixed-v6

```json
{
  "argv": [
    "env",
    "-i",
    "PATH=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin:/usr/bin:/bin",
    "HOME=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/home-v6",
    "LANG=C.UTF-8",
    "PYTHONDONTWRITEBYTECODE=1",
    "PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages",
    "SODA_GRAPH_ARTIFACT_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary",
    "/usr/bin/timeout",
    "240s",
    "/usr/bin/python3",
    "scripts/smoke_terminal_file_transfer.py",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/soda",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/sodactl"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 1,
  "elapsed_seconds": 26.976,
  "log_sha256": "42363d13b8a223a6d2c0c5c9599df9990c4c0168f527d5cf7b71830d1eac80f3"
}
```

```text
ok ordinary entry, two saved files and same-run input
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/graph-file-transfer-qtkh2qry.tty sha256=75b86b3d16367b1a1c571180aa5da514ac4b898a26ad61cabbfb646acd015010
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 435, in <module>
    main(soda, cli)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 422, in main
    one_entry(soda, other, True)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 304, in one_entry
    editor_edges(terminal, record, pane, paths[0])
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 172, in editor_edges
    pump_until(terminal, lambda: receipt.read_bytes() == before + b'EDGE')
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 38, in pump_until
    assert remaining > 0, 'timed out waiting for recorded input'
           ^^^^^^^^^^^^^
AssertionError: timed out waiting for recorded input
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 437, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/sodactl', '--isolated']' returned non-zero exit status 1.

```

### t3-editor-receipt-fixed-v6

```json
{
  "argv": [
    "env",
    "-i",
    "PATH=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin:/usr/bin:/bin",
    "HOME=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/home-v6",
    "LANG=C.UTF-8",
    "PYTHONDONTWRITEBYTECODE=1",
    "PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages",
    "SODA_GRAPH_ARTIFACT_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary",
    "/usr/bin/timeout",
    "90s",
    "/usr/bin/python3",
    ".git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-editor-receipt-v1.py",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/soda",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/sodactl"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 23.043,
  "log_sha256": "c9a93534b9e13c05fbfc3cfc651815be2b0a4c6bb161e48245db287de6e298ed"
}
```

```text
256 MiB transfer completed in 4.323 seconds
ok 256 MiB total boundary: two saved files matched size and streamed SHA-256
ok ordinary entry, two saved files and same-run input

```

## Candidate v6 full basic positive, then state-fixture zombie inspection failure

Full normal script PASS87.316sec on SAME saved pair: both ordinary entries, editor boundary/readiness, 8 accepted/9 refused, missing/directory/FIFO refusal, exact bytes/names/order/no Enter/same PID-run/AFTER, local256MiB4.711sec and SSH256MiB17.673sec, +1 byte refused, unsupported SSH capability removal with no saves on either side and continued B input. The SSH counterpart is private Paramiko with OpenSSH-matching TCP_NODELAY, using the actual OpenSSH client and native bridge, not a general network performance guarantee. The final unsupported success label mistakenly says both files saved; the assertions require no saved directory. Label correction is scripts-only. Frozen source v10 remained exact afterward.

State initial release case then FAIL3.269sec at zombie /proc/fd directory access: State:Z was already observed by the short-circuit expression, followed by PermissionError. This is a fixture observation failure, not successful completion or an accepted negative control. Root verified matching WSL2-kernel release source: descriptor teardown precedes zombie publication; retain same-child identity and post-exit real-wait disappearance instead of requiring zombie fd directory enumeration.

### t3-basic-fixed-v6-ready-v2

```json
{
  "argv": [
    "env",
    "-i",
    "PATH=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin:/usr/bin:/bin",
    "HOME=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/home-v6",
    "LANG=C.UTF-8",
    "PYTHONDONTWRITEBYTECODE=1",
    "PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages",
    "SODA_GRAPH_ARTIFACT_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary",
    "/usr/bin/timeout",
    "240s",
    "/usr/bin/python3",
    "scripts/smoke_terminal_file_transfer.py",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/soda",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/sodactl"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 87.316,
  "log_sha256": "5cf526a1eb0c26cb40b29b934b9c12912d79092ced9d0e5e0868ba547b9aac92"
}
```

```text
ok ordinary entry, two saved files and same-run input
256 MiB transfer completed in 4.711 seconds
ok 256 MiB total boundary: two saved files matched size and streamed SHA-256
ok ordinary entry, two saved files and same-run input
256 MiB transfer completed in 17.673 seconds
ok 256 MiB total boundary: two saved files matched size and streamed SHA-256
ok registered SSH entry saved both files on B and kept A input unchanged
ok registered SSH entry saved both files on B and kept A input unchanged

```

### t3-states-fixed-v6-v1

```json
{
  "argv": [
    "env",
    "-i",
    "PATH=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin:/usr/bin:/bin",
    "HOME=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/home-v6",
    "LANG=C.UTF-8",
    "PYTHONDONTWRITEBYTECODE=1",
    "PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages",
    "SODA_GRAPH_ARTIFACT_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary",
    "/usr/bin/timeout",
    "240s",
    "/usr/bin/python3",
    "scripts/terminal_file_transfer_state.py",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/soda",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/sodactl"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 1,
  "elapsed_seconds": 3.269,
  "log_sha256": "6bf4c0fa5c0fe4ec60b09698669d5919e99b2fecdc5b927b396633aad73f8f9f"
}
```

```text
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/graph-file-state-release-tpcf6m8e.tty sha256=04e5ab7ca026e381138f4d16f447340a4add098346c610165b884b7038a83bd5
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 335, in <module>
    main(soda)
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 329, in main
    exercise(soda, Path(directory), mode)
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 265, in exercise
    pump_until(terminal, no_reader_fds)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 36, in pump_until
    while not predicate():
              ^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 261, in no_reader_fds
    and not any((proc / 'fd').iterdir()))
            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/usr/lib/python3.12/pathlib.py", line 1058, in iterdir
    for name in os.listdir(self):
                ^^^^^^^^^^^^^^^^
PermissionError: [Errno 13] Permission denied: '/proc/26/fd'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 337, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/sodactl', '--isolated']' returned non-zero exit status 1.

```

## State fixture: release passed, cut receipt sampled before queued suffix

Source v11 `494260275319297a65bcbea65de1472dc46f0388bc49726db82c86dae25e7ce8` remained exact. Release scenario passed through actual first save hold (reader alive), final save hold (same child Z/disappearance), ordered two paths plus queued input, same PID/run and final TTY/reap. Next cut scenario failed because it waited only for any new receipt and immediately required QUEUED; file paste and subsequent ordinary keys use separate inputs/PTY reads. Actual TTY `0c752624b780c41650344b7c52b1bdd55a354b846f6e3936fa9de663dab260f9` showed 1 saved/1 unknown and completed file paste. The failed case is not accepted; fixture now awaits the actual complete suffix, preserves the exact one-prefix-path/content/order assertions and records receipt repr on failure. This is scripts-only, SAME saved v6 pair.

```json
{
  "argv": [
    "env",
    "-i",
    "PATH=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin:/usr/bin:/bin",
    "HOME=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/home-v6",
    "LANG=C.UTF-8",
    "PYTHONDONTWRITEBYTECODE=1",
    "PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages",
    "SODA_GRAPH_ARTIFACT_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary",
    "/usr/bin/timeout",
    "240s",
    "/usr/bin/python3",
    "scripts/terminal_file_transfer_state.py",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/soda",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/sodactl"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 1,
  "elapsed_seconds": 5.715,
  "log_sha256": "143df4c0b2ebcaa45c7b6f48e37c486303463de2b34812d506c52a91c3dfa109"
}
```

```text
ok private file transfer state: release
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/graph-file-state-cut-r91xiq12.tty sha256=0c752624b780c41650344b7c52b1bdd55a354b846f6e3936fa9de663dab260f9
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 337, in <module>
    main(soda)
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 331, in main
    exercise(soda, Path(directory), mode)
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 284, in exercise
    assert data.endswith(b'QUEUED')
           ^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 339, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/sodactl', '--isolated']' returned non-zero exit status 1.

```

## State fixture: cut prefix/suffix passed; result frame has no trailing reset

Source v12 `fb9348e0a24578c9c61661895b0d1bdf2f539e4718c398e7c92b205ed8a91c7a` remained exact. Same saved v6 pair: release passed; cut now passed exact single pasted path plus QUEUED and byte/order assertions, then failed in result_lines waiting for a non-existent trailing ESC[0m. Actual TTY `f47aaacc1dab719297bb8f9486ee584ba7036d335bf70074f82af6fd234efe51` ends in all three result rows, including the complete source-2 path. Root read render_results: reset is in clear_and_heading before rows; pane_text does not append a final reset. The scripts-only fix observes the actual final not-sent row/full source path, asserts it fits the fixture width and parses the screen at that real boundary. No product change/rebuild, and no acceptance until the case completes TTY restoration and no-resend verification.

```json
{
  "argv": [
    "env",
    "-i",
    "PATH=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin:/usr/bin:/bin",
    "HOME=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/home-v6",
    "LANG=C.UTF-8",
    "PYTHONDONTWRITEBYTECODE=1",
    "PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages",
    "SODA_GRAPH_ARTIFACT_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary",
    "/usr/bin/timeout",
    "240s",
    "/usr/bin/python3",
    "scripts/terminal_file_transfer_state.py",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/soda",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/sodactl"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 1,
  "elapsed_seconds": 13.807,
  "log_sha256": "bddc02a6852ca969b8a8bb5c8eb5269fd028a427ccd2fafadce68c9a2ee57c39"
}
```

```text
ok private file transfer state: release
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/graph-file-state-cut-upzombam.tty sha256=f47aaacc1dab719297bb8f9486ee584ba7036d335bf70074f82af6fd234efe51
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 340, in <module>
    main(soda)
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 334, in main
    exercise(soda, Path(directory), mode)
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 291, in exercise
    lines = result_lines(terminal)
            ^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 149, in result_lines
    end = terminal.until(b'\x1b[0m', row)
          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'\x1b[0m'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 342, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/sodactl', '--isolated']' returned non-zero exit status 1.

```

## Five real state scenarios passed; two-pane switch entry still under investigation

Source v13 `c4b78b1e9b497b1d62345e668510b1fa239543e2688d38ce1edab379926c9ce9` remained exact. SAME saved normal pair v6: release/cut/cancel/deadline/ACK-loss each passed with visible result or typed report, no automatic retry, same PID/run, external TTY restoration and source reap. The sixth switch scenario failed BEFORE transfer: two panes are prepared, initial R received by the selected pane, prefix+f did not open editor. TTY `2c3a39b6ea998123c885d89dc7e91f0bede1155ca83ef6f600add8652cf25838` shows ordinary two-pane view/header and no explicit failure notice. Do not accept switch or T3. Root is capturing existing physical commands/private receipts on a selected switch-only replay and reading initial multi-pane paint/ACK/file-toggle admission with the implementation author in READ ONLY mode. No product/source changes during execution.

```json
{
  "argv": [
    "env",
    "-i",
    "PATH=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin:/usr/bin:/bin",
    "HOME=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/home-v6",
    "LANG=C.UTF-8",
    "PYTHONDONTWRITEBYTECODE=1",
    "PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages",
    "SODA_GRAPH_ARTIFACT_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary",
    "/usr/bin/timeout",
    "240s",
    "/usr/bin/python3",
    "scripts/terminal_file_transfer_state.py",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/soda",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/sodactl"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 1,
  "elapsed_seconds": 76.693,
  "log_sha256": "3cc8c7bd3dad998146eec5bee829e98e33973a1cf6a57083a076b02525ce24f8"
}
```

```text
ok private file transfer state: release
ok private file transfer state: cut
ok private file transfer state: cancel
ok private file transfer state: deadline
ok private file transfer state: ack
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/graph-file-state-switch-0tz_hf0s.tty sha256=2c3a39b6ea998123c885d89dc7e91f0bede1155ca83ef6f600add8652cf25838
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 341, in <module>
    main(soda)
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 335, in main
    exercise(soda, Path(directory), mode)
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 200, in exercise
    add_paths(terminal, selected)
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 137, in add_paths
    form(terminal, b'\x02f', EDITOR)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 45, in form
    return terminal.until(footer, after, timeout=20)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'Enter: add / Ctrl+D: delete / Tab: inspect / Ctrl+R: results / Esc: cancel'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 343, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/sodactl', '--isolated']' returned non-zero exit status 1.

```

## Stationary two-pane file-entry negative on saved normal v6

Source v13 stayed exact and saved pair SHA/modes matched after execution. Selected switch diagnostic FAIL21.728sec before editor, without transfer/source launch. Existing physical commands show active A ACK1, R input to A, then inactive B confirm/ACK1 and notification subscriptions, with no pause/file entry. Actual private receipts A=R/B=empty, TTY SHA `4dfb4a14fd919fa018c42e5b1b1e9b97244d057ceb94104d253e9233a25b530b`. No wire change was injected; the private wrapper only records already-collected commands and receipts on failure.

Root and implementation-author read current product source: every pane Frame invalidates the global witness, but present republishes only after active-pane ACK. Inactive B last can therefore leave the witness absent even though A accepts ordinary input. File origin remains present and file-toggle admission waits silently for the missing witness. Observed ACK/receipt order is consistent with this product defect; internal branch state was not exposed by the normal binary. Repair must publish current active proof after any completed pane ACK through unchanged safety checks, and carry an owner-bound retry if queued events defer it. Add real WS/PTY regression, source-only negative and SAME saved positive replay, then new normal pair and the SAME selected diagnostic replay. No scripted resize or extra output is used to evade the stopped entry.

```json
{
  "argv": [
    "env",
    "-i",
    "PATH=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin:/usr/bin:/bin",
    "HOME=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/home-v6",
    "LANG=C.UTF-8",
    "PYTHONDONTWRITEBYTECODE=1",
    "PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages",
    "SODA_GRAPH_ARTIFACT_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary",
    "/usr/bin/timeout",
    "90s",
    "/usr/bin/python3",
    ".git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-state-switch-v1.py",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/soda",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/sodactl"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 1,
  "elapsed_seconds": 21.728,
  "log_sha256": "bcfcc3aea7f0c0886cb6200217bd5ab42112f603b538cfffecc300e6045a789e"
}
```

```text
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/graph-file-state-switch-n7szqh9z.tty sha256=4dfb4a14fd919fa018c42e5b1b1e9b97244d057ceb94104d253e9233a25b530b
PHYSICAL_COMMANDS [{"peer": 2, "method": "state_read", "id": 1, "params": {}}, {"peer": 2, "method": "question_subscribe_text", "id": 2, "params": {}}, {"peer": 2, "method": "pane_subscribe", "id": 3, "params": {"pane_id": "384980d5-1830-4cf9-9c40-96daddf2d097", "run_id": "dbc18276-933b-4a65-8260-751072d87fe5"}}, {"peer": 2, "method": "pane_confirm", "id": 4, "params": {"pane_id": "384980d5-1830-4cf9-9c40-96daddf2d097", "run_id": "dbc18276-933b-4a65-8260-751072d87fe5", "sequence": "1"}}, {"peer": 2, "method": "pane_ack", "id": 0, "params": {"pane_id": "384980d5-1830-4cf9-9c40-96daddf2d097", "run_id": "dbc18276-933b-4a65-8260-751072d87fe5", "sequence": "1"}}, {"peer": 2, "method": "pane_subscribe", "id": 5, "params": {"pane_id": "35420581-abf0-4d5f-b8a9-738b0f9f7007", "run_id": "2132201c-b294-4a1d-b109-57ce5f6d6d84"}}, {"peer": 2, "method": "pane_input", "id": 6, "params": {"data_base64": "Ug", "pane_id": "384980d5-1830-4cf9-9c40-96daddf2d097", "run_id": "dbc18276-933b-4a65-8260-751072d87fe5"}}, {"peer": 2, "method": "pane_confirm", "id": 7, "params": {"pane_id": "35420581-abf0-4d5f-b8a9-738b0f9f7007", "run_id": "2132201c-b294-4a1d-b109-57ce5f6d6d84", "sequence": "1"}}, {"peer": 2, "method": "pane_ack", "id": 0, "params": {"pane_id": "35420581-abf0-4d5f-b8a9-738b0f9f7007", "run_id": "2132201c-b294-4a1d-b109-57ce5f6d6d84", "sequence": "1"}}, {"peer": 2, "method": "notification_live_subscribe", "id": 8, "params": {}}, {"peer": 2, "method": "notification_subscribe", "id": 9, "params": {}}]
RECEIPT 35420581-abf0-4d5f-b8a9-738b0f9f7007 b''
RECEIPT 384980d5-1830-4cf9-9c40-96daddf2d097 b'R'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-state-switch-v1.py", line 25, in <module>
    f.exercise=observe;os.environ['SODA_FILE_STATE_CASE']='switch';f.main(soda)
                                                                   ^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 335, in main
    exercise(soda, Path(directory), mode)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-state-switch-v1.py", line 10, in observe
    try:return original(*args)
               ^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 200, in exercise
    add_paths(terminal, selected)
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 137, in add_paths
    form(terminal, b'\x02f', EDITOR)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 45, in form
    return terminal.until(footer, after, timeout=20)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'Enter: add / Ctrl+D: delete / Tab: inspect / Ctrl+R: results / Esc: cancel'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-state-switch-v1.py", line 7, in <module>
    subprocess.run(['unshare','--user','--map-root-user','--mount','--net','--pid','--fork','--kill-child','--mount-proc','--propagation','private',sys.executable,__file__,soda,cli,'--isolated'],check=True);raise SystemExit
    ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-state-switch-v1.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v6/sodactl', '--isolated']' returned non-zero exit status 1.

```

## Background-pane witness repair: 349 tests, real assertion negative and same fixed replay

All authors stopped before execution. Source v14:1865 files SHA `742b20bef1a904c1e00e300ec41564b96f5d9047e6733d36d4f67afafc65a720`. TUI349 passed59.321sec. The new real WS/PTY test exercises active A frame/ACK and input R/reply, inactive B last frame/ACK, projection/queued barriers, owner-bound retry and actual redraw before file chord admission. The existing publication safety conditions stay intact; pending file admission is rechecked immediately after successful deferred redraw without requiring unrelated output.

Saved fixed libtest SHA `e85676af5fcb6657720b8c63b3ce9c6d21ddbdda6bdd4482ba9787d644bb9518`,0755. Negative changes only present back to active-only publication, preserves test/fixture/other guards, rebuilds release and fails the actual pending-owner assertion (None vs Some). Exact source bytes SHA `d6e25fc667dc303ef76b866e41c60b999e84551035d628bf2af5ac3f4ef0995c` and0644 restored, full source manifest matches, SAME saved fixed test replay passes. Target libtest now contains the negative; use saved v14. No normal pair with this repair has yet been built/tested; saved v6 is the actual negative for the next ordinary-PTY replay.

### t2-t3-background-witness-tui-v14

```json
{
  "argv": [
    "/usr/bin/timeout",
    "180s",
    "/home/asaomaro/.cargo/bin/cargo",
    "test",
    "--release",
    "--locked",
    "-p",
    "sodashitsu-tui",
    "--lib"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 59.321,
  "log_sha256": "da3e8e80c788b593c4fcce4c24861f2463dc2a5288920d6f43387fb08e2ba594"
}
```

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

warning: `sodashitsu-tui` (lib test) generated 12 warnings
    Finished `release` profile [optimized] target(s) in 56.80s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/a5c47deeab1c1069/out/sodashitsu_tui-a5c47deeab1c1069)

running 349 tests
test clipboard::tests::builds_the_wayland_commands_from_fixed_arguments ... ok
test clipboard::tests::chooses_the_supported_mime_in_preference_order ... ok
test clipboard::tests::requires_one_named_seat_from_the_compositor ... ok
test connection::clipboard::tests::accepts_only_a_bounded_absolute_image_path_in_the_uploaded_format ... ok
test clipboard::tests::selects_the_declared_local_session_and_excludes_ssh_and_wsl ... ok
test connection::dropped_file::tests::body_reports_premature_source_close_and_requires_credit ... ok
test connection::dropped_file::tests::commit_receipt_loss_and_auth_change_keep_save_uncertain ... ok
test connection::dropped_file::tests::lane_bounds_inflight_chunks_and_cancel ... ok
test connection::dropped_file::tests::saved_path_requires_current_managed_directory_and_safe_name ... ok
test connection::dropped_file::tests::retired_ids_are_consumed_without_reopening_lane_and_offsets_are_exact ... ok
test connection::git::tests::run_identity_and_unavailable_errors_fail_closed ... ok
test connection::git::tests::post_rejects_invalid_content_type_and_declared_oversize ... ok
test connection::git::tests::scoped_errors_distinguish_confirmed_loss_from_unavailable ... ok
test connection::git::tests::scoped_post_preserves_error_codes_and_bounds_streamed_body ... ok
test connection::git::tests::scoped_git_routes_pin_physical_connection_and_keep_body ... ok
test connection::git::tests::scoped_status_checks_run_and_pane_identity ... ok
test connection::machine::tests::catalog_rejects_duplicate_rows_and_noncanonical_ids ... ok
test connection::machine::tests::only_enabled_online_rows_produce_expected_physical_binding ... ok
test connection::git::tests::status_404_is_not_a_stopped_pane_and_cancel_drops_the_socket ... ok
test connection::git::tests::four_public_git_reads_send_scoped_correlated_bodies ... ok
test connection::machine::tests::owned_http_body_limit_and_cancel_drop_the_unix_stream ... ok
test connection::machine::tests::scope_rejects_each_changed_identity_and_invalid_capabilities ... ok
test connection::pane_arrangement::tests::begin_checks_owner_and_stopped_selection_with_other_live_run ... ok
test connection::pane_arrangement::tests::prepare_checks_runs_no_change_and_replace_hidden_live ... ok
test connection::pane_arrangement::tests::rejects_wrong_status_operation_and_unsorted_runs ... ok
test connection::pane_management::tests::before_requires_the_original_layout_selection_and_runs ... ok
test connection::pane_management::tests::strict_status_shape_operation_and_timeout_classification ... ok
test connection::pane_transfer::tests::malformed_and_wrong_operation_are_unknown ... ok
test connection::pane_transfer::tests::begun_rejects_duplicate_workspaces_and_long_labels ... ok
test connection::schedules::tests::revisions_reject_stale_snapshots_but_new_connections_start_fresh ... ok
test connection::schedules::tests::only_a_valid_current_error_is_an_explicit_rejection ... ok
test connection::tab::graph::tests::late_older_attempt_or_phase_cannot_replace_confirmed_receipt ... ok
test connection::pane_transfer::tests::prepared_binds_owner_destination_reserved_and_selected_run ... ok
test connection::tab::inbox::sort_tests::occurred_time_descending_then_uuid_and_unknown_last ... ok
test connection::tab::inbox::tests::closing_pending_then_reopening_ignores_both_old_replies_and_old_events ... ok
test connection::tab::inbox::tests::malformed_initial_and_active_events_are_not_empty_success ... ok
test connection::git::tests::envelopes_and_payloads_are_correlated_and_bounded ... ok
test connection::tab::questions::tests::replies_with_presentation_and_repeated_list_ids_are_rejected ... ok
test connection::tab::tests::input_and_control_replies_do_not_consume_one_another ... ok
test clipboard::tests::reaps_a_real_helper_before_returning_from_cancel ... ok
test connection::tab::tests::input_requires_the_acknowledged_target_and_run ... ok
test connection::tab::tests::label_metadata_does_not_change_selection_proof ... ok
test connection::tab::graph::tests::watch_coalesces_and_discards_a_read_older_than_the_notification ... ok
test connection::tab::tests::one_packet_header_borrows_event_and_identity_without_choosing_a_frame_target_early ... ok
test connection::tab::tests::pane_candidate_does_not_replace_original_run_proof ... ok
test connection::tab::inbox::tests::unsubscribe_ack_requires_exact_matching_watch_and_a_success_result ... ok
test connection::tab::questions::tests::changes_during_a_read_refresh_the_list_before_presenting ... ok
test connection::tab::questions::tests::current_id_and_origin_are_required_and_response_is_sent_once ... ok
test connection::tab::tests::an_exact_terminal_is_located_in_its_workspace_even_when_not_active ... ok
test connection::tab::tests::restore_empty_and_changed_run_require_explicit_selection ... ok
test connection::tab::graph::tests::timed_out_form_request_still_drains_its_late_reply ... ok
test connection::tab::questions::tests::invalid_input_retains_current_question_and_unknown_outcome_clears_it ... ok
test connection::tab::waiting::decisions::tests::an_early_snapshot_after_timeout_cannot_release_the_write ... ok
test connection::tab::waiting::decisions::tests::an_explicit_failure_waits_for_a_read_and_a_replacement_can_stay_blocked ... ok
test connection::tab::tests::retired_file_reply_does_not_steal_input_or_frames_on_real_socket ... ok
test connection::tab::tests::tab_selection_uses_the_current_workspaces_order_and_wraps ... ok
test connection::tab::waiting::tests::labels_cover_all_workspaces_and_track_membership_changes ... ok
test connection::tab::waiting::decisions::tests::receipt_and_publication_must_both_arrive_in_either_order ... ok
test connection::tests::endpoint_accepts_only_a_numeric_loopback_origin_with_a_port ... ok
test connection::tab::tests::workspace_choices_use_the_rendered_order_and_keep_the_shown_identity ... ok
test connection::tests::input_reply_requires_the_exact_request_and_accepted_bytes ... ok
test connection::tests::response_requires_the_current_request_and_does_not_print_peer_messages ... ok
test connection::workspace_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::tab::tests::arrangement_candidate_can_verify_before_paint_without_replacing_expected_run ... ok
test connection::tab::waiting::tests::waiting_subscribes_once_and_ignores_another_watch_and_older_snapshots ... ok
test file_source::tests::framed_protocol_handles_short_reads_and_limits ... ok
test connection::workspace_management::tests::strict_context_and_result_classification ... ok
test connection::pane_management::tests::real_pane_http_preserves_grant_and_nullable_and_bounds_response ... ok
test connection::tab_management::tests::response_requires_status_and_operation_to_match ... ok
test connection::tab::tests::unrelated_tabs_do_not_rebind_the_selected_geometry ... ok
test connection::tab_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test graphics::tests::charges_are_shared_and_released_with_last_owner ... ok
test graphics::tests::kitty_chunks_are_bounded_and_place_below_text ... ok
test graphics::tests::ancillary_and_indexed_transparency_are_decoded_without_metadata ... ok
test file_source::tests::invalid_start_does_not_occupy_source_slot ... ok
test graphics::tests::png_decode_rejects_trailing_bytes_and_preserves_alpha ... ok
test input::scrollback::tests::encodes_only_supported_tracking_and_coordinate_ranges ... ok
test input::scrollback::tests::sgr_is_bounded_and_retains_epoch ... ok
test input::tests::an_ambiguous_escape_probe_does_not_consume_new_bracket_text ... ok
test input::tests::all_lowercase_bracket_text_survives_a_stale_escape_probe ... ok
test input::tests::a_local_prefix_has_a_deadline_even_without_another_key ... ok
test graphics::tests::sixel_work_limit_applies_across_images ... ok
test input::tests::an_unconfirmed_control_probe_releases_new_typing_and_keeps_local_quit ... ok
test input::tests::a_split_paste_opener_or_utf8_key_is_unfinished_input ... ok
test input::tests::an_incomplete_csi_from_before_activation_keeps_later_plain_text ... ok
test input::tests::another_typing_fragment_cannot_extend_the_ambiguous_control_deadline ... ok
test input::tests::committed_text_control_keys_and_utf8_survive_split_reads ... ok
test input::tests::delayed_paste_keeps_the_original_eligibility_and_its_body_boundary ... ok
test input::tests::an_oversized_unconfirmed_string_releases_the_ordinary_bytes ... ok
test file_source::tests::source_recheck_rejects_change_and_non_regular ... ok
test file_source::tests::source_pins_inode_and_checks_empty_and_last_block ... ok
test input::tests::cycles_only_for_active_prefix_keys_and_discards_a_started_old_paste ... ok
test input::tests::each_partial_paste_start_remains_blocked_at_activation_even_after_timeout ... ok
test input::tests::delayed_reports_never_turn_into_pane_keys ... ok
test input::tests::encoding_uses_the_committed_pane_modes_and_a_single_paste_request ... ok
test graphics::tests::sixel_respects_pixel_bounds_and_transparency ... ok
test input::tests::extended_local_chords_use_the_original_modifiers_and_input_boundary ... ok
test input::tests::fragmented_terminal_string_replies_are_consumed_through_the_terminator ... ok
test input::tests::extended_characters_drop_invalid_formats_and_do_not_copy_response_bytes ... ok
test input::tests::only_live_unwrapped_control_v_is_a_clipboard_request ... ok
test input::tests::extended_characters_use_ordinary_terminal_bytes_at_every_split ... ok
test input::tests::ordinary_cursor_and_status_reports_are_not_keys ... ok
test input::tests::even_the_two_byte_csi_introducer_can_hold_a_late_reply ... ok
test connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit ... ok
test input::tests::overlong_terminal_replies_discard_their_tails_without_buffering ... ok
test input::tests::paste_is_literal_even_across_a_split_end_marker ... ok
test input::tests::extended_characters_started_before_activation_are_discarded_as_units ... ok
test input::tests::malformed_paste_has_no_transferable_body ... ok
test input::tests::incomplete_keys_and_paste_from_before_the_first_paint_are_not_replayed ... ok
test input::tests::tab_management_overlay_escape_and_paste_remain_distinct ... ok
test input::tests::string_reports_keep_every_split_across_activation ... ok
test input::tests::oversized_paste_discards_the_entire_body_and_recovers_once ... ok
test input::tests::timing_out_an_activation_probe_preserves_a_split_utf8_character ... ok
test input::tests::waits_for_escape_and_sequences_then_routes_only_keys ... ok
test input::tests::real_string_reports_can_still_complete_after_activation_in_separate_reads ... ok
test interactive::tests::a_painted_stopped_tab_enables_only_local_navigation ... ok
test interactive::tests::an_unfinished_outer_paste_is_not_an_idle_input ... ok
test input::tests::split_malformed_extended_input_is_discarded_before_the_next_key ... ok
test interactive::tests::arrangement_chord_and_replace_confirmation_require_distinct_reads ... ok
test input::tests::graph_window_extended_commands_are_not_folded_into_terminal_keys ... ok
test interactive::tests::file_chord_preserves_prior_read_and_reservation_orders_later_input ... ok
test interactive::tests::fills_the_byte_limit_without_truncating_or_merging_pastes ... ok
test input::tests::stale_escape_leaves_unrecognized_string_introducers_as_typing ... ok
test interactive::tests::fixed_pane_chord_notifies_and_preserves_same_read_input ... ok
test interactive::tests::focus_direction_requires_a_running_workspace_view_and_unmodified_keys ... ok
test connection::schedules::tests::timestamps_preserve_original_and_resolve_offsets_and_dst ... ok
test interactive::tests::batch_preserves_key_mouse_and_release_order_and_old_mouse_bytes ... ok
test interactive::tests::cancelling_reserved_file_preserves_only_queued_normal_input ... ok
test input::tests::split_sgr_uses_the_epoch_at_its_first_escape ... ok
test interactive::tests::clipboard_reserves_its_position_and_releases_unused_capacity ... ok
test interactive::tests::graph_extended_printable_keys_are_local_form_input ... ok
test interactive::tests::graph_overlay_quarantines_existing_input_and_routes_paste_locally ... ok
test interactive::tests::graph_window_keeps_split_paste_and_close_in_the_window_batch ... ok
test interactive::tests::history_overlay_routes_keys_and_never_pastes_into_pane ... ok
test interactive::tests::fork_modal_consumes_only_a_fresh_confirm_or_cancel_and_never_pastes ... ok
test interactive::tests::machine_reopen_requires_both_chord_bytes_to_be_eligible ... ok
test interactive::tests::git_overlay_quarantines_paste_mouse_and_preexisting_input ... ok
test interactive::tests::mouse_budget_counts_in_flight_and_only_coalesces_adjacent_matching_moves ... ok
test interactive::tests::graph_extended_entry_and_tag_keys_preserve_modifiers ... ok
test interactive::tests::batch_keeps_first_boundary_candidates_in_order ... ok
test interactive::tests::only_a_painted_workspace_tab_accepts_the_zoom_chord ... ok
test interactive::tests::machine_open_discards_the_whole_read_and_partial_paste ... ok
test interactive::tests::only_enabled_ready_input_routes_unmodified_tab_navigation_keys ... ok
test interactive::tests::machine_open_quarantines_partial_paste_and_utf8_across_reads ... ok
test interactive::tests::opening_gate_discards_keys_but_keeps_quit_and_cancel ... ok
test interactive::tests::ownership_switch_clears_opening_gate_and_new_input_works ... ok
test interactive::tests::machine_picker_and_disconnected_keep_cancel_open_and_quit_local ... ok
test interactive::tests::question_form_stale_escape_and_split_extended_key_stay_stale ... ok
test interactive::tests::file_ack_and_rejection_release_reservation_unknown_discards_old_queue ... ok
test interactive::tests::pane_chord_and_confirmation_batches_are_distinct ... ok
test interactive::tests::question_form_extended_text_and_edit_keys_are_delivered_without_alt_or_meta ... ok
test interactive::tests::tab_management_overlays_consume_keys_pastes_and_cancel ... ok
test interactive::tests::waiting_list_uses_the_existing_hotkey_and_a_separate_input_boundary ... ok
test interactive::tests::workspace_picker_consumes_only_local_keys_after_it_is_displayed ... ok
test interactive::tests::question_form_redraw_preserves_edits_and_marks_old_decisions ... ok
test interactive::tests::machine_reopen_rejects_backlog_and_keeps_fresh_disconnected_controls ... ok
test interactive::tests::worktree_branch_editor_preserves_key_order_and_consumes_bracketed_paste ... ok
test interactive::tests::question_keys_use_the_painted_overlay_and_reject_modified_enter ... ok
test interactive::tests::schedule_overlay_keeps_keys_and_multiline_paste_out_of_pane ... ok
test interactive::tests::queues_at_most_one_active_request_and_bounds_pending_jobs ... ok
test interactive::tests::selection_pause_preserves_working_capacity_and_discards_queued_input ... ok
test interactive::tests::question_form_long_utf8_paste_across_reads_is_bounded ... ok
test connection::tab::graph::tests::obsolete_large_read_results_are_evicted_before_mutation_results ... ok
test interactive::tests::splits_require_a_painted_workspace_tab_and_unmodified_direction_keys ... ok
test interactive::tests::question_form_batches_keys_and_pastes_and_drops_pre_paint_bytes ... ok
test interactive::tests::tab_management_chords_reach_fixed_and_stopped_tabs ... ok
test navigation::tests::directional_neighbours_use_the_closest_matching_split_and_first_running_leaf ... ok
test navigation::tests::uses_the_split_order_and_skips_apps_in_the_current_tab ... ok
test connection::pane_arrangement::tests::http_accepts_large_valid_reply_and_rejects_above_128k ... ok
test projection::tests::copy_distinguishes_padding_real_space_and_combining_glyphs ... ok
test projection::tests::graphics_plan_requires_complete_visible_cells_and_preserves_wide_text ... ok
test projection::tests::native_commit_ignores_optional_graphics_and_paints_text ... ok
test projection::tests::compact_row_keys_preserve_the_exact_spelling_and_support_other_text_keys ... ok
test projection::tests::native_trailing_tab_is_trimmed_for_copy_search_and_line_end ... ok
test projection::tests::decodes_the_event_independently_of_order_without_relaxing_the_object_format ... ok
test projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe ... ok
test projection::tests::search_repeats_in_both_directions_and_wraps ... ok
test projection::tests::scrollback_selection_copy_wrap_unicode_search_and_stale_keys ... ok
test projection::tests::rejects_wrong_run_incomplete_and_unsafe_rows_before_publishing ... ok
test projection::tests::current_row_metadata_is_required_and_consistent ... ok
test projection::tests::metadata_exhaustion_keeps_text_and_later_graphics_recover ... ok
test projection::tests::an_already_classified_frame_still_checks_its_tag_and_complete_transaction ... ok
test projection::tests::graphics_browse_horizontal_clip_uses_source_and_destination_columns ... ok
test projection::tests::commits_current_producer_rows_and_reuses_only_referenced_delta_rows ... ok
test projection::tests::browse_geometry_uses_same_rows_for_hits_and_graphics ... ok
test projection::tests::invalid_or_missing_graphics_does_not_discard_text_commit ... ok
test projection::tests::invalid_reused_width_and_repeated_keys_leave_the_previous_snapshot_available ... ok
test projection::tests::tab_pane_paints_only_its_assigned_cells_and_clips_a_wide_edge ... ok
test projection::tests::tab_cursor_maps_into_the_visible_region_and_respects_hidden_or_clipped_cells ... ok
test tab_layout::tests::splits_nested_axes_with_the_existing_rounding_and_keeps_one_global_header ... ok
test tab_layout::tests::zoom_uses_the_entire_grid_and_tiny_regions_never_underflow ... ok
test tty::tests::an_incomplete_cursor_reply_does_not_consume_the_quit_prefix ... ok
test tty::tests::capability_evidence_is_bounded_and_exact ... ok
test tty::tests::aborted_frame_ledger_retains_only_targeted_cleanup ... ok
test projection::tests::search_wraps_back_to_a_single_match ... ok
test tty::tests::image_candidates_require_explicit_sixel_and_no_multiplexer ... ok
test file_source::tests::host_poll_reply_retains_partial_header_and_body_across_cancellation ... ok
test projection::tests::selection_rejects_changed_intermediate_row_and_clamps_top_after_resize ... ok
test projection::tests::graphics_plan_uses_active_buffer_and_excludes_history ... ok
test projection::tests::missing_graphics_clears_previously_drawable_image ... ok
test projection::tests::uses_the_active_buffer_and_keeps_the_cursor_in_a_short_viewport ... ok
test tty::tests::kitty_probe_is_a_decodable_png ... ok
test tty::tests::mode_queries_ignore_partial_and_unrelated_input ... ok
test tty::tests::contradictory_mouse_replies_fall_back_or_roll_back ... ok
test projection::tests::unchanged_graphics_reuses_current_asset_and_bad_png_keeps_only_marker ... ok
test projection::tests::preserves_combining_marks_on_a_producer_tab_and_rejects_extra_base_glyphs ... ok
test tty::tests::mouse_replies_keep_unsupported_and_permanent_states_distinct ... ok
test tty::tests::mouse_permanent_conflict_never_changes_the_terminal ... ok
test tty::tests::mouse_lease_restores_exclusive_tracking_and_encoding ... ok
test tty::tests::pane_image_candidates_respect_other_panes_ownership ... ok
test tty::tests::resize_discards_stale_replies_even_if_grid_returns_and_timeout_is_final ... ok
test view::tab::agent_fork::branch::tests::branch_editing_preserves_unicode_boundaries_and_rejects_invalid_pastes ... ok
test tty::tests::mouse_mismatched_verification_rolls_back_and_checks_previous_modes ... ok
test view::tab::agent_fork::notice::tests::notice_result_and_reason_precede_the_long_checkout_path ... ok
test view::tab::agent_fork::tests::exiting_retires_the_notice_before_waiting_for_the_clipboard ... ok
test tty::tests::resize_reports_inside_a_paste_started_before_capability_are_ignored ... ok
test view::tab::agent_fork::tests::leaving_before_a_fork_result_is_drawn_preserves_the_receipt ... ok
test tty::tests::osc_copy_survives_caller_cancellation_before_restore ... ok
test view::tab::file_transfer::tests::editor_add_delete_and_inspect_boundaries ... ok
test view::tab::file_transfer::tests::paste_keeps_complete_ordered_paths_and_quotes ... ok
test view::tab::file_transfer::tests::remote_hold_is_remaining_time_and_never_zero_or_late ... ok
test view::tab::agent_fork::worktree::tests::path_on_exit_is_escaped_and_branch_view_does_not_split_a_character ... ok
test view::tab::file_transfer::tests::sent_prefix_alone_gets_ack_or_unknown ... ok
test view::tab::file_transfer::tests::target_identity_allows_new_buffer_but_not_new_run_or_socket ... ok
test view::tab::git::tests::changing_mode_or_back_invalidates_all_older_reads ... ok
test view::tab::git::tests::diff_scroll_and_control_characters_are_safe ... ok
test view::tab::git::tests::distinct_same_path_rows_and_navigation_are_preserved ... ok
test view::tab::git::tests::enter_then_escape_in_one_batch_clears_unsent_read ... ok
test view::tab::file_transfer::tests::confirmation_is_one_fresh_unmodified_key ... ok
test view::tab::git::tests::local_project_invalidation_keeps_diff_back_then_close_and_notice ... ok
test view::tab::git::tests::remote_git_heading_identifies_the_selected_machine ... ok
test view::tab::git::tests::remote_refresh_keeps_the_same_diff_on_ordinary_failure_and_invalidates_on_owner_loss ... ok
test view::tab::git::tests::repository_disappearance_clears_all_cached_content ... ok
test view::tab::git::tests::switching_diff_never_displays_previous_patch_while_loading ... ok
test view::tab::graph::connection_render_tests::visible_node_text_keeps_child_counts_and_distinguishes_apps ... ok
test view::tab::graph::connection_render_tests::both_link_and_fork_connect_to_the_correct_side_after_nodes_are_drawn ... ok
test view::tab::git::tests::history_pan_and_selection_survive_a_diff_round_trip ... ok
test view::tab::graph::forms::tests::add_requires_separate_review_and_freezes_payload ... ok
test view::tab::graph::forms::tests::late_update_reply_does_not_fence_current_form_input ... ok
test view::tab::graph::forms::tests::paste_only_edits_text_and_narrow_output_filters_controls ... ok
test view::tab::graph::forms::tests::review_transition_fences_the_tail_of_a_single_batch ... ok
test view::tab::graph::forms::tests::app_only_tabs_remain_targets_but_apps_never_become_endpoint_choices ... ok
test view::tab::graph::connection_render_tests::vertically_separated_nodes_keep_both_routes_visible_in_final_cells ... ok
test view::tab::graph::forms::tests::conflict_reads_again_and_preserves_draft_without_resending ... ok
test view::tab::graph::forms::tests::stale_graph_cannot_confirm_mutation ... ok
test view::tab::graph::forms::tests::text_cursor_edits_unicode_without_executing_pasted_enter ... ok
test view::tab::graph::forms::tests::unknown_never_continues_and_partial_requires_explicit_action ... ok
test view::tab::graph::layout::tests::labels_strip_terminal_and_direction_controls_and_clip_wide_characters ... ok
test view::tab::graph::forms::tests::escape_during_add_closes_without_losing_payload_or_late_receipt ... ok
test view::tab::graph::window::tests::mouse_coordinates_are_limited_to_the_window_and_exclude_history ... ok
test view::tab::graph::window::tests::queued_mouse_requires_a_sent_press_and_current_generation ... ok
test view::tab::graph::tests::ids_names_keyboard_and_narrow_screen_are_visible_without_control_injection ... ok
test view::tab::history::tests::changed_project_cannot_be_restored_by_changing_it_back ... ok
test view::tab::history::tests::child_focus_then_explicit_return_to_original_is_not_overwritten ... ok
test view::tab::history::tests::display_treats_session_fields_as_text ... ok
test view::tab::history::tests::focus_change_then_return_invalidates_the_original_selection ... ok
test view::tab::history::tests::narrow_view_keeps_selected_title_path_tail_and_utc_time ... ok
test view::tab::graph::layout::tests::node_and_background_drags_survive_own_redraw_and_never_click_after_motion ... ok
test view::tab::graph::layout::tests::resize_invalidates_gesture_and_extreme_segments_are_clipped ... ok
test view::tab::history::tests::selection_is_cleared_after_connection_failure ... ok
test view::tab::inbox::tests::details_extend_collisions_ignore_duplicates_and_obey_width ... ok
test view::tab::history::tests::path_pages_distinguish_equal_tails_and_return_to_tail ... ok
test view::tab::inbox::tests::missing_and_future_occurrence_are_unknown ... ok
test view::tab::inbox::tests::strips_terminal_controls_and_bidi_but_keeps_unicode ... ok
test view::tab::inbox::tests::moved_or_replaced_row_clears_selection_without_auto_selecting_another ... ok
test view::tab::inbox::tests::identity_reconciliation_retains_selection_across_reordering ... ok
test projection::tests::enforces_frame_transaction_and_combined_retention_limits ... ok
test connection::git::tests::unsupported_remote_starts_no_git_or_status_or_project_connection ... ok
test connection::machine::tests::remote_legacy_http_rejects_before_connecting_to_a ... ok
test projection::tests::large_wire_with_many_valid_spans_draws_within_metadata_budget ... ok
test connection::pane_arrangement::tests::http_sends_once_and_preserves_grant ... ok
test projection::tests::selection_limit_does_not_allow_a_partial_copy ... ok
test view::tab::machine::ownership_tests::managed_child_requires_exact_new_run_and_layout_before_display ... ok
test view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key ... ok
test view::tab::machine::ownership_tests::file_switch_cancel_send_failure_preserves_typed_unknown_result ... ok
test view::tab::machine::ownership_tests::real_viewer_quarantines_the_whole_browse_boundary_read ... ok
test view::tab::machine::ownership_tests::remote_git_capability_gates_open_before_input_is_suspended ... ok
test view::tab::machine::ownership_tests::redisplaying_same_tab_keeps_tab_return_but_changing_scope_clears_it ... ok
test view::tab::machine::ownership_tests::file_returning_reserves_only_after_restored_frame_ack_and_starts_recheck ... ok
test view::tab::machine::ownership_tests::real_viewer_rail_drag_clamps_outside_and_does_not_mix_gestures ... ok
test view::tab::machine::ownership_tests::arrangement_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::ownership_tests::tab_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::ownership_tests::file_chunk_and_credit_events_only_write_when_heading_changes ... ok
test view::tab::machine::ownership_tests::remote_unsupported_git_keeps_same_read_keys_for_the_current_pane ... ok
test view::tab::machine::tests::cancelled_candidate_keeps_disconnected_origin_reason_and_target ... ok
test view::tab::machine::tests::catalog_failure_keeps_local_and_reconnect_distinguishes_offline_from_changed ... ok
test view::tab::machine::tests::list_follows_cursor_and_filters_control_characters ... ok
test view::tab::machine::tests::picker_transport_keeps_live_restorable_and_preserves_disconnected_reason ... ok
test view::tab::machine::ownership_tests::transfer_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::ownership_tests::workspace_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::tests::same_target_from_another_realm_is_not_the_same_clipboard_owner ... ok
test view::tab::machine::tests::unauthorized_while_picking_overrides_live_and_cancel_does_not_restore ... ok
test view::tab::pane_arrangement::tests::frame_identifies_source_peer_edge_and_scrolls_to_last_of_64 ... ok
test view::tab::pane_arrangement::tests::replace_n_cancels_even_when_read_contains_other_keys ... ok
test view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys ... ok
test view::tab::machine::ownership_tests::workspace_management_start_quarantines_same_read ... ok
test view::tab::pane_management::tests::close_accepts_only_a_distinct_physical_y_read ... ok
test view::tab::pane_arrangement::tests::ratio_uses_nearest_axis_and_draft ... ok
test view::tab::pane_transfer::tests::confirmation_requires_one_fresh_key_and_rejects_paste ... ok
test view::tab::pane_arrangement::tests::phase_transition_drops_same_read_and_replace_requires_single_y ... ok
test view::tab::machine::ownership_tests::unsupported_workspace_management_keeps_same_read_keys ... ok
test view::tab::pane_transfer::tests::kind_transition_discards_tail_and_collision_ids_extend ... ok
test view::tab::pane_transfer::tests::five_rows_show_identity_before_long_names_and_cancel_survives_small_size ... ok
test view::tab::pane_transfer::tests::colliding_ids_show_enlarge_and_block_confirmation_but_allow_cancel ... ok
test view::tab::questions::form::tests::empty_optional_text_is_omitted_without_dropping_empty_edit_or_showing_condition ... ok
test view::tab::questions::form::tests::long_text_cursor_is_visible_after_edit_and_manual_scroll ... ok
test view::tab::machine::ownership_tests::real_viewer_cursor_respects_the_shared_body_and_rail ... ok
test view::tab::questions::form::tests::oversize_paste_does_not_modify_draft_and_sets_error ... ok
test view::tab::questions::form::tests::optional_empty_multi_is_omitted_and_blank_other_is_rejected ... ok
test view::tab::questions::form::tests::form_view_handles_conditions_other_comments_rank_table_and_paste ... ok
test view::tab::questions::form::tests::tiny_terminal_and_resize_preserve_draft_and_focus ... ok
test view::tab::questions::form::tests::focused_choice_rank_and_table_rows_follow_keyboard ... ok
test view::tab::schedule::tests::delayed_save_and_other_operations_do_not_close_a_new_draft ... ok
test view::tab::questions::tests::question_text_wraps_to_cells_and_only_prints_text ... ok
test view::tab::schedule::tests::multiline_paste_and_escape_are_local_to_edit ... ok
test view::tab::scrollback::tests::owner_distinguishes_realm_socket_scope_run_and_buffer ... ok
test view::tab::schedule::tests::multiline_body_wraps_and_keeps_the_cursor_line_visible ... ok
test view::tab::tab_management::draft::tests::unicode_editing_rejects_whole_invalid_insert ... ok
test view::tab::schedule::tests::delete_confirmation_is_bound_to_selected_id ... ok
test view::tab::tab_management::tests::confirmation_is_explicit_and_labels_cannot_inject_terminal_commands ... ok
test view::tab::schedule::tests::save_reply_cannot_close_a_draft_changed_while_saving ... ok
test view::tab::tests::frame_queue_allows_another_pane_but_rejects_same_owner_or_pause ... ok
test view::tab::tests::ack_waits_for_the_cursor_tail_of_the_same_frame ... ok
test view::tab::questions::form::tests::same_read_edits_keep_draft_and_discard_decisions_without_validation ... ok
test view::tab::tests::graphics_frame_failure_or_signal_never_acknowledges ... ok
test view::tab::waiting::tests::same_rank_cannot_select_a_different_live_notice ... ok
test view::tab::workspace_management::tests::confirmation_shows_impact_and_sanitizes_label ... ok
test view::tab::tests::history_admission_rejects_queued_run_events ... ok
test view::tab::workspace_management::tests::workspace_return_is_scoped_to_the_child_and_focus_races_fail ... ok
test view::tests::heading_marks_use_the_filtered_visible_width ... ok
test view::tests::pre_ack_rejects_queued_and_unexpected_frames_before_following_invalidation ... ok
test view::tests::resize_during_ack_waits_for_the_same_send_once ... ok
test view::tests::an_expired_projection_is_ready_before_the_timer_driver_ticks ... ok
test tty::tests::mouse_interrupted_setting_keeps_restoration_ledger ... ok
test view::tab::machine::ownership_tests::file_reply_wakes_its_own_lane_and_unowned_reply_is_rejected ... ok
test view::tab::machine::ownership_tests::overlay_return_republishes_current_owner_and_file_chord_reopens_after_input ... ok
test view::tab::machine::ownership_tests::real_viewer_discards_browse_when_the_same_run_changes_buffer ... ok
test view::tab::machine::ownership_tests::real_viewer_preserves_same_read_key_and_mouse_order ... ok
test view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input ... ok
test view::tab::machine::ownership_tests::remote_file_pipeline_waits_for_all_chunk_acks_before_one_commit ... ok
test view::tab::machine::ownership_tests::file_open_witness_returns_after_background_pane_last_ack ... ok
test tty::tests::mouse_unanswered_queries_do_not_start_a_lease ... ok
test view::tab::machine::ownership_tests::failed_remote_source_cancels_old_stage_and_keeps_normal_input_usable ... ok
test projection::tests::copy_and_search_stop_at_their_independent_budgets ... ok
test view::tab::tests::graphics_frame_writes_the_tty_tail_before_acknowledging ... ok
test tty::tests::osc_zero_byte_write_is_not_sent ... ok
test view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output ... ok
test tty::tests::osc_partial_write_is_unknown_and_terminates_the_string ... ok
test tty::tests::restores_the_actual_tty_after_a_blocked_draw ... ok

test result: ok. 349 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.44s


```

### t2-t3-negative-background-witness-v14

```json
{
  "argv": [
    "/usr/bin/timeout",
    "180s",
    "/home/asaomaro/.cargo/bin/cargo",
    "test",
    "--release",
    "--locked",
    "-p",
    "sodashitsu-tui",
    "--lib",
    "view::tab::machine::ownership_tests::file_open_witness_returns_after_background_pane_last_ack",
    "--",
    "--exact"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 101,
  "elapsed_seconds": 52.389,
  "log_sha256": "d8bee835a5d1dce436dd00d7578053c62f1a5d27f4a8866abd70b2e7ef848bf1"
}
```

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

warning: `sodashitsu-tui` (lib test) generated 12 warnings
    Finished `release` profile [optimized] target(s) in 52.23s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/a5c47deeab1c1069/out/sodashitsu_tui-a5c47deeab1c1069)

running 1 test
test view::tab::machine::ownership_tests::file_open_witness_returns_after_background_pane_last_ack ... FAILED

failures:

---- view::tab::machine::ownership_tests::file_open_witness_returns_after_background_pane_last_ack stdout ----

thread 'view::tab::machine::ownership_tests::file_open_witness_returns_after_background_pane_last_ack' (2641038) panicked at crates/tui/src/view/tab/machine/ownership_tests.rs:2663:5:
assertion `left == right` failed
  left: None
 right: Some(Owner { realm: None, connection_epoch: ec014849-a0d3-4db0-bf19-483bb487ec79, scope: TabScope { workspace: b7de107f-ba51-4ff6-9820-f80461936d4e, tab: dbfdabf4-95a7-4d90-887d-6153cb1c1e57 }, target: Target { pane_id: 45f06425-e039-4a0d-8940-56443100344d, run_id: 2588d10d-cc81-4592-87e3-1b13ad65fd50 }, buffer: Normal })
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::machine::ownership_tests::file_open_witness_returns_after_background_pane_last_ack

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 348 filtered out; finished in 0.10s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`

```

### t2-t3-same-fixed-background-witness-v14

```json
{
  "argv": [
    ".git/aidev-notification-fixtures/tui-file-transfer-primary/t2-t3-fixed-tests-v14/tui-tests",
    "view::tab::machine::ownership_tests::file_open_witness_returns_after_background_pane_last_ack",
    "--exact"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 0.095,
  "log_sha256": "9642ff78e78452074055a0e5bf1437a2f56670e478df7d9308126b77ac6f3822"
}
```

```text

running 1 test
test view::tab::machine::ownership_tests::file_open_witness_returns_after_background_pane_last_ack ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 348 filtered out; finished in 0.09s


```

### t2-t3-background-witness-fmt-v14

```json
{
  "argv": [
    "/home/asaomaro/.cargo/bin/cargo",
    "fmt",
    "--",
    "--check"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 6.998,
  "log_sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
}
```

```text

```

## Normal v7: initial two-pane entry repaired, later owner-change input restoration still fails

Build v9 PASS212.976sec/no SIGTERM, frozen source14 unchanged. Saved normal pair HEAD f805184c: soda SHA `f47b1529eedd28bac3a72a81b0f21e944e722895f3f494ce3d2ad400507439fe`,77479672bytes/0755; CLI SHA389735... unchanged. SAME selected diagnostic previously failed at editor entry on normal v6; v7 passes that assertion and starts/completes the controlled saves, but the full scenario still fails6.062sec after pane selection changes. Do not call the whole diagnostic/T3 passed.

TTY SHA `d3326aa417bb8eb8c3e27425cdf171dd50273990980684ab6a2bbd323062708c` shows B selected and file result target changed, one saved/one unknown/one unpasted. Existing physical commands show no TUI input beyond initial R; actual private receipt A=ROTHER, B=empty. Thus the valid independent other-client input progressed and old queued data was not observed on either pane, but new-pane fresh input never resumed. Root source read: focus_next redraw/resume is followed by file owner-change cancellation and begin_switch (input modes cleared), release pending cleared, no new owner-bound restore retry. Investigate and repair that liveness path through existing safe redraw/publication; preserve old input isolation. Saved v6/v7 binary SHA/modes rechecked.

### t3-build-normal-v9

```json
{
  "argv": [
    "/home/asaomaro/.cargo/bin/cargo",
    "build",
    "--release",
    "--locked",
    "-p",
    "sodashitsu-server",
    "--bin",
    "soda",
    "-p",
    "sodactl",
    "--bin",
    "sodactl"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 212.976,
  "log_sha256": "90a1d90131ff814681241dac9f1d436757679251de97d6e51847fdfdef0b9a39",
  "signal_audit": false
}
```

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

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
warning: unused import: `OriginHints`
 --> crates/server/src/runtime/panes/pane_management.rs:7:43
  |
7 |     CloseImpact, ClosePlan, DisplayedRun, OriginHints, PaneLabelCheck,
  |                                           ^^^^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-tui` (lib) generated 14 warnings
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
    Finished `release` profile [optimized] target(s) in 3m 32s

```

### t3-state-switch-same-diagnostic-fixed-v7

```json
{
  "argv": [
    "env",
    "-i",
    "PATH=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin:/usr/bin:/bin",
    "HOME=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/home-v6",
    "LANG=C.UTF-8",
    "PYTHONDONTWRITEBYTECODE=1",
    "PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages",
    "SODA_GRAPH_ARTIFACT_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary",
    "/usr/bin/timeout",
    "90s",
    "/usr/bin/python3",
    ".git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-state-switch-v1.py",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v7/soda",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v7/sodactl"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 1,
  "elapsed_seconds": 6.062,
  "log_sha256": "69ed3876d7902e384048f9717da553002cec9497c220a90e72c1317c3ee44b23"
}
```

```text
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/graph-file-state-switch-rhihyscr.tty sha256=d3326aa417bb8eb8c3e27425cdf171dd50273990980684ab6a2bbd323062708c
PHYSICAL_COMMANDS [{"peer": 2, "method": "state_read", "id": 1, "params": {}}, {"peer": 2, "method": "question_subscribe_text", "id": 2, "params": {}}, {"peer": 2, "method": "pane_subscribe", "id": 3, "params": {"pane_id": "1d4dac43-c5a9-4f02-94b4-aa441e80b473", "run_id": "b292218a-9d67-4612-8def-eeb5449c572a"}}, {"peer": 2, "method": "pane_confirm", "id": 4, "params": {"pane_id": "1d4dac43-c5a9-4f02-94b4-aa441e80b473", "run_id": "b292218a-9d67-4612-8def-eeb5449c572a", "sequence": "1"}}, {"peer": 2, "method": "pane_ack", "id": 0, "params": {"pane_id": "1d4dac43-c5a9-4f02-94b4-aa441e80b473", "run_id": "b292218a-9d67-4612-8def-eeb5449c572a", "sequence": "1"}}, {"peer": 2, "method": "pane_input", "id": 5, "params": {"data_base64": "Ug", "pane_id": "1d4dac43-c5a9-4f02-94b4-aa441e80b473", "run_id": "b292218a-9d67-4612-8def-eeb5449c572a"}}, {"peer": 2, "method": "pane_subscribe", "id": 6, "params": {"pane_id": "c62c2352-10fa-4b2e-ba22-1a431155d6be", "run_id": "f0f5a059-cc1a-49ee-aebd-422a2d2b1e6a"}}, {"peer": 2, "method": "pane_confirm", "id": 7, "params": {"pane_id": "c62c2352-10fa-4b2e-ba22-1a431155d6be", "run_id": "f0f5a059-cc1a-49ee-aebd-422a2d2b1e6a", "sequence": "1"}}, {"peer": 2, "method": "pane_ack", "id": 0, "params": {"pane_id": "c62c2352-10fa-4b2e-ba22-1a431155d6be", "run_id": "f0f5a059-cc1a-49ee-aebd-422a2d2b1e6a", "sequence": "1"}}, {"peer": 2, "method": "pane_unsubscribe_all", "id": 8, "params": {}}, {"peer": 2, "method": "notification_live_subscribe", "id": 9, "params": {}}, {"peer": 2, "method": "notification_subscribe", "id": 10, "params": {}}, {"peer": 2, "method": "pane_subscribe", "id": 11, "params": {"pane_id": "1d4dac43-c5a9-4f02-94b4-aa441e80b473", "run_id": "b292218a-9d67-4612-8def-eeb5449c572a"}}, {"peer": 2, "method": "pane_confirm", "id": 12, "params": {"pane_id": "1d4dac43-c5a9-4f02-94b4-aa441e80b473", "run_id": "b292218a-9d67-4612-8def-eeb5449c572a", "sequence": "2"}}, {"peer": 2, "method": "pane_ack", "id": 0, "params": {"pane_id": "1d4dac43-c5a9-4f02-94b4-aa441e80b473", "run_id": "b292218a-9d67-4612-8def-eeb5449c572a", "sequence": "2"}}, {"peer": 2, "method": "pane_subscribe", "id": 13, "params": {"pane_id": "c62c2352-10fa-4b2e-ba22-1a431155d6be", "run_id": "f0f5a059-cc1a-49ee-aebd-422a2d2b1e6a"}}, {"peer": 2, "method": "pane_confirm", "id": 14, "params": {"pane_id": "c62c2352-10fa-4b2e-ba22-1a431155d6be", "run_id": "f0f5a059-cc1a-49ee-aebd-422a2d2b1e6a", "sequence": "2"}}, {"peer": 2, "method": "pane_ack", "id": 0, "params": {"pane_id": "c62c2352-10fa-4b2e-ba22-1a431155d6be", "run_id": "f0f5a059-cc1a-49ee-aebd-422a2d2b1e6a", "sequence": "2"}}]
RECEIPT c62c2352-10fa-4b2e-ba22-1a431155d6be b''
RECEIPT 1d4dac43-c5a9-4f02-94b4-aa441e80b473 b'ROTHER'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-state-switch-v1.py", line 25, in <module>
    f.exercise=observe;os.environ['SODA_FILE_STATE_CASE']='switch';f.main(soda)
                                                                   ^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 335, in main
    exercise(soda, Path(directory), mode)
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-state-switch-v1.py", line 10, in observe
    try:return original(*args)
               ^^^^^^^^^^^^^^^
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 315, in exercise
    initial_input_ready(terminal, receipts / second, second, offset)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_file_transfer.py", line 67, in initial_input_ready
    raise AssertionError('initial pane did not receive readiness probe')
AssertionError: initial pane did not receive readiness probe
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-state-switch-v1.py", line 7, in <module>
    subprocess.run(['unshare','--user','--map-root-user','--mount','--net','--pid','--fork','--kill-child','--mount-proc','--propagation','private',sys.executable,__file__,soda,cli,'--isolated'],check=True);raise SystemExit
    ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/diagnose-state-switch-v1.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v7/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v7/sodactl', '--isolated']' returned non-zero exit status 1.

```

## Owner restore 350-test positive and negative; ACK-switch fixture must respect normal pending-input barrier

Frozen source15:1865 files SHA `9542602c94f1967aa61d5c4800bb81cce6b25805e4ad50acead461d3c8907885`. TUI350 passed56.688sec; fixed libtest SHA `97fefc61427fcc806113e08dec6d3e0721d663ad7981bb00c66ebfdb82f58f6a`,0755. New unit covers local save pending, release pending and real pane_input sent with old ACK outstanding; old queue/path isolation and fresh input on new socket are checked. Negative removes ONLY new-owner witness/readiness restore block, keeping the old queue drop, and fails actual owner-pending assertion. Restore exact tab bytes SHA `7ce0809f12d703a3b71f73c2ad7aa04985e62fbf8f0f7eee3286953868bb0cbc`/0644 and full source manifest, then SAME saved positive exact replay passes. Target libtest now contains negative; use saved v15.

The separately labelled old-v7-ack-switch-negative-v1 is NOT accepted as a regression negative: it fails23.516sec demanding B selection before its held input ACK is released. Root read the unchanged normal guard: manual cycle waits until reply_by is None; selecting suspends/drops queued keys but keeps the in-flight input pending. On loss with a pending selection, safe typed unknown/exit is expected and automatic restore is refused. Actual TTY `006f67c71aca3c3505668eaf323950c3fbf1b1a22b503b7ff4d3cb9268ea502e` shows2saved2unknown and VIEWER_STATUS1. This is evidence of an over-demanding fixture, not a defect warranting weaker ordinary guards. Fixture must check delayed ACK then B input; loss with pending cycle checks report/TTY/reap and zero B input in a separate branch. The new product seal on ACTUAL owner mismatch remains needed for forced run/scope changes and is exercised with a real old ACK in the WS/PTY unit.

### t2-t3-owner-resume-tui-v15

```json
{
  "argv": [
    "/usr/bin/timeout",
    "180s",
    "/home/asaomaro/.cargo/bin/cargo",
    "test",
    "--release",
    "--locked",
    "-p",
    "sodashitsu-tui",
    "--lib"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 56.688,
  "log_sha256": "21318b03bce073dfc890fc7a0fc102cb4d5cc0ceee300506a1c9f287b5579a7e"
}
```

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

warning: `sodashitsu-tui` (lib test) generated 12 warnings
    Finished `release` profile [optimized] target(s) in 54.17s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/a5c47deeab1c1069/out/sodashitsu_tui-a5c47deeab1c1069)

running 350 tests
test clipboard::tests::builds_the_wayland_commands_from_fixed_arguments ... ok
test clipboard::tests::chooses_the_supported_mime_in_preference_order ... ok
test clipboard::tests::selects_the_declared_local_session_and_excludes_ssh_and_wsl ... ok
test clipboard::tests::requires_one_named_seat_from_the_compositor ... ok
test connection::dropped_file::tests::commit_receipt_loss_and_auth_change_keep_save_uncertain ... ok
test connection::dropped_file::tests::lane_bounds_inflight_chunks_and_cancel ... ok
test connection::dropped_file::tests::body_reports_premature_source_close_and_requires_credit ... ok
test connection::dropped_file::tests::saved_path_requires_current_managed_directory_and_safe_name ... ok
test connection::dropped_file::tests::retired_ids_are_consumed_without_reopening_lane_and_offsets_are_exact ... ok
test connection::clipboard::tests::accepts_only_a_bounded_absolute_image_path_in_the_uploaded_format ... ok
test connection::git::tests::post_rejects_invalid_content_type_and_declared_oversize ... ok
test connection::git::tests::run_identity_and_unavailable_errors_fail_closed ... ok
test connection::git::tests::scoped_errors_distinguish_confirmed_loss_from_unavailable ... ok
test connection::git::tests::four_public_git_reads_send_scoped_correlated_bodies ... ok
test connection::git::tests::envelopes_and_payloads_are_correlated_and_bounded ... ok
test connection::git::tests::scoped_git_routes_pin_physical_connection_and_keep_body ... ok
test connection::machine::tests::catalog_rejects_duplicate_rows_and_noncanonical_ids ... ok
test connection::machine::tests::only_enabled_online_rows_produce_expected_physical_binding ... ok
test connection::git::tests::scoped_status_checks_run_and_pane_identity ... ok
test connection::git::tests::scoped_post_preserves_error_codes_and_bounds_streamed_body ... ok
test connection::pane_arrangement::tests::begin_checks_owner_and_stopped_selection_with_other_live_run ... ok
test connection::pane_arrangement::tests::prepare_checks_runs_no_change_and_replace_hidden_live ... ok
test connection::machine::tests::scope_rejects_each_changed_identity_and_invalid_capabilities ... ok
test connection::git::tests::status_404_is_not_a_stopped_pane_and_cancel_drops_the_socket ... ok
test connection::pane_management::tests::strict_status_shape_operation_and_timeout_classification ... ok
test connection::machine::tests::owned_http_body_limit_and_cancel_drop_the_unix_stream ... ok
test clipboard::tests::reaps_a_real_helper_before_returning_from_cancel ... ok
test connection::schedules::tests::revisions_reject_stale_snapshots_but_new_connections_start_fresh ... ok
test connection::pane_management::tests::before_requires_the_original_layout_selection_and_runs ... ok
test connection::pane_transfer::tests::prepared_binds_owner_destination_reserved_and_selected_run ... ok
test connection::tab::graph::tests::late_older_attempt_or_phase_cannot_replace_confirmed_receipt ... ok
test connection::tab::graph::tests::timed_out_form_request_still_drains_its_late_reply ... ok
test connection::pane_arrangement::tests::rejects_wrong_status_operation_and_unsorted_runs ... ok
test connection::tab::graph::tests::watch_coalesces_and_discards_a_read_older_than_the_notification ... ok
test connection::tab::inbox::sort_tests::occurred_time_descending_then_uuid_and_unknown_last ... ok
test connection::pane_transfer::tests::malformed_and_wrong_operation_are_unknown ... ok
test connection::tab::inbox::tests::closing_pending_then_reopening_ignores_both_old_replies_and_old_events ... ok
test connection::tab::tests::an_exact_terminal_is_located_in_its_workspace_even_when_not_active ... ok
test connection::tab::inbox::tests::malformed_initial_and_active_events_are_not_empty_success ... ok
test connection::tab::inbox::tests::unsubscribe_ack_requires_exact_matching_watch_and_a_success_result ... ok
test connection::tab::tests::tab_selection_uses_the_current_workspaces_order_and_wraps ... ok
test connection::schedules::tests::only_a_valid_current_error_is_an_explicit_rejection ... ok
test connection::tab::tests::restore_empty_and_changed_run_require_explicit_selection ... ok
test connection::tab::questions::tests::changes_during_a_read_refresh_the_list_before_presenting ... ok
test connection::tab::questions::tests::current_id_and_origin_are_required_and_response_is_sent_once ... ok
test connection::tab::questions::tests::invalid_input_retains_current_question_and_unknown_outcome_clears_it ... ok
test connection::pane_transfer::tests::begun_rejects_duplicate_workspaces_and_long_labels ... ok
test connection::tab::tests::input_and_control_replies_do_not_consume_one_another ... ok
test connection::tab::tests::input_requires_the_acknowledged_target_and_run ... ok
test connection::tab::tests::unrelated_tabs_do_not_rebind_the_selected_geometry ... ok
test connection::tab::tests::label_metadata_does_not_change_selection_proof ... ok
test connection::tab::tests::one_packet_header_borrows_event_and_identity_without_choosing_a_frame_target_early ... ok
test connection::tab::waiting::tests::labels_cover_all_workspaces_and_track_membership_changes ... ok
test connection::tab::tests::arrangement_candidate_can_verify_before_paint_without_replacing_expected_run ... ok
test connection::tab::waiting::tests::waiting_subscribes_once_and_ignores_another_watch_and_older_snapshots ... ok
test connection::tab_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::tab::tests::workspace_choices_use_the_rendered_order_and_keep_the_shown_identity ... ok
test connection::tab::questions::tests::replies_with_presentation_and_repeated_list_ids_are_rejected ... ok
test connection::tab_management::tests::response_requires_status_and_operation_to_match ... ok
test connection::tab::waiting::decisions::tests::receipt_and_publication_must_both_arrive_in_either_order ... ok
test connection::tests::endpoint_accepts_only_a_numeric_loopback_origin_with_a_port ... ok
test connection::tests::input_reply_requires_the_exact_request_and_accepted_bytes ... ok
test connection::schedules::tests::timestamps_preserve_original_and_resolve_offsets_and_dst ... ok
test connection::tab::waiting::decisions::tests::an_early_snapshot_after_timeout_cannot_release_the_write ... ok
test connection::tests::response_requires_the_current_request_and_does_not_print_peer_messages ... ok
test file_source::tests::invalid_start_does_not_occupy_source_slot ... ok
test connection::tab::waiting::decisions::tests::an_explicit_failure_waits_for_a_read_and_a_replacement_can_stay_blocked ... ok
test connection::workspace_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test input::scrollback::tests::encodes_only_supported_tracking_and_coordinate_ranges ... ok
test connection::tab::tests::pane_candidate_does_not_replace_original_run_proof ... ok
test input::scrollback::tests::sgr_is_bounded_and_retains_epoch ... ok
test connection::workspace_management::tests::strict_context_and_result_classification ... ok
test file_source::tests::framed_protocol_handles_short_reads_and_limits ... ok
test input::tests::a_local_prefix_has_a_deadline_even_without_another_key ... ok
test graphics::tests::sixel_work_limit_applies_across_images ... ok
test graphics::tests::charges_are_shared_and_released_with_last_owner ... ok
test graphics::tests::ancillary_and_indexed_transparency_are_decoded_without_metadata ... ok
test file_source::tests::source_pins_inode_and_checks_empty_and_last_block ... ok
test graphics::tests::kitty_chunks_are_bounded_and_place_below_text ... ok
test connection::tab::tests::retired_file_reply_does_not_steal_input_or_frames_on_real_socket ... ok
test connection::pane_management::tests::real_pane_http_preserves_grant_and_nullable_and_bounds_response ... ok
test file_source::tests::source_recheck_rejects_change_and_non_regular ... ok
test input::tests::an_ambiguous_escape_probe_does_not_consume_new_bracket_text ... ok
test input::tests::an_incomplete_csi_from_before_activation_keeps_later_plain_text ... ok
test input::tests::an_unconfirmed_control_probe_releases_new_typing_and_keeps_local_quit ... ok
test input::tests::an_oversized_unconfirmed_string_releases_the_ordinary_bytes ... ok
test input::tests::another_typing_fragment_cannot_extend_the_ambiguous_control_deadline ... ok
test input::tests::a_split_paste_opener_or_utf8_key_is_unfinished_input ... ok
test input::tests::committed_text_control_keys_and_utf8_survive_split_reads ... ok
test input::tests::cycles_only_for_active_prefix_keys_and_discards_a_started_old_paste ... ok
test graphics::tests::sixel_respects_pixel_bounds_and_transparency ... ok
test input::tests::delayed_paste_keeps_the_original_eligibility_and_its_body_boundary ... ok
test input::tests::extended_characters_drop_invalid_formats_and_do_not_copy_response_bytes ... ok
test input::tests::all_lowercase_bracket_text_survives_a_stale_escape_probe ... ok
test input::tests::extended_characters_started_before_activation_are_discarded_as_units ... ok
test input::tests::each_partial_paste_start_remains_blocked_at_activation_even_after_timeout ... ok
test input::tests::encoding_uses_the_committed_pane_modes_and_a_single_paste_request ... ok
test input::tests::graph_window_extended_commands_are_not_folded_into_terminal_keys ... ok
test input::tests::incomplete_keys_and_paste_from_before_the_first_paint_are_not_replayed ... ok
test input::tests::even_the_two_byte_csi_introducer_can_hold_a_late_reply ... ok
test input::tests::malformed_paste_has_no_transferable_body ... ok
test input::tests::only_live_unwrapped_control_v_is_a_clipboard_request ... ok
test input::tests::delayed_reports_never_turn_into_pane_keys ... ok
test input::tests::ordinary_cursor_and_status_reports_are_not_keys ... ok
test graphics::tests::png_decode_rejects_trailing_bytes_and_preserves_alpha ... ok
test input::tests::overlong_terminal_replies_discard_their_tails_without_buffering ... ok
test connection::pane_arrangement::tests::http_accepts_large_valid_reply_and_rejects_above_128k ... ok
test input::tests::extended_characters_use_ordinary_terminal_bytes_at_every_split ... ok
test input::tests::paste_is_literal_even_across_a_split_end_marker ... ok
test input::tests::real_string_reports_can_still_complete_after_activation_in_separate_reads ... ok
test input::tests::fragmented_terminal_string_replies_are_consumed_through_the_terminator ... ok
test input::tests::oversized_paste_discards_the_entire_body_and_recovers_once ... ok
test input::tests::timing_out_an_activation_probe_preserves_a_split_utf8_character ... ok
test input::tests::tab_management_overlay_escape_and_paste_remain_distinct ... ok
test input::tests::waits_for_escape_and_sequences_then_routes_only_keys ... ok
test interactive::tests::a_painted_stopped_tab_enables_only_local_navigation ... ok
test interactive::tests::an_unfinished_outer_paste_is_not_an_idle_input ... ok
test input::tests::extended_local_chords_use_the_original_modifiers_and_input_boundary ... ok
test interactive::tests::arrangement_chord_and_replace_confirmation_require_distinct_reads ... ok
test input::tests::split_malformed_extended_input_is_discarded_before_the_next_key ... ok
test interactive::tests::batch_keeps_first_boundary_candidates_in_order ... ok
test input::tests::split_sgr_uses_the_epoch_at_its_first_escape ... ok
test interactive::tests::batch_preserves_key_mouse_and_release_order_and_old_mouse_bytes ... ok
test input::tests::stale_escape_leaves_unrecognized_string_introducers_as_typing ... ok
test connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit ... ok
test interactive::tests::file_chord_preserves_prior_read_and_reservation_orders_later_input ... ok
test interactive::tests::fills_the_byte_limit_without_truncating_or_merging_pastes ... ok
test interactive::tests::clipboard_reserves_its_position_and_releases_unused_capacity ... ok
test input::tests::string_reports_keep_every_split_across_activation ... ok
test interactive::tests::fixed_pane_chord_notifies_and_preserves_same_read_input ... ok
test interactive::tests::cancelling_reserved_file_preserves_only_queued_normal_input ... ok
test interactive::tests::file_ack_and_rejection_release_reservation_unknown_discards_old_queue ... ok
test interactive::tests::git_overlay_quarantines_paste_mouse_and_preexisting_input ... ok
test interactive::tests::graph_extended_entry_and_tag_keys_preserve_modifiers ... ok
test interactive::tests::history_overlay_routes_keys_and_never_pastes_into_pane ... ok
test interactive::tests::machine_open_discards_the_whole_read_and_partial_paste ... ok
test interactive::tests::fork_modal_consumes_only_a_fresh_confirm_or_cancel_and_never_pastes ... ok
test interactive::tests::focus_direction_requires_a_running_workspace_view_and_unmodified_keys ... ok
test interactive::tests::machine_open_quarantines_partial_paste_and_utf8_across_reads ... ok
test interactive::tests::machine_picker_and_disconnected_keep_cancel_open_and_quit_local ... ok
test interactive::tests::machine_reopen_rejects_backlog_and_keeps_fresh_disconnected_controls ... ok
test interactive::tests::graph_extended_printable_keys_are_local_form_input ... ok
test interactive::tests::machine_reopen_requires_both_chord_bytes_to_be_eligible ... ok
test interactive::tests::only_enabled_ready_input_routes_unmodified_tab_navigation_keys ... ok
test interactive::tests::opening_gate_discards_keys_but_keeps_quit_and_cancel ... ok
test interactive::tests::graph_overlay_quarantines_existing_input_and_routes_paste_locally ... ok
test interactive::tests::graph_window_keeps_split_paste_and_close_in_the_window_batch ... ok
test interactive::tests::ownership_switch_clears_opening_gate_and_new_input_works ... ok
test interactive::tests::pane_chord_and_confirmation_batches_are_distinct ... ok
test interactive::tests::question_form_batches_keys_and_pastes_and_drops_pre_paint_bytes ... ok
test interactive::tests::only_a_painted_workspace_tab_accepts_the_zoom_chord ... ok
test interactive::tests::question_form_extended_text_and_edit_keys_are_delivered_without_alt_or_meta ... ok
test interactive::tests::question_form_redraw_preserves_edits_and_marks_old_decisions ... ok
test interactive::tests::question_form_stale_escape_and_split_extended_key_stay_stale ... ok
test interactive::tests::mouse_budget_counts_in_flight_and_only_coalesces_adjacent_matching_moves ... ok
test interactive::tests::question_keys_use_the_painted_overlay_and_reject_modified_enter ... ok
test interactive::tests::queues_at_most_one_active_request_and_bounds_pending_jobs ... ok
test interactive::tests::selection_pause_preserves_working_capacity_and_discards_queued_input ... ok
test interactive::tests::splits_require_a_painted_workspace_tab_and_unmodified_direction_keys ... ok
test interactive::tests::schedule_overlay_keeps_keys_and_multiline_paste_out_of_pane ... ok
test interactive::tests::tab_management_chords_reach_fixed_and_stopped_tabs ... ok
test interactive::tests::waiting_list_uses_the_existing_hotkey_and_a_separate_input_boundary ... ok
test interactive::tests::question_form_long_utf8_paste_across_reads_is_bounded ... ok
test interactive::tests::tab_management_overlays_consume_keys_pastes_and_cancel ... ok
test interactive::tests::workspace_picker_consumes_only_local_keys_after_it_is_displayed ... ok
test interactive::tests::worktree_branch_editor_preserves_key_order_and_consumes_bracketed_paste ... ok
test navigation::tests::directional_neighbours_use_the_closest_matching_split_and_first_running_leaf ... ok
test navigation::tests::uses_the_split_order_and_skips_apps_in_the_current_tab ... ok
test projection::tests::an_already_classified_frame_still_checks_its_tag_and_complete_transaction ... ok
test projection::tests::compact_row_keys_preserve_the_exact_spelling_and_support_other_text_keys ... ok
test projection::tests::decodes_the_event_independently_of_order_without_relaxing_the_object_format ... ok
test projection::tests::copy_distinguishes_padding_real_space_and_combining_glyphs ... ok
test projection::tests::graphics_plan_requires_complete_visible_cells_and_preserves_wide_text ... ok
test projection::tests::invalid_or_missing_graphics_does_not_discard_text_commit ... ok
test projection::tests::native_commit_ignores_optional_graphics_and_paints_text ... ok
test projection::tests::browse_geometry_uses_same_rows_for_hits_and_graphics ... ok
test projection::tests::current_row_metadata_is_required_and_consistent ... ok
test projection::tests::missing_graphics_clears_previously_drawable_image ... ok
test projection::tests::native_trailing_tab_is_trimmed_for_copy_search_and_line_end ... ok
test projection::tests::search_repeats_in_both_directions_and_wraps ... ok
test projection::tests::scrollback_selection_copy_wrap_unicode_search_and_stale_keys ... ok
test projection::tests::search_wraps_back_to_a_single_match ... ok
test projection::tests::commits_current_producer_rows_and_reuses_only_referenced_delta_rows ... ok
test projection::tests::graphics_plan_uses_active_buffer_and_excludes_history ... ok
test projection::tests::invalid_reused_width_and_repeated_keys_leave_the_previous_snapshot_available ... ok
test projection::tests::metadata_exhaustion_keeps_text_and_later_graphics_recover ... ok
test projection::tests::tab_pane_paints_only_its_assigned_cells_and_clips_a_wide_edge ... ok
test projection::tests::tab_cursor_maps_into_the_visible_region_and_respects_hidden_or_clipped_cells ... ok
test tab_layout::tests::splits_nested_axes_with_the_existing_rounding_and_keeps_one_global_header ... ok
test projection::tests::uses_the_active_buffer_and_keeps_the_cursor_in_a_short_viewport ... ok
test tab_layout::tests::zoom_uses_the_entire_grid_and_tiny_regions_never_underflow ... ok
test projection::tests::rejects_wrong_run_incomplete_and_unsafe_rows_before_publishing ... ok
test tty::tests::aborted_frame_ledger_retains_only_targeted_cleanup ... ok
test projection::tests::unchanged_graphics_reuses_current_asset_and_bad_png_keeps_only_marker ... ok
test connection::tab::graph::tests::obsolete_large_read_results_are_evicted_before_mutation_results ... ok
test tty::tests::an_incomplete_cursor_reply_does_not_consume_the_quit_prefix ... ok
test tty::tests::capability_evidence_is_bounded_and_exact ... ok
test tty::tests::image_candidates_require_explicit_sixel_and_no_multiplexer ... ok
test projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe ... ok
test tty::tests::kitty_probe_is_a_decodable_png ... ok
test tty::tests::mode_queries_ignore_partial_and_unrelated_input ... ok
test projection::tests::selection_rejects_changed_intermediate_row_and_clamps_top_after_resize ... ok
test tty::tests::mouse_lease_restores_exclusive_tracking_and_encoding ... ok
test tty::tests::mouse_replies_keep_unsupported_and_permanent_states_distinct ... ok
test projection::tests::preserves_combining_marks_on_a_producer_tab_and_rejects_extra_base_glyphs ... ok
test tty::tests::contradictory_mouse_replies_fall_back_or_roll_back ... ok
test tty::tests::mouse_permanent_conflict_never_changes_the_terminal ... ok
test tty::tests::osc_copy_survives_caller_cancellation_before_restore ... ok
test file_source::tests::host_poll_reply_retains_partial_header_and_body_across_cancellation ... ok
test tty::tests::mouse_mismatched_verification_rolls_back_and_checks_previous_modes ... ok
test tty::tests::pane_image_candidates_respect_other_panes_ownership ... ok
test view::tab::agent_fork::branch::tests::branch_editing_preserves_unicode_boundaries_and_rejects_invalid_pastes ... ok
test view::tab::agent_fork::notice::tests::notice_result_and_reason_precede_the_long_checkout_path ... ok
test tty::tests::resize_reports_inside_a_paste_started_before_capability_are_ignored ... ok
test view::tab::agent_fork::tests::exiting_retires_the_notice_before_waiting_for_the_clipboard ... ok
test tty::tests::resize_discards_stale_replies_even_if_grid_returns_and_timeout_is_final ... ok
test view::tab::agent_fork::tests::leaving_before_a_fork_result_is_drawn_preserves_the_receipt ... ok
test view::tab::file_transfer::tests::confirmation_is_one_fresh_unmodified_key ... ok
test view::tab::file_transfer::tests::editor_add_delete_and_inspect_boundaries ... ok
test view::tab::file_transfer::tests::paste_keeps_complete_ordered_paths_and_quotes ... ok
test view::tab::agent_fork::worktree::tests::path_on_exit_is_escaped_and_branch_view_does_not_split_a_character ... ok
test view::tab::file_transfer::tests::remote_hold_is_remaining_time_and_never_zero_or_late ... ok
test view::tab::git::tests::changing_mode_or_back_invalidates_all_older_reads ... ok
test view::tab::git::tests::diff_scroll_and_control_characters_are_safe ... ok
test view::tab::git::tests::distinct_same_path_rows_and_navigation_are_preserved ... ok
test view::tab::git::tests::enter_then_escape_in_one_batch_clears_unsent_read ... ok
test view::tab::git::tests::history_pan_and_selection_survive_a_diff_round_trip ... ok
test projection::tests::graphics_browse_horizontal_clip_uses_source_and_destination_columns ... ok
test view::tab::file_transfer::tests::target_identity_allows_new_buffer_but_not_new_run_or_socket ... ok
test view::tab::git::tests::repository_disappearance_clears_all_cached_content ... ok
test view::tab::git::tests::switching_diff_never_displays_previous_patch_while_loading ... ok
test view::tab::file_transfer::tests::sent_prefix_alone_gets_ack_or_unknown ... ok
test view::tab::git::tests::local_project_invalidation_keeps_diff_back_then_close_and_notice ... ok
test view::tab::graph::connection_render_tests::both_link_and_fork_connect_to_the_correct_side_after_nodes_are_drawn ... ok
test view::tab::git::tests::remote_git_heading_identifies_the_selected_machine ... ok
test view::tab::graph::connection_render_tests::visible_node_text_keeps_child_counts_and_distinguishes_apps ... ok
test view::tab::graph::forms::tests::add_requires_separate_review_and_freezes_payload ... ok
test view::tab::graph::connection_render_tests::vertically_separated_nodes_keep_both_routes_visible_in_final_cells ... ok
test view::tab::git::tests::remote_refresh_keeps_the_same_diff_on_ordinary_failure_and_invalidates_on_owner_loss ... ok
test view::tab::graph::forms::tests::app_only_tabs_remain_targets_but_apps_never_become_endpoint_choices ... ok
test view::tab::graph::forms::tests::late_update_reply_does_not_fence_current_form_input ... ok
test view::tab::graph::forms::tests::paste_only_edits_text_and_narrow_output_filters_controls ... ok
test view::tab::graph::forms::tests::review_transition_fences_the_tail_of_a_single_batch ... ok
test view::tab::graph::forms::tests::conflict_reads_again_and_preserves_draft_without_resending ... ok
test view::tab::graph::forms::tests::stale_graph_cannot_confirm_mutation ... ok
test view::tab::graph::forms::tests::escape_during_add_closes_without_losing_payload_or_late_receipt ... ok
test view::tab::graph::forms::tests::unknown_never_continues_and_partial_requires_explicit_action ... ok
test view::tab::graph::layout::tests::labels_strip_terminal_and_direction_controls_and_clip_wide_characters ... ok
test view::tab::graph::layout::tests::node_and_background_drags_survive_own_redraw_and_never_click_after_motion ... ok
test view::tab::graph::layout::tests::resize_invalidates_gesture_and_extreme_segments_are_clipped ... ok
test view::tab::graph::window::tests::mouse_coordinates_are_limited_to_the_window_and_exclude_history ... ok
test view::tab::graph::tests::ids_names_keyboard_and_narrow_screen_are_visible_without_control_injection ... ok
test view::tab::history::tests::display_treats_session_fields_as_text ... ok
test view::tab::history::tests::focus_change_then_return_invalidates_the_original_selection ... ok
test view::tab::graph::window::tests::queued_mouse_requires_a_sent_press_and_current_generation ... ok
test view::tab::history::tests::narrow_view_keeps_selected_title_path_tail_and_utc_time ... ok
test view::tab::graph::forms::tests::text_cursor_edits_unicode_without_executing_pasted_enter ... ok
test view::tab::history::tests::path_pages_distinguish_equal_tails_and_return_to_tail ... ok
test view::tab::history::tests::selection_is_cleared_after_connection_failure ... ok
test view::tab::inbox::tests::details_extend_collisions_ignore_duplicates_and_obey_width ... ok
test view::tab::history::tests::child_focus_then_explicit_return_to_original_is_not_overwritten ... ok
test view::tab::history::tests::changed_project_cannot_be_restored_by_changing_it_back ... ok
test view::tab::inbox::tests::identity_reconciliation_retains_selection_across_reordering ... ok
test view::tab::inbox::tests::moved_or_replaced_row_clears_selection_without_auto_selecting_another ... ok
test view::tab::inbox::tests::strips_terminal_controls_and_bidi_but_keeps_unicode ... ok
test view::tab::inbox::tests::missing_and_future_occurrence_are_unknown ... ok
test projection::tests::enforces_frame_transaction_and_combined_retention_limits ... ok
test connection::git::tests::unsupported_remote_starts_no_git_or_status_or_project_connection ... ok
test connection::machine::tests::remote_legacy_http_rejects_before_connecting_to_a ... ok
test projection::tests::large_wire_with_many_valid_spans_draws_within_metadata_budget ... ok
test view::tab::machine::ownership_tests::file_switch_cancel_send_failure_preserves_typed_unknown_result ... ok
test view::tab::machine::ownership_tests::managed_child_requires_exact_new_run_and_layout_before_display ... ok
test view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key ... ok
test view::tab::machine::ownership_tests::real_viewer_cursor_respects_the_shared_body_and_rail ... ok
test view::tab::machine::ownership_tests::arrangement_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::ownership_tests::remote_git_capability_gates_open_before_input_is_suspended ... ok
test connection::pane_arrangement::tests::http_sends_once_and_preserves_grant ... ok
test view::tab::machine::ownership_tests::real_viewer_quarantines_the_whole_browse_boundary_read ... ok
test view::tab::machine::ownership_tests::redisplaying_same_tab_keeps_tab_return_but_changing_scope_clears_it ... ok
test view::tab::machine::ownership_tests::file_chunk_and_credit_events_only_write_when_heading_changes ... ok
test view::tab::machine::ownership_tests::file_returning_reserves_only_after_restored_frame_ack_and_starts_recheck ... ok
test view::tab::machine::ownership_tests::tab_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::ownership_tests::real_viewer_rail_drag_clamps_outside_and_does_not_mix_gestures ... ok
test view::tab::machine::ownership_tests::workspace_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::ownership_tests::transfer_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::ownership_tests::remote_unsupported_git_keeps_same_read_keys_for_the_current_pane ... ok
test view::tab::machine::tests::cancelled_candidate_keeps_disconnected_origin_reason_and_target ... ok
test view::tab::machine::tests::list_follows_cursor_and_filters_control_characters ... ok
test view::tab::machine::tests::picker_transport_keeps_live_restorable_and_preserves_disconnected_reason ... ok
test view::tab::machine::tests::catalog_failure_keeps_local_and_reconnect_distinguishes_offline_from_changed ... ok
test view::tab::machine::tests::same_target_from_another_realm_is_not_the_same_clipboard_owner ... ok
test view::tab::machine::tests::unauthorized_while_picking_overrides_live_and_cancel_does_not_restore ... ok
test view::tab::machine::ownership_tests::workspace_management_start_quarantines_same_read ... ok
test view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys ... ok
test view::tab::pane_arrangement::tests::ratio_uses_nearest_axis_and_draft ... ok
test view::tab::pane_arrangement::tests::replace_n_cancels_even_when_read_contains_other_keys ... ok
test view::tab::pane_arrangement::tests::phase_transition_drops_same_read_and_replace_requires_single_y ... ok
test view::tab::pane_management::tests::close_accepts_only_a_distinct_physical_y_read ... ok
test view::tab::pane_arrangement::tests::frame_identifies_source_peer_edge_and_scrolls_to_last_of_64 ... ok
test view::tab::pane_transfer::tests::colliding_ids_show_enlarge_and_block_confirmation_but_allow_cancel ... ok
test view::tab::pane_transfer::tests::confirmation_requires_one_fresh_key_and_rejects_paste ... ok
test view::tab::pane_transfer::tests::five_rows_show_identity_before_long_names_and_cancel_survives_small_size ... ok
test view::tab::pane_transfer::tests::kind_transition_discards_tail_and_collision_ids_extend ... ok
test view::tab::questions::form::tests::empty_optional_text_is_omitted_without_dropping_empty_edit_or_showing_condition ... ok
test view::tab::questions::form::tests::long_text_cursor_is_visible_after_edit_and_manual_scroll ... ok
test view::tab::questions::form::tests::form_view_handles_conditions_other_comments_rank_table_and_paste ... ok
test view::tab::questions::form::tests::focused_choice_rank_and_table_rows_follow_keyboard ... ok
test view::tab::questions::form::tests::optional_empty_multi_is_omitted_and_blank_other_is_rejected ... ok
test view::tab::questions::form::tests::same_read_edits_keep_draft_and_discard_decisions_without_validation ... ok
test view::tab::questions::tests::question_text_wraps_to_cells_and_only_prints_text ... ok
test view::tab::questions::form::tests::tiny_terminal_and_resize_preserve_draft_and_focus ... ok
test view::tab::schedule::tests::delayed_save_and_other_operations_do_not_close_a_new_draft ... ok
test view::tab::questions::form::tests::oversize_paste_does_not_modify_draft_and_sets_error ... ok
test view::tab::schedule::tests::delete_confirmation_is_bound_to_selected_id ... ok
test view::tab::schedule::tests::multiline_body_wraps_and_keeps_the_cursor_line_visible ... ok
test view::tab::schedule::tests::multiline_paste_and_escape_are_local_to_edit ... ok
test view::tab::schedule::tests::save_reply_cannot_close_a_draft_changed_while_saving ... ok
test view::tab::scrollback::tests::owner_distinguishes_realm_socket_scope_run_and_buffer ... ok
test view::tab::tab_management::draft::tests::unicode_editing_rejects_whole_invalid_insert ... ok
test view::tab::tab_management::tests::confirmation_is_explicit_and_labels_cannot_inject_terminal_commands ... ok
test view::tab::machine::ownership_tests::unsupported_workspace_management_keeps_same_read_keys ... ok
test view::tab::tests::ack_waits_for_the_cursor_tail_of_the_same_frame ... ok
test view::tab::tests::graphics_frame_failure_or_signal_never_acknowledges ... ok
test view::tab::tests::frame_queue_allows_another_pane_but_rejects_same_owner_or_pause ... ok
test view::tab::waiting::tests::same_rank_cannot_select_a_different_live_notice ... ok
test view::tab::workspace_management::tests::confirmation_shows_impact_and_sanitizes_label ... ok
test view::tab::tests::history_admission_rejects_queued_run_events ... ok
test view::tab::workspace_management::tests::workspace_return_is_scoped_to_the_child_and_focus_races_fail ... ok
test view::tests::pre_ack_rejects_queued_and_unexpected_frames_before_following_invalidation ... ok
test view::tests::an_expired_projection_is_ready_before_the_timer_driver_ticks ... ok
test view::tests::heading_marks_use_the_filtered_visible_width ... ok
test view::tests::resize_during_ack_waits_for_the_same_send_once ... ok
test projection::tests::selection_limit_does_not_allow_a_partial_copy ... ok
test tty::tests::mouse_interrupted_setting_keeps_restoration_ledger ... ok
test view::tab::machine::ownership_tests::file_reply_wakes_its_own_lane_and_unowned_reply_is_rejected ... ok
test view::tab::machine::ownership_tests::overlay_return_republishes_current_owner_and_file_chord_reopens_after_input ... ok
test view::tab::machine::ownership_tests::real_viewer_discards_browse_when_the_same_run_changes_buffer ... ok
test view::tab::machine::ownership_tests::real_viewer_preserves_same_read_key_and_mouse_order ... ok
test view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input ... ok
test view::tab::machine::ownership_tests::file_open_witness_returns_after_background_pane_last_ack ... ok
test view::tab::machine::ownership_tests::remote_file_pipeline_waits_for_all_chunk_acks_before_one_commit ... ok
test view::tab::machine::ownership_tests::failed_remote_source_cancels_old_stage_and_keeps_normal_input_usable ... ok
test tty::tests::mouse_unanswered_queries_do_not_start_a_lease ... ok
test projection::tests::copy_and_search_stop_at_their_independent_budgets ... ok
test view::tab::tests::graphics_frame_writes_the_tty_tail_before_acknowledging ... ok
test view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output ... ok
test tty::tests::osc_zero_byte_write_is_not_sent ... ok
test tty::tests::osc_partial_write_is_unknown_and_terminates_the_string ... ok
test view::tab::machine::ownership_tests::file_owner_switch_discards_old_queue_and_resumes_new_pane_input ... ok
test tty::tests::restores_the_actual_tty_after_a_blocked_draw ... ok

test result: ok. 350 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.44s


```

### t2-t3-negative-owner-resume-v15

```json
{
  "argv": [
    "/usr/bin/timeout",
    "180s",
    "/home/asaomaro/.cargo/bin/cargo",
    "test",
    "--release",
    "--locked",
    "-p",
    "sodashitsu-tui",
    "--lib",
    "view::tab::machine::ownership_tests::file_owner_switch_discards_old_queue_and_resumes_new_pane_input",
    "--",
    "--exact"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 101,
  "elapsed_seconds": 51.258,
  "log_sha256": "79ed0b2ccc2c578b05156fb251c945258be4317437a604d539a5075759c2a1ca"
}
```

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

warning: `sodashitsu-tui` (lib test) generated 12 warnings
    Finished `release` profile [optimized] target(s) in 51.14s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/a5c47deeab1c1069/out/sodashitsu_tui-a5c47deeab1c1069)

running 1 test
test view::tab::machine::ownership_tests::file_owner_switch_discards_old_queue_and_resumes_new_pane_input ... FAILED

failures:

---- view::tab::machine::ownership_tests::file_owner_switch_discards_old_queue_and_resumes_new_pane_input stdout ----

thread 'view::tab::machine::ownership_tests::file_owner_switch_discards_old_queue_and_resumes_new_pane_input' (2650831) panicked at crates/tui/src/view/tab/machine/ownership_tests.rs:2888:9:
assertion `left == right` failed
  left: None
 right: Some(Owner { realm: None, connection_epoch: eac10340-fd2b-4025-b591-0c246825d290, scope: TabScope { workspace: 30ae1ab6-b368-403d-bacb-1092f8233eab, tab: 6ae1d6e2-4f83-4604-90c3-26b7a77ab3ec }, target: Target { pane_id: 329abec6-bf01-4efc-bd61-37111122df5d, run_id: ee860d79-fac3-4792-8cd6-590962effd97 }, buffer: Normal })
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::machine::ownership_tests::file_owner_switch_discards_old_queue_and_resumes_new_pane_input

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 349 filtered out; finished in 0.05s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`

```

### t2-t3-same-fixed-owner-resume-v15

```json
{
  "argv": [
    ".git/aidev-notification-fixtures/tui-file-transfer-primary/t2-t3-fixed-tests-v15/tui-tests",
    "view::tab::machine::ownership_tests::file_owner_switch_discards_old_queue_and_resumes_new_pane_input",
    "--exact"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 0.375,
  "log_sha256": "7961ff222744b93fbc3910096ae72fd9181815ec129be49e1ce9d35b4424468e"
}
```

```text

running 1 test
test view::tab::machine::ownership_tests::file_owner_switch_discards_old_queue_and_resumes_new_pane_input ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 349 filtered out; finished in 0.37s


```

### t2-t3-owner-resume-fmt-v15

```json
{
  "argv": [
    "/home/asaomaro/.cargo/bin/cargo",
    "fmt",
    "--",
    "--check"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 5.797,
  "log_sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
}
```

```text

```

### t3-old-v7-ack-switch-negative-v1

```json
{
  "argv": [
    "env",
    "-i",
    "PATH=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin:/usr/bin:/bin",
    "HOME=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/home-v6",
    "LANG=C.UTF-8",
    "PYTHONDONTWRITEBYTECODE=1",
    "PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages",
    "SODA_FILE_STATE_CASE=ack_switch",
    "SODA_GRAPH_ARTIFACT_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary",
    "/usr/bin/timeout",
    "90s",
    "/usr/bin/python3",
    "scripts/terminal_file_transfer_state.py",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v7/soda",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v7/sodactl"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 1,
  "elapsed_seconds": 23.516,
  "log_sha256": "f8fd2264c1f36ed79608461e743b54f5cedf5071e7823a63d64034ff39e666c3"
}
```

```text
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/graph-file-state-ack_switch-7vn3alzn.tty sha256=006f67c71aca3c3505668eaf323950c3fbf1b1a22b503b7ff4d3cb9268ea502e
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 464, in <module>
    main(soda)
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 458, in main
    exercise(soda, Path(directory), mode)
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 290, in exercise
    terminal.until(marker(second), offset, timeout=20)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'READY_a348902d'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 466, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v7/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v7/sodactl', '--isolated']' returned non-zero exit status 1.

```

## Daemon recovery interrupted normal build v10

The daemon recovery message reports server restart. Build v10 receipt is exit -15 after39.669sec, with captured SIGTERM sender comm=codex/uid1000. No normal-v8 pair was saved. HEAD and origin remain73ecbc07; combined source16 SHA473126a5.../1865 files matches exactly. This is an interrupted build, not a compile/test failure or negative control. Root resumes the same release target as immutable attempt v11 without changing source.

```json
{
  "argv": [
    "/home/asaomaro/.cargo/bin/cargo",
    "build",
    "--release",
    "--locked",
    "-p",
    "sodashitsu-server",
    "--bin",
    "soda",
    "-p",
    "sodactl",
    "--bin",
    "sodactl"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": -15,
  "elapsed_seconds": 39.669,
  "log_sha256": "7490898daf32e6e10b9859ab7f0718d0f59f81041e5e1e4e5bc46279c0d5e743",
  "signal_audit": true
}

```

```json
{
  "signal": 15,
  "sender_pid": 895319,
  "sender_uid": 1000,
  "sender_comm": "codex",
  "code": 0,
  "elapsed_seconds": 39.64929723739624
}

```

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

   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
warning: unused import: `OriginHints`
 --> crates/server/src/runtime/panes/pane_management.rs:7:43
  |
7 |     CloseImpact, ClosePlan, DisplayedRun, OriginHints, PaneLabelCheck,
  |                                           ^^^^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-tui` (lib) generated 14 warnings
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


```

## Recovered build v11, candidate v8 and real owner-switch positive

Build v11 PASS271.556sec/no SIGTERM; source16 full manifest matches before save and after actual switch. Saved normal pair HEAD73ecbc07: soda SHA `b27f92d3f5bf414b4485e02c9a73e3795f62d574f67f889dbef02be874077945`,77477624bytes/0755; CLI SHA389735.../12770936bytes/0755. Both ordinary two-pane editor admission and later owner-change fresh-input restoration now pass the selected real switch scenario6.442sec. Setup-time B receipt is fixed and checked before fresh probe and afterward, preventing old queue data from being hidden in a later baseline. Old A receives only startupR and legitimate independent OTHER; B receives freshRNEW only, held response release/quiet periods do not add paths or QUEUED. Same PID/run, outer TTY restore and child reap complete. Earlier saved v7 failed this operation at new-pane readiness.

A fresh Terra fixture-only author moved held HTTP201 release AFTER visible1saved/1unknown in the lease-revocation scenario, avoiding a race that would legitimately reveal saved row2 first. No weakened count/receipt/TTY/reap checks and guaranteed failure release stay intact. After author STOP, root verified the ONLY difference from build source16 is scripts/terminal_file_transfer_state.py; AST passes. New source17 SHA `a9ff2d36d2ad2308fd984d35d385a8cbfd3afc815cf5b622b3919f4927cff21e`,1865 files. Same fixed normal pair, no rebuild. Required whole state run is pending; T3 remains unchecked.

### t3-build-normal-v11

```json
{
  "argv": [
    "/home/asaomaro/.cargo/bin/cargo",
    "build",
    "--release",
    "--locked",
    "-p",
    "sodashitsu-server",
    "--bin",
    "soda",
    "-p",
    "sodactl",
    "--bin",
    "sodactl"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 271.556,
  "log_sha256": "fa1f4763df813cf05e6e0990618ba4a1e9b3b95552cd8ad58f5e740f612de7bc",
  "signal_audit": false
}
```

```text
warning: unused import: `STANDARD`
 --> third_party/alacritty_terminal/src/term/kitty_graphics.rs:5:69
  |
5 |     engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
  |                                                                     ^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `alacritty_terminal` (lib) generated 1 warning (run `cargo fix --lib -p alacritty_terminal` to apply 1 suggestion)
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

warning: `sodashitsu-tui` (lib) generated 14 warnings
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
warning: unused import: `OriginHints`
 --> crates/server/src/runtime/panes/pane_management.rs:7:43
  |
7 |     CloseImpact, ClosePlan, DisplayedRun, OriginHints, PaneLabelCheck,
  |                                           ^^^^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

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
    Finished `release` profile [optimized] target(s) in 4m 30s

```

### t3-state-switch-fixed-v8-v1

```json
{
  "argv": [
    "env",
    "-i",
    "PATH=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin:/usr/bin:/bin",
    "HOME=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/home-v6",
    "LANG=C.UTF-8",
    "PYTHONDONTWRITEBYTECODE=1",
    "PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages",
    "SODA_FILE_STATE_CASE=switch",
    "SODA_GRAPH_ARTIFACT_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary",
    "/usr/bin/timeout",
    "90s",
    "/usr/bin/python3",
    "scripts/terminal_file_transfer_state.py",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/soda",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/sodactl"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 6.442,
  "log_sha256": "b8c68505cd6f2cce2c435e4a1b0195a70434df05ebba98f9d0982a6d68447155"
}
```

```text
ok private file transfer state: switch

```

## T3 再開後の失効・run再起動の実経路検証

同じ保存済みnormal-v8 pairを使用。全11ケース実行では最初の9ケースが通過し、run終了後に旧viewerへ切替キーを送る試験側の前提で停止した。通常viewerはrun終了を報告して正常終了するため、再起動後は新しい通常sodaを起動して同じpaneの新runへの入力と旧入力の非混入を検証するよう修正した。続くrestart-v2は復元・終了済みの旧PTYを観測し続けた試験側の誤り。restart-v3は旧receiptを固定したまま新しい通常viewerで確認し通過。lease-v2も通過。これらの試験側失敗は製品の負対照として数えない。Rust/Cargo/web入力は350件通過時のまま、スクリプトのみ変更。最終source-freeze-t3-restart-v19は1865 files / SHA256 0ce16b85e7f3f4a7f8211c649142b2a7fcc4ff2e6476318f10b27dd4310a3cf6。

### t3-states-fixed-v8-v1

```json
{
  "argv": [
    "env",
    "-i",
    "PATH=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin:/usr/bin:/bin",
    "HOME=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/home-v6",
    "LANG=C.UTF-8",
    "PYTHONDONTWRITEBYTECODE=1",
    "PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages",
    "SODA_GRAPH_ARTIFACT_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary",
    "/usr/bin/timeout",
    "240s",
    "/usr/bin/python3",
    "scripts/terminal_file_transfer_state.py",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/soda",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/sodactl"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 1,
  "elapsed_seconds": 118.821,
  "log_sha256": "9683fb65db3033ab1e6ace1655c556a7ee2f2ce115743d5f46fbb84c6a0ebedd"
}
```

```text
ok private file transfer state: release
ok private file transfer state: cut
ok private file transfer state: cancel
ok private file transfer state: deadline
ok private file transfer state: ack
ok private file transfer state: switch
ok private file transfer state: ack_switch
ok private file transfer state: ack_switch_lost
ok private file transfer state: source_cancel
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/graph-file-state-restart-zvpjkban.tty sha256=9c7110615963f82f7154269425a254cf497b1c1f96c32a839c509fd5d5e0e52a
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 478, in <module>
    main(soda)
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 472, in main
    exercise(soda, Path(directory), mode)
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 436, in exercise
    terminal.until(marker(pane), after, timeout=20)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 421, in until
    self.receive(left, marker)
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 425, in receive
    assert ready, f"outer PTY did not display {marker!r}"
           ^^^^^
AssertionError: outer PTY did not display b'READY_f979de16'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 480, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/sodactl', '--isolated']' returned non-zero exit status 1.

```

### t3-state-lease-fixed-v8-v2

```json
{
  "argv": [
    "env",
    "-i",
    "PATH=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin:/usr/bin:/bin",
    "HOME=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/home-v6",
    "LANG=C.UTF-8",
    "PYTHONDONTWRITEBYTECODE=1",
    "PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages",
    "SODA_GRAPH_ARTIFACT_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary",
    "SODA_FILE_STATE_CASE=lease",
    "/usr/bin/timeout",
    "90s",
    "/usr/bin/python3",
    "scripts/terminal_file_transfer_state.py",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/soda",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/sodactl"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 5.115,
  "log_sha256": "0c088c922cc5bdd221332b77abdfefb7e9108e319b0bb0035c02f12419be1e18"
}
```

```text
ok private file transfer state: lease

```

### t3-state-restart-fixed-v8-v2

```json
{
  "argv": [
    "env",
    "-i",
    "PATH=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin:/usr/bin:/bin",
    "HOME=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/home-v6",
    "LANG=C.UTF-8",
    "PYTHONDONTWRITEBYTECODE=1",
    "PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages",
    "SODA_GRAPH_ARTIFACT_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary",
    "SODA_FILE_STATE_CASE=restart",
    "/usr/bin/timeout",
    "90s",
    "/usr/bin/python3",
    "scripts/terminal_file_transfer_state.py",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/soda",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/sodactl"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 1,
  "elapsed_seconds": 3.54,
  "log_sha256": "e9c93933086e9dd365d812aaecfc2184d9986a5e47038b805fa517e31d5ceb99"
}
```

```text
/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/graph-file-state-restart-22d1zb8k.tty sha256=091930d7d2440a85e815444841bb1b47d1af45af2c040d815990e49233a630a1
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 491, in <module>
    main(soda)
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 485, in main
    exercise(soda, Path(directory), mode)
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 440, in exercise
    assert_stays(terminal, receipt, before)
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 171, in assert_stays
    terminal.receive(min(.1, remaining), b'input quiet period')
  File "/workspaces/sodashiitsu-rust/scripts/smoke_terminal_viewer.py", line 432, in receive
    assert chunk, f"outer PTY closed before {marker!r}"
           ^^^^^
AssertionError: outer PTY closed before b'input quiet period'
Traceback (most recent call last):
  File "/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py", line 493, in <module>
    subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
  File "/usr/lib/python3.12/subprocess.py", line 571, in run
    raise CalledProcessError(retcode, process.args,
subprocess.CalledProcessError: Command '['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork', '--kill-child', '--mount-proc', '--propagation', 'private', '/usr/bin/python3', '/workspaces/sodashiitsu-rust/scripts/terminal_file_transfer_state.py', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/soda', '/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/sodactl', '--isolated']' returned non-zero exit status 1.

```

### t3-state-restart-fixed-v8-v3

```json
{
  "argv": [
    "env",
    "-i",
    "PATH=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin:/usr/bin:/bin",
    "HOME=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/home-v6",
    "LANG=C.UTF-8",
    "PYTHONDONTWRITEBYTECODE=1",
    "PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages",
    "SODA_FILE_STATE_CASE=restart",
    "SODA_GRAPH_ARTIFACT_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary",
    "/usr/bin/timeout",
    "90s",
    "/usr/bin/python3",
    "scripts/terminal_file_transfer_state.py",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/soda",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/sodactl"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 5.24,
  "log_sha256": "76d6792f9eb44a968d2d71ec3f79bd4bc5700984d2b0790f15ef377494b4a48c"
}
```

```text
ok private file transfer state: restart

```

## T3 通常操作と関連回帰の固定pair検証

全コマンドは保存済みnormal-v8の同じsoda/sodactlを使用し、両SHA・modeを再照合した。全11状態ケースは前節の通過を合わせて確認済み。通常操作の全実行では権限拒否、bracketed paste込み8192 bytesの完全な先頭列、local/SSH 256 MiB、非対応SSH無保存、source EOF後のSSH最終commit保持を確認。容量試験の3.587秒/17.744秒はこの隔離fixture条件だけの値。既存回帰は通常1/9/32pane入力、実X11画像clipboard、6種質問、通常両入口グラフ、Web local/SSH 2件。Waylandは今回の関連検証対象に含めず、全OSの再検証とは主張しない。source-freeze-t3-restart-v19を前後照合し全1865入力一致。

### t3-basic-expanded-fixed-v8-v1

```json
{
  "argv": [
    "env",
    "-i",
    "PATH=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin:/usr/bin:/bin",
    "HOME=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/home-v6",
    "LANG=C.UTF-8",
    "PYTHONDONTWRITEBYTECODE=1",
    "PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages",
    "SODA_GRAPH_ARTIFACT_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary",
    "/usr/bin/timeout",
    "300s",
    "/usr/bin/python3",
    "scripts/smoke_terminal_file_transfer.py",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/soda",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/sodactl"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 112.098,
  "log_sha256": "053c6efd6393c55431ffd719bc11ed05a6574fe7f864acc35e874264dd04cf1c"
}
```

```text
ok ordinary entry, two saved files and same-run input
256 MiB transfer completed in 3.587 seconds
ok 256 MiB total boundary: two saved files matched size and streamed SHA-256
ok ordinary entry, two saved files and same-run input
ok unreadable regular file rejected before upload with DAC capabilities removed
ok 8192 byte input budget pasted only complete saved prefix
256 MiB transfer completed in 17.744 seconds
ok 256 MiB total boundary: two saved files matched size and streamed SHA-256
ok registered SSH entry saved both files on B and kept A input unchanged
ok unsupported SSH rejected transfer without saving and kept B input available
ok SSH final commit reply held after source EOF, then both paths and queued input arrived

```

### t3-regression-input-fixed-v8-v1

```json
{
  "argv": [
    "env",
    "-i",
    "PATH=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin:/usr/bin:/bin",
    "HOME=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/home-v6",
    "LANG=C.UTF-8",
    "PYTHONDONTWRITEBYTECODE=1",
    "PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages",
    "SODA_TEST_XVFB=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/gui/usr/bin/Xvfb",
    "SODA_GRAPH_ARTIFACT_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary",
    "/usr/bin/timeout",
    "180s",
    "unshare",
    "--user",
    "--map-root-user",
    "--mount",
    "--net",
    "--pid",
    "--fork",
    "--kill-child",
    "--mount-proc",
    "--propagation",
    "private",
    "/usr/bin/python3",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/run-private-command-v1.py",
    "/usr/bin/python3",
    "scripts/smoke_terminal_tab_input.py",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/soda"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 19.792,
  "log_sha256": "77abcd3c1c50e2c65a791e2d2936c6093308e72b778139c3380b70407c4dd915"
}
```

```text
ok 1 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok 9 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok 32 actual panes stayed visible during scoped key, UTF-8, paste and selection
ok a held input reply delayed selection and discarded old queued and physical input
ok logout, transport cut and replacement of a run restored the real TTY without replay
ok a tab with only stopped terminals explained why input was unavailable
ok an 18-column terminal kept the active pane visible before accepting its input
ok a queued tab change stopped input even with bytes already on the physical TTY

```

### t3-regression-x11-fixed-v8-v1

```json
{
  "argv": [
    "env",
    "-i",
    "PATH=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin:/usr/bin:/bin",
    "HOME=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/home-v6",
    "LANG=C.UTF-8",
    "PYTHONDONTWRITEBYTECODE=1",
    "PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages",
    "SODA_TEST_XVFB=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/gui/usr/bin/Xvfb",
    "SODA_GRAPH_ARTIFACT_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary",
    "/usr/bin/timeout",
    "180s",
    "unshare",
    "--user",
    "--map-root-user",
    "--mount",
    "--net",
    "--pid",
    "--fork",
    "--kill-child",
    "--mount-proc",
    "--propagation",
    "private",
    "/usr/bin/python3",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/run-private-command-v1.py",
    "/usr/bin/python3",
    "scripts/smoke_terminal_tab_clipboard.py",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/soda"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 7.922,
  "log_sha256": "4b3ead057c568f0a919619ee796c27cff30045bea3b54dcd3eb69f1c75a8c216"
}
```

```text
ok actual PNG used the visible run, kept key order, discarded a held path on switching, and fell back on text
ok an available HTTP image waited for a split selection key and its path was discarded
ok selecting another pane and quitting both reaped the actual pending clipboard helper
ok logout, disconnect and a replaced run discarded delayed image paths and restored the original TTY
ok Linux X11 multipane clipboard

```

### t3-regression-questions-fixed-v8-v1

```json
{
  "argv": [
    "env",
    "-i",
    "PATH=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin:/usr/bin:/bin",
    "HOME=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/home-v6",
    "LANG=C.UTF-8",
    "PYTHONDONTWRITEBYTECODE=1",
    "PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages",
    "SODA_TEST_XVFB=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/gui/usr/bin/Xvfb",
    "SODA_GRAPH_ARTIFACT_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary",
    "/usr/bin/timeout",
    "180s",
    "unshare",
    "--user",
    "--map-root-user",
    "--mount",
    "--net",
    "--pid",
    "--fork",
    "--kill-child",
    "--mount-proc",
    "--propagation",
    "private",
    "/usr/bin/python3",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/run-private-command-v1.py",
    "/usr/bin/python3",
    "scripts/smoke_terminal_question_forms.py",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/soda",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/sodactl"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 3.215,
  "log_sha256": "3b1c877a6010cd6915775d7e471ed103e0238bb65983a0fd4caef823af8b50ba"
}
```

```text
six-kind identity: {"question_id": "819c1414-a75c-44d9-92d7-6027ba468a3f", "run_id": "564abbf1-a5f4-4643-8813-f8f5c5a70b46"}
ok six-kind shared fixture over real CLI and TUI PTYs

```

### t3-regression-graph-fixed-v8-v1

```json
{
  "argv": [
    "env",
    "-i",
    "PATH=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin:/usr/bin:/bin",
    "HOME=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/home-v6",
    "LANG=C.UTF-8",
    "PYTHONDONTWRITEBYTECODE=1",
    "PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages",
    "SODA_TEST_XVFB=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/gui/usr/bin/Xvfb",
    "SODA_GRAPH_ARTIFACT_DIR=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary",
    "/usr/bin/timeout",
    "180s",
    "unshare",
    "--user",
    "--map-root-user",
    "--mount",
    "--net",
    "--pid",
    "--fork",
    "--kill-child",
    "--mount-proc",
    "--propagation",
    "private",
    "/usr/bin/python3",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/run-private-command-v1.py",
    "/usr/bin/python3",
    "scripts/smoke_terminal_agent_graph.py",
    "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/soda"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 23.218,
  "log_sha256": "65e2526916bc9e4ccd5db39d993fea8a0239dd632a726098091c25c73459b51c"
}
```

```text
ok actual graph pane identity
ok TUI graph caught up: Current paused
ok TUI graph caught up: Current active
ok TUI graph caught up: 1 links
ok TUI graph caught up: Trigger, 0/2
ok TUI graph caught up: 0 links
ok ordinary entry graph identity, movement, window, input and resized first frame
ok actual graph pane identity
ok TUI graph caught up: Current paused
ok TUI graph caught up: Current active
ok TUI graph caught up: 1 links
ok TUI graph caught up: Trigger, 0/2
ok TUI graph caught up: 0 links
ok ordinary entry graph identity, movement, window, input and resized first frame

```

### t3-regression-web-fixed-v8-v1

```json
{
  "argv": [
    "env",
    "-i",
    "PATH=/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin:/usr/bin:/bin",
    "HOME=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/home-v6",
    "LANG=C.UTF-8",
    "PYTHONDONTWRITEBYTECODE=1",
    "SODA_SERVER_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/soda",
    "SODA_TEST_SODACTL_BIN=/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v8/sodactl",
    "SODA_TEST_PYTHONPATH=/home/asaomaro/.local/lib/python3.12/site-packages",
    "PLAYWRIGHT_BROWSERS_PATH=/home/asaomaro/.cache/ms-playwright",
    "/usr/bin/timeout",
    "180s",
    "unshare",
    "--user",
    "--map-root-user",
    "--mount",
    "--net",
    "--pid",
    "--fork",
    "--kill-child",
    "--mount-proc",
    "--propagation",
    "private",
    "/usr/bin/python3",
    ".git/aidev-notification-fixtures/tui-file-transfer-primary/run-private-command-v1.py",
    "/home/asaomaro/.local/share/fnm/node-versions/v26.13.1/installation/bin/node",
    "web/node_modules/@playwright/test/cli.js",
    "test",
    "--config",
    "web/playwright.config.ts",
    "terminal-dropped-file.spec.ts",
    "machine-file-transfer.spec.ts",
    "--grep",
    "dropping onto an unselected terminal|files reach the selected SSH run"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 32.344,
  "log_sha256": "0681596e148510c755c8ffe239bb5eefb93cf430729458513b316b8d66f7ab68"
}
```

```text

Running 2 tests using 1 worker

[1/2] web/tests/machine-file-transfer.spec.ts:24:1 › files reach the selected SSH run in order with exact bytes
[2/2] web/tests/terminal-dropped-file.spec.ts:70:1 › dropping onto an unselected terminal reserves input order and inserts a safely quoted path
  2 passed (31.6s)

```

## cross R1: 保持した詳細結果の所有者制限

DisplayResultへOwnerを保持し、件数と詳細表示に同じsame_target判定を使用。見出し・終了報告は維持。実WS/PTYのseal→preserveで元Owner/alternate bufferは詳細あり、別pane/run/tab/epoch/realmはなしを検証。350/350通過。負対照は所有者filterだけを外し、別paneに結果が見えるassertで実失敗（exit101、コンパイル失敗ではない）。元ソースの全bytes/modeを復元し、全1865 source一致を確認。その後、保存済みの同じ正例libtest SHA 7de9d705e52ee4e8a1f9c352f1ef7f4bd683fd473c6f3a2461d75b12b304270d /0755を再実行し通過、SHA/modeも一致。shared targetのlibtestは負対照版のままなので以降の正例には保存済み版を使う。

```json
{
  "source_freeze": "source-freeze-t2-t3-display-owner-v20.json",
  "binary": "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/t2-t3-fixed-tests-v20/tui-tests",
  "sha256": "7de9d705e52ee4e8a1f9c352f1ef7f4bd683fd473c6f3a2461d75b12b304270d",
  "mode": 493,
  "tests": 350
}
```

```json
{
  "restored_exact": true,
  "source_sha256": "821b2d46a719b5a8450a1b654348e6464806f95c1567f2beff3dbe4bdaa407ac",
  "source_mode": 420,
  "exit": 101,
  "policy": "remove only retained result owner guard"
}
```

### t2-t3-display-owner-fmt-v20

```json
{
  "argv": [
    "/home/asaomaro/.cargo/bin/cargo",
    "fmt"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 5.913,
  "log_sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
}
```

```text

```

### t2-t3-display-owner-fmt-check-v20

```json
{
  "argv": [
    "/home/asaomaro/.cargo/bin/cargo",
    "fmt",
    "--",
    "--check"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 5.238,
  "log_sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
}
```

```text

```

### t2-t3-display-owner-tui-v20

```json
{
  "argv": [
    "/usr/bin/timeout",
    "180s",
    "/home/asaomaro/.cargo/bin/cargo",
    "test",
    "--release",
    "--locked",
    "-p",
    "sodashitsu-tui",
    "--lib"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 60.358,
  "log_sha256": "f10fc21384c4384005f291b017327479db7af5596dc00412918615b689323d46"
}
```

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

warning: `sodashitsu-tui` (lib test) generated 12 warnings
    Finished `release` profile [optimized] target(s) in 57.79s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/a5c47deeab1c1069/out/sodashitsu_tui-a5c47deeab1c1069)

running 350 tests
test clipboard::tests::chooses_the_supported_mime_in_preference_order ... ok
test clipboard::tests::requires_one_named_seat_from_the_compositor ... ok
test clipboard::tests::selects_the_declared_local_session_and_excludes_ssh_and_wsl ... ok
test clipboard::tests::builds_the_wayland_commands_from_fixed_arguments ... ok
test connection::clipboard::tests::accepts_only_a_bounded_absolute_image_path_in_the_uploaded_format ... ok
test connection::dropped_file::tests::body_reports_premature_source_close_and_requires_credit ... ok
test connection::dropped_file::tests::commit_receipt_loss_and_auth_change_keep_save_uncertain ... ok
test connection::dropped_file::tests::lane_bounds_inflight_chunks_and_cancel ... ok
test connection::dropped_file::tests::saved_path_requires_current_managed_directory_and_safe_name ... ok
test connection::dropped_file::tests::retired_ids_are_consumed_without_reopening_lane_and_offsets_are_exact ... ok
test connection::git::tests::run_identity_and_unavailable_errors_fail_closed ... ok
test connection::git::tests::scoped_errors_distinguish_confirmed_loss_from_unavailable ... ok
test connection::git::tests::four_public_git_reads_send_scoped_correlated_bodies ... ok
test connection::git::tests::scoped_git_routes_pin_physical_connection_and_keep_body ... ok
test connection::git::tests::scoped_status_checks_run_and_pane_identity ... ok
test connection::machine::tests::only_enabled_online_rows_produce_expected_physical_binding ... ok
test connection::machine::tests::catalog_rejects_duplicate_rows_and_noncanonical_ids ... ok
test connection::git::tests::status_404_is_not_a_stopped_pane_and_cancel_drops_the_socket ... ok
test connection::machine::tests::scope_rejects_each_changed_identity_and_invalid_capabilities ... ok
test connection::machine::tests::owned_http_body_limit_and_cancel_drop_the_unix_stream ... ok
test connection::pane_arrangement::tests::begin_checks_owner_and_stopped_selection_with_other_live_run ... ok
test connection::pane_arrangement::tests::rejects_wrong_status_operation_and_unsorted_runs ... ok
test connection::pane_management::tests::before_requires_the_original_layout_selection_and_runs ... ok
test connection::pane_arrangement::tests::prepare_checks_runs_no_change_and_replace_hidden_live ... ok
test connection::git::tests::envelopes_and_payloads_are_correlated_and_bounded ... ok
test connection::schedules::tests::only_a_valid_current_error_is_an_explicit_rejection ... ok
test connection::schedules::tests::revisions_reject_stale_snapshots_but_new_connections_start_fresh ... ok
test connection::pane_management::tests::strict_status_shape_operation_and_timeout_classification ... ok
test connection::tab::graph::tests::late_older_attempt_or_phase_cannot_replace_confirmed_receipt ... ok
test connection::pane_transfer::tests::begun_rejects_duplicate_workspaces_and_long_labels ... ok
test connection::tab::graph::tests::timed_out_form_request_still_drains_its_late_reply ... ok
test connection::tab::inbox::tests::closing_pending_then_reopening_ignores_both_old_replies_and_old_events ... ok
test connection::tab::inbox::tests::malformed_initial_and_active_events_are_not_empty_success ... ok
test connection::git::tests::post_rejects_invalid_content_type_and_declared_oversize ... ok
test connection::tab::graph::tests::watch_coalesces_and_discards_a_read_older_than_the_notification ... ok
test connection::tab::questions::tests::changes_during_a_read_refresh_the_list_before_presenting ... ok
test clipboard::tests::reaps_a_real_helper_before_returning_from_cancel ... ok
test connection::tab::inbox::tests::unsubscribe_ack_requires_exact_matching_watch_and_a_success_result ... ok
test connection::pane_transfer::tests::prepared_binds_owner_destination_reserved_and_selected_run ... ok
test connection::tab::questions::tests::current_id_and_origin_are_required_and_response_is_sent_once ... ok
test connection::tab::tests::input_and_control_replies_do_not_consume_one_another ... ok
test connection::pane_transfer::tests::malformed_and_wrong_operation_are_unknown ... ok
test connection::tab::questions::tests::invalid_input_retains_current_question_and_unknown_outcome_clears_it ... ok
test connection::tab::tests::input_requires_the_acknowledged_target_and_run ... ok
test connection::tab::tests::arrangement_candidate_can_verify_before_paint_without_replacing_expected_run ... ok
test connection::tab::tests::restore_empty_and_changed_run_require_explicit_selection ... ok
test connection::tab::tests::an_exact_terminal_is_located_in_its_workspace_even_when_not_active ... ok
test connection::tab::inbox::sort_tests::occurred_time_descending_then_uuid_and_unknown_last ... ok
test connection::tab::tests::workspace_choices_use_the_rendered_order_and_keep_the_shown_identity ... ok
test connection::tab::tests::label_metadata_does_not_change_selection_proof ... ok
test connection::tab::waiting::decisions::tests::an_early_snapshot_after_timeout_cannot_release_the_write ... ok
test connection::tab::tests::one_packet_header_borrows_event_and_identity_without_choosing_a_frame_target_early ... ok
test connection::tab::questions::tests::replies_with_presentation_and_repeated_list_ids_are_rejected ... ok
test connection::tab::waiting::decisions::tests::an_explicit_failure_waits_for_a_read_and_a_replacement_can_stay_blocked ... ok
test connection::tab::tests::retired_file_reply_does_not_steal_input_or_frames_on_real_socket ... ok
test connection::tab::tests::tab_selection_uses_the_current_workspaces_order_and_wraps ... ok
test connection::tab::tests::unrelated_tabs_do_not_rebind_the_selected_geometry ... ok
test connection::tab::waiting::tests::waiting_subscribes_once_and_ignores_another_watch_and_older_snapshots ... ok
test connection::tab_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::tab_management::tests::response_requires_status_and_operation_to_match ... ok
test connection::tests::endpoint_accepts_only_a_numeric_loopback_origin_with_a_port ... ok
test connection::tests::input_reply_requires_the_exact_request_and_accepted_bytes ... ok
test connection::tests::response_requires_the_current_request_and_does_not_print_peer_messages ... ok
test connection::git::tests::scoped_post_preserves_error_codes_and_bounds_streamed_body ... ok
test connection::pane_management::tests::real_pane_http_preserves_grant_and_nullable_and_bounds_response ... ok
test connection::tab::waiting::tests::labels_cover_all_workspaces_and_track_membership_changes ... ok
test connection::workspace_management::tests::strict_context_and_result_classification ... ok
test file_source::tests::framed_protocol_handles_short_reads_and_limits ... ok
test connection::tab::tests::pane_candidate_does_not_replace_original_run_proof ... ok
test connection::workspace_management::tests::gateway_timeout_is_unknown_after_possible_admission ... ok
test connection::tab::waiting::decisions::tests::receipt_and_publication_must_both_arrive_in_either_order ... ok
test file_source::tests::invalid_start_does_not_occupy_source_slot ... ok
test graphics::tests::kitty_chunks_are_bounded_and_place_below_text ... ok
test graphics::tests::png_decode_rejects_trailing_bytes_and_preserves_alpha ... ok
test graphics::tests::charges_are_shared_and_released_with_last_owner ... ok
test input::scrollback::tests::sgr_is_bounded_and_retains_epoch ... ok
test input::tests::a_local_prefix_has_a_deadline_even_without_another_key ... ok
test input::tests::a_split_paste_opener_or_utf8_key_is_unfinished_input ... ok
test connection::schedules::tests::timestamps_preserve_original_and_resolve_offsets_and_dst ... ok
test graphics::tests::sixel_work_limit_applies_across_images ... ok
test connection::pane_arrangement::tests::http_accepts_large_valid_reply_and_rejects_above_128k ... ok
test file_source::tests::source_recheck_rejects_change_and_non_regular ... ok
test input::tests::all_lowercase_bracket_text_survives_a_stale_escape_probe ... ok
test input::tests::an_ambiguous_escape_probe_does_not_consume_new_bracket_text ... ok
test input::scrollback::tests::encodes_only_supported_tracking_and_coordinate_ranges ... ok
test input::tests::committed_text_control_keys_and_utf8_survive_split_reads ... ok
test file_source::tests::source_pins_inode_and_checks_empty_and_last_block ... ok
test input::tests::an_incomplete_csi_from_before_activation_keeps_later_plain_text ... ok
test input::tests::cycles_only_for_active_prefix_keys_and_discards_a_started_old_paste ... ok
test connection::workspace_management::tests::private_workspace_response_limit_is_larger_than_status_limit ... ok
test input::tests::encoding_uses_the_committed_pane_modes_and_a_single_paste_request ... ok
test input::tests::even_the_two_byte_csi_introducer_can_hold_a_late_reply ... ok
test input::tests::an_unconfirmed_control_probe_releases_new_typing_and_keeps_local_quit ... ok
test input::tests::extended_characters_drop_invalid_formats_and_do_not_copy_response_bytes ... ok
test input::tests::another_typing_fragment_cannot_extend_the_ambiguous_control_deadline ... ok
test input::tests::extended_characters_started_before_activation_are_discarded_as_units ... ok
test input::tests::an_oversized_unconfirmed_string_releases_the_ordinary_bytes ... ok
test input::tests::delayed_paste_keeps_the_original_eligibility_and_its_body_boundary ... ok
test input::tests::extended_characters_use_ordinary_terminal_bytes_at_every_split ... ok
test graphics::tests::ancillary_and_indexed_transparency_are_decoded_without_metadata ... ok
test input::tests::extended_local_chords_use_the_original_modifiers_and_input_boundary ... ok
test input::tests::fragmented_terminal_string_replies_are_consumed_through_the_terminator ... ok
test input::tests::delayed_reports_never_turn_into_pane_keys ... ok
test input::tests::graph_window_extended_commands_are_not_folded_into_terminal_keys ... ok
test input::tests::ordinary_cursor_and_status_reports_are_not_keys ... ok
test input::tests::each_partial_paste_start_remains_blocked_at_activation_even_after_timeout ... ok
test input::tests::overlong_terminal_replies_discard_their_tails_without_buffering ... ok
test input::tests::split_sgr_uses_the_epoch_at_its_first_escape ... ok
test input::tests::malformed_paste_has_no_transferable_body ... ok
test input::tests::stale_escape_leaves_unrecognized_string_introducers_as_typing ... ok
test input::tests::only_live_unwrapped_control_v_is_a_clipboard_request ... ok
test input::tests::string_reports_keep_every_split_across_activation ... ok
test input::tests::tab_management_overlay_escape_and_paste_remain_distinct ... ok
test input::tests::timing_out_an_activation_probe_preserves_a_split_utf8_character ... ok
test input::tests::incomplete_keys_and_paste_from_before_the_first_paint_are_not_replayed ... ok
test input::tests::waits_for_escape_and_sequences_then_routes_only_keys ... ok
test interactive::tests::a_painted_stopped_tab_enables_only_local_navigation ... ok
test input::tests::oversized_paste_discards_the_entire_body_and_recovers_once ... ok
test input::tests::real_string_reports_can_still_complete_after_activation_in_separate_reads ... ok
test interactive::tests::batch_keeps_first_boundary_candidates_in_order ... ok
test input::tests::paste_is_literal_even_across_a_split_end_marker ... ok
test interactive::tests::batch_preserves_key_mouse_and_release_order_and_old_mouse_bytes ... ok
test interactive::tests::cancelling_reserved_file_preserves_only_queued_normal_input ... ok
test interactive::tests::clipboard_reserves_its_position_and_releases_unused_capacity ... ok
test interactive::tests::an_unfinished_outer_paste_is_not_an_idle_input ... ok
test interactive::tests::arrangement_chord_and_replace_confirmation_require_distinct_reads ... ok
test interactive::tests::file_ack_and_rejection_release_reservation_unknown_discards_old_queue ... ok
test input::tests::split_malformed_extended_input_is_discarded_before_the_next_key ... ok
test interactive::tests::graph_extended_entry_and_tag_keys_preserve_modifiers ... ok
test interactive::tests::graph_extended_printable_keys_are_local_form_input ... ok
test interactive::tests::file_chord_preserves_prior_read_and_reservation_orders_later_input ... ok
test interactive::tests::fills_the_byte_limit_without_truncating_or_merging_pastes ... ok
test graphics::tests::sixel_respects_pixel_bounds_and_transparency ... ok
test interactive::tests::fixed_pane_chord_notifies_and_preserves_same_read_input ... ok
test interactive::tests::fork_modal_consumes_only_a_fresh_confirm_or_cancel_and_never_pastes ... ok
test interactive::tests::history_overlay_routes_keys_and_never_pastes_into_pane ... ok
test interactive::tests::focus_direction_requires_a_running_workspace_view_and_unmodified_keys ... ok
test interactive::tests::machine_open_discards_the_whole_read_and_partial_paste ... ok
test interactive::tests::machine_open_quarantines_partial_paste_and_utf8_across_reads ... ok
test interactive::tests::graph_overlay_quarantines_existing_input_and_routes_paste_locally ... ok
test interactive::tests::machine_picker_and_disconnected_keep_cancel_open_and_quit_local ... ok
test interactive::tests::graph_window_keeps_split_paste_and_close_in_the_window_batch ... ok
test interactive::tests::machine_reopen_rejects_backlog_and_keeps_fresh_disconnected_controls ... ok
test interactive::tests::git_overlay_quarantines_paste_mouse_and_preexisting_input ... ok
test interactive::tests::opening_gate_discards_keys_but_keeps_quit_and_cancel ... ok
test interactive::tests::machine_reopen_requires_both_chord_bytes_to_be_eligible ... ok
test connection::tab::graph::tests::obsolete_large_read_results_are_evicted_before_mutation_results ... ok
test interactive::tests::queues_at_most_one_active_request_and_bounds_pending_jobs ... ok
test interactive::tests::only_a_painted_workspace_tab_accepts_the_zoom_chord ... ok
test interactive::tests::schedule_overlay_keeps_keys_and_multiline_paste_out_of_pane ... ok
test interactive::tests::waiting_list_uses_the_existing_hotkey_and_a_separate_input_boundary ... ok
test interactive::tests::mouse_budget_counts_in_flight_and_only_coalesces_adjacent_matching_moves ... ok
test interactive::tests::tab_management_overlays_consume_keys_pastes_and_cancel ... ok
test interactive::tests::workspace_picker_consumes_only_local_keys_after_it_is_displayed ... ok
test interactive::tests::worktree_branch_editor_preserves_key_order_and_consumes_bracketed_paste ... ok
test interactive::tests::ownership_switch_clears_opening_gate_and_new_input_works ... ok
test navigation::tests::directional_neighbours_use_the_closest_matching_split_and_first_running_leaf ... ok
test interactive::tests::pane_chord_and_confirmation_batches_are_distinct ... ok
test interactive::tests::question_form_batches_keys_and_pastes_and_drops_pre_paint_bytes ... ok
test interactive::tests::question_form_extended_text_and_edit_keys_are_delivered_without_alt_or_meta ... ok
test navigation::tests::uses_the_split_order_and_skips_apps_in_the_current_tab ... ok
test interactive::tests::question_form_redraw_preserves_edits_and_marks_old_decisions ... ok
test interactive::tests::question_form_stale_escape_and_split_extended_key_stay_stale ... ok
test interactive::tests::selection_pause_preserves_working_capacity_and_discards_queued_input ... ok
test interactive::tests::splits_require_a_painted_workspace_tab_and_unmodified_direction_keys ... ok
test interactive::tests::only_enabled_ready_input_routes_unmodified_tab_navigation_keys ... ok
test interactive::tests::tab_management_chords_reach_fixed_and_stopped_tabs ... ok
test interactive::tests::question_keys_use_the_painted_overlay_and_reject_modified_enter ... ok
test interactive::tests::question_form_long_utf8_paste_across_reads_is_bounded ... ok
test projection::tests::an_already_classified_frame_still_checks_its_tag_and_complete_transaction ... ok
test projection::tests::decodes_the_event_independently_of_order_without_relaxing_the_object_format ... ok
test projection::tests::compact_row_keys_preserve_the_exact_spelling_and_support_other_text_keys ... ok
test projection::tests::browse_geometry_uses_same_rows_for_hits_and_graphics ... ok
test projection::tests::copy_distinguishes_padding_real_space_and_combining_glyphs ... ok
test projection::tests::commits_current_producer_rows_and_reuses_only_referenced_delta_rows ... ok
test projection::tests::invalid_or_missing_graphics_does_not_discard_text_commit ... ok
test projection::tests::native_commit_ignores_optional_graphics_and_paints_text ... ok
test projection::tests::metadata_exhaustion_keeps_text_and_later_graphics_recover ... ok
test projection::tests::invalid_reused_width_and_repeated_keys_leave_the_previous_snapshot_available ... ok
test projection::tests::graphics_plan_requires_complete_visible_cells_and_preserves_wide_text ... ok
test projection::tests::graphics_browse_horizontal_clip_uses_source_and_destination_columns ... ok
test projection::tests::native_trailing_tab_is_trimmed_for_copy_search_and_line_end ... ok
test projection::tests::search_repeats_in_both_directions_and_wraps ... ok
test projection::tests::search_wraps_back_to_a_single_match ... ok
test projection::tests::scrollback_selection_copy_wrap_unicode_search_and_stale_keys ... ok
test projection::tests::preserves_combining_marks_on_a_producer_tab_and_rejects_extra_base_glyphs ... ok
test projection::tests::tab_pane_paints_only_its_assigned_cells_and_clips_a_wide_edge ... ok
test projection::tests::tab_cursor_maps_into_the_visible_region_and_respects_hidden_or_clipped_cells ... ok
test tab_layout::tests::splits_nested_axes_with_the_existing_rounding_and_keeps_one_global_header ... ok
test tab_layout::tests::zoom_uses_the_entire_grid_and_tiny_regions_never_underflow ... ok
test projection::tests::rejects_wrong_run_incomplete_and_unsafe_rows_before_publishing ... ok
test tty::tests::an_incomplete_cursor_reply_does_not_consume_the_quit_prefix ... ok
test tty::tests::capability_evidence_is_bounded_and_exact ... ok
test tty::tests::aborted_frame_ledger_retains_only_targeted_cleanup ... ok
test tty::tests::image_candidates_require_explicit_sixel_and_no_multiplexer ... ok
test file_source::tests::host_poll_reply_retains_partial_header_and_body_across_cancellation ... ok
test tty::tests::kitty_probe_is_a_decodable_png ... ok
test projection::tests::missing_graphics_clears_previously_drawable_image ... ok
test projection::tests::uses_the_active_buffer_and_keeps_the_cursor_in_a_short_viewport ... ok
test projection::tests::unchanged_graphics_reuses_current_asset_and_bad_png_keeps_only_marker ... ok
test tty::tests::contradictory_mouse_replies_fall_back_or_roll_back ... ok
test projection::tests::selection_rejects_changed_intermediate_row_and_clamps_top_after_resize ... ok
test projection::tests::graphics_plan_uses_active_buffer_and_excludes_history ... ok
test projection::tests::rail_requires_normal_history_and_browse_cursor_outside_view_is_safe ... ok
test tty::tests::mode_queries_ignore_partial_and_unrelated_input ... ok
test tty::tests::mouse_replies_keep_unsupported_and_permanent_states_distinct ... ok
test projection::tests::current_row_metadata_is_required_and_consistent ... ok
test tty::tests::mouse_lease_restores_exclusive_tracking_and_encoding ... ok
test tty::tests::osc_copy_survives_caller_cancellation_before_restore ... ok
test tty::tests::mouse_mismatched_verification_rolls_back_and_checks_previous_modes ... ok
test tty::tests::mouse_permanent_conflict_never_changes_the_terminal ... ok
test view::tab::agent_fork::branch::tests::branch_editing_preserves_unicode_boundaries_and_rejects_invalid_pastes ... ok
test view::tab::agent_fork::notice::tests::notice_result_and_reason_precede_the_long_checkout_path ... ok
test view::tab::agent_fork::tests::leaving_before_a_fork_result_is_drawn_preserves_the_receipt ... ok
test view::tab::file_transfer::tests::confirmation_is_one_fresh_unmodified_key ... ok
test view::tab::file_transfer::tests::editor_add_delete_and_inspect_boundaries ... ok
test view::tab::file_transfer::tests::paste_keeps_complete_ordered_paths_and_quotes ... ok
test view::tab::file_transfer::tests::remote_hold_is_remaining_time_and_never_zero_or_late ... ok
test view::tab::agent_fork::worktree::tests::path_on_exit_is_escaped_and_branch_view_does_not_split_a_character ... ok
test view::tab::file_transfer::tests::sent_prefix_alone_gets_ack_or_unknown ... ok
test view::tab::file_transfer::tests::target_identity_allows_new_buffer_but_not_new_run_or_socket ... ok
test view::tab::git::tests::changing_mode_or_back_invalidates_all_older_reads ... ok
test view::tab::git::tests::distinct_same_path_rows_and_navigation_are_preserved ... ok
test view::tab::git::tests::enter_then_escape_in_one_batch_clears_unsent_read ... ok
test view::tab::git::tests::history_pan_and_selection_survive_a_diff_round_trip ... ok
test view::tab::git::tests::local_project_invalidation_keeps_diff_back_then_close_and_notice ... ok
test view::tab::git::tests::diff_scroll_and_control_characters_are_safe ... ok
test view::tab::git::tests::remote_git_heading_identifies_the_selected_machine ... ok
test view::tab::git::tests::remote_refresh_keeps_the_same_diff_on_ordinary_failure_and_invalidates_on_owner_loss ... ok
test view::tab::git::tests::repository_disappearance_clears_all_cached_content ... ok
test view::tab::git::tests::switching_diff_never_displays_previous_patch_while_loading ... ok
test view::tab::graph::connection_render_tests::both_link_and_fork_connect_to_the_correct_side_after_nodes_are_drawn ... ok
test view::tab::graph::connection_render_tests::vertically_separated_nodes_keep_both_routes_visible_in_final_cells ... ok
test view::tab::graph::forms::tests::app_only_tabs_remain_targets_but_apps_never_become_endpoint_choices ... ok
test view::tab::graph::forms::tests::conflict_reads_again_and_preserves_draft_without_resending ... ok
test view::tab::graph::forms::tests::escape_during_add_closes_without_losing_payload_or_late_receipt ... ok
test view::tab::graph::forms::tests::late_update_reply_does_not_fence_current_form_input ... ok
test view::tab::graph::forms::tests::paste_only_edits_text_and_narrow_output_filters_controls ... ok
test view::tab::graph::forms::tests::review_transition_fences_the_tail_of_a_single_batch ... ok
test view::tab::graph::connection_render_tests::visible_node_text_keeps_child_counts_and_distinguishes_apps ... ok
test view::tab::graph::forms::tests::unknown_never_continues_and_partial_requires_explicit_action ... ok
test view::tab::graph::layout::tests::labels_strip_terminal_and_direction_controls_and_clip_wide_characters ... ok
test view::tab::graph::layout::tests::node_and_background_drags_survive_own_redraw_and_never_click_after_motion ... ok
test view::tab::graph::forms::tests::stale_graph_cannot_confirm_mutation ... ok
test view::tab::graph::layout::tests::resize_invalidates_gesture_and_extreme_segments_are_clipped ... ok
test view::tab::history::tests::changed_project_cannot_be_restored_by_changing_it_back ... ok
test view::tab::graph::forms::tests::add_requires_separate_review_and_freezes_payload ... ok
test view::tab::graph::forms::tests::text_cursor_edits_unicode_without_executing_pasted_enter ... ok
test view::tab::graph::window::tests::mouse_coordinates_are_limited_to_the_window_and_exclude_history ... ok
test view::tab::graph::tests::ids_names_keyboard_and_narrow_screen_are_visible_without_control_injection ... ok
test view::tab::history::tests::display_treats_session_fields_as_text ... ok
test view::tab::history::tests::focus_change_then_return_invalidates_the_original_selection ... ok
test view::tab::graph::window::tests::queued_mouse_requires_a_sent_press_and_current_generation ... ok
test view::tab::history::tests::narrow_view_keeps_selected_title_path_tail_and_utc_time ... ok
test view::tab::history::tests::path_pages_distinguish_equal_tails_and_return_to_tail ... ok
test view::tab::history::tests::child_focus_then_explicit_return_to_original_is_not_overwritten ... ok
test view::tab::history::tests::selection_is_cleared_after_connection_failure ... ok
test view::tab::inbox::tests::identity_reconciliation_retains_selection_across_reordering ... ok
test view::tab::inbox::tests::missing_and_future_occurrence_are_unknown ... ok
test view::tab::inbox::tests::details_extend_collisions_ignore_duplicates_and_obey_width ... ok
test view::tab::inbox::tests::strips_terminal_controls_and_bidi_but_keeps_unicode ... ok
test view::tab::inbox::tests::moved_or_replaced_row_clears_selection_without_auto_selecting_another ... ok
test projection::tests::enforces_frame_transaction_and_combined_retention_limits ... ok
test connection::git::tests::unsupported_remote_starts_no_git_or_status_or_project_connection ... ok
test connection::machine::tests::remote_legacy_http_rejects_before_connecting_to_a ... ok
test view::tab::agent_fork::tests::exiting_retires_the_notice_before_waiting_for_the_clipboard ... ok
test tty::tests::resize_reports_inside_a_paste_started_before_capability_are_ignored ... ok
test tty::tests::resize_discards_stale_replies_even_if_grid_returns_and_timeout_is_final ... ok
test tty::tests::pane_image_candidates_respect_other_panes_ownership ... ok
test view::tab::machine::ownership_tests::file_switch_cancel_send_failure_preserves_typed_unknown_result ... ok
test view::tab::machine::ownership_tests::file_returning_reserves_only_after_restored_frame_ack_and_starts_recheck ... ok
test view::tab::machine::ownership_tests::real_viewer_quarantines_the_whole_browse_boundary_read ... ok
test projection::tests::large_wire_with_many_valid_spans_draws_within_metadata_budget ... ok
test view::tab::machine::ownership_tests::managed_child_requires_exact_new_run_and_layout_before_display ... ok
test connection::pane_arrangement::tests::http_sends_once_and_preserves_grant ... ok
test view::tab::machine::ownership_tests::file_chunk_and_credit_events_only_write_when_heading_changes ... ok
test view::tab::machine::ownership_tests::redisplaying_same_tab_keeps_tab_return_but_changing_scope_clears_it ... ok
test view::tab::machine::ownership_tests::arrangement_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::ownership_tests::remote_git_capability_gates_open_before_input_is_suspended ... ok
test view::tab::machine::ownership_tests::real_viewer_rail_drag_clamps_outside_and_does_not_mix_gestures ... ok
test view::tab::machine::ownership_tests::tab_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::ownership_tests::remote_unsupported_git_keeps_same_read_keys_for_the_current_pane ... ok
test view::tab::machine::ownership_tests::real_viewer_cursor_respects_the_shared_body_and_rail ... ok
test view::tab::machine::tests::cancelled_candidate_keeps_disconnected_origin_reason_and_target ... ok
test view::tab::machine::ownership_tests::transfer_final_verify_redraw_publishes_fresh_witness_before_resume ... ok
test view::tab::machine::tests::catalog_failure_keeps_local_and_reconnect_distinguishes_offline_from_changed ... ok
test view::tab::machine::ownership_tests::workspace_label_state_change_emits_display_metadata_without_changing_runs ... ok
test view::tab::machine::ownership_tests::unsupported_tab_navigation_keeps_same_read_keys ... ok
test view::tab::machine::tests::list_follows_cursor_and_filters_control_characters ... ok
test view::tab::machine::tests::picker_transport_keeps_live_restorable_and_preserves_disconnected_reason ... ok
test view::tab::machine::tests::same_target_from_another_realm_is_not_the_same_clipboard_owner ... ok
test view::tab::machine::ownership_tests::workspace_management_start_quarantines_same_read ... ok
test view::tab::machine::tests::unauthorized_while_picking_overrides_live_and_cancel_does_not_restore ... ok
test view::tab::pane_arrangement::tests::frame_identifies_source_peer_edge_and_scrolls_to_last_of_64 ... ok
test view::tab::pane_arrangement::tests::phase_transition_drops_same_read_and_replace_requires_single_y ... ok
test view::tab::machine::ownership_tests::unsupported_workspace_management_keeps_same_read_keys ... ok
test view::tab::pane_arrangement::tests::ratio_uses_nearest_axis_and_draft ... ok
test view::tab::pane_management::tests::close_accepts_only_a_distinct_physical_y_read ... ok
test view::tab::pane_arrangement::tests::replace_n_cancels_even_when_read_contains_other_keys ... ok
test view::tab::pane_transfer::tests::colliding_ids_show_enlarge_and_block_confirmation_but_allow_cancel ... ok
test view::tab::pane_transfer::tests::confirmation_requires_one_fresh_key_and_rejects_paste ... ok
test view::tab::pane_transfer::tests::five_rows_show_identity_before_long_names_and_cancel_survives_small_size ... ok
test view::tab::pane_transfer::tests::kind_transition_discards_tail_and_collision_ids_extend ... ok
test view::tab::questions::form::tests::empty_optional_text_is_omitted_without_dropping_empty_edit_or_showing_condition ... ok
test view::tab::questions::form::tests::form_view_handles_conditions_other_comments_rank_table_and_paste ... ok
test view::tab::questions::form::tests::long_text_cursor_is_visible_after_edit_and_manual_scroll ... ok
test view::tab::questions::form::tests::optional_empty_multi_is_omitted_and_blank_other_is_rejected ... ok
test view::tab::questions::form::tests::focused_choice_rank_and_table_rows_follow_keyboard ... ok
test view::tab::questions::form::tests::oversize_paste_does_not_modify_draft_and_sets_error ... ok
test view::tab::questions::form::tests::same_read_edits_keep_draft_and_discard_decisions_without_validation ... ok
test view::tab::questions::tests::question_text_wraps_to_cells_and_only_prints_text ... ok
test view::tab::questions::form::tests::tiny_terminal_and_resize_preserve_draft_and_focus ... ok
test view::tab::schedule::tests::delayed_save_and_other_operations_do_not_close_a_new_draft ... ok
test view::tab::schedule::tests::delete_confirmation_is_bound_to_selected_id ... ok
test view::tab::schedule::tests::multiline_body_wraps_and_keeps_the_cursor_line_visible ... ok
test view::tab::schedule::tests::multiline_paste_and_escape_are_local_to_edit ... ok
test view::tab::schedule::tests::save_reply_cannot_close_a_draft_changed_while_saving ... ok
test view::tab::scrollback::tests::owner_distinguishes_realm_socket_scope_run_and_buffer ... ok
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
test view::tab::machine::ownership_tests::file_reply_wakes_its_own_lane_and_unowned_reply_is_rejected ... ok
test projection::tests::selection_limit_does_not_allow_a_partial_copy ... ok
test view::tab::machine::ownership_tests::arrangement_gate_tracks_split_paste_until_end_then_accepts_fresh_key ... ok
test tty::tests::mouse_interrupted_setting_keeps_restoration_ledger ... ok
test view::tab::machine::ownership_tests::overlay_return_republishes_current_owner_and_file_chord_reopens_after_input ... ok
test view::tab::machine::ownership_tests::real_viewer_discards_browse_when_the_same_run_changes_buffer ... ok
test view::tab::machine::ownership_tests::file_open_witness_returns_after_background_pane_last_ack ... ok
test view::tab::machine::ownership_tests::real_viewer_preserves_same_read_key_and_mouse_order ... ok
test view::tab::machine::ownership_tests::same_target_new_realm_requires_new_frame_and_ack_and_discards_old_input ... ok
test view::tab::machine::ownership_tests::remote_file_pipeline_waits_for_all_chunk_acks_before_one_commit ... ok
test view::tab::machine::ownership_tests::failed_remote_source_cancels_old_stage_and_keeps_normal_input_usable ... ok
test view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output ... ok
test tty::tests::mouse_unanswered_queries_do_not_start_a_lease ... ok
test tty::tests::osc_zero_byte_write_is_not_sent ... ok
test view::tab::tests::graphics_frame_writes_the_tty_tail_before_acknowledging ... ok
test tty::tests::osc_partial_write_is_unknown_and_terminates_the_string ... ok
test projection::tests::copy_and_search_stop_at_their_independent_budgets ... ok
test view::tab::machine::ownership_tests::file_owner_switch_discards_old_queue_and_resumes_new_pane_input ... ok
test tty::tests::restores_the_actual_tty_after_a_blocked_draw ... ok

test result: ok. 350 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.48s


```

### t2-t3-negative-display-owner-v20

```json
{
  "argv": [
    "/usr/bin/timeout",
    "180s",
    "/home/asaomaro/.cargo/bin/cargo",
    "test",
    "--release",
    "--locked",
    "-p",
    "sodashitsu-tui",
    "--lib",
    "view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output",
    "--",
    "--exact"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 101,
  "elapsed_seconds": 56.315,
  "log_sha256": "3c4604674638d9b01b7f9979c2ffb7baafa631f4dc3c1fd090f7a1ad7a183ad5"
}
```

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
warning: unused variable: `owner`
   --> crates/tui/src/view/tab/file_transfer.rs:670:47
    |
670 |     pub(super) fn retained_file_result(&self, owner: Owner) -> Option<&DisplayResult> {
    |                                               ^^^^^ help: if this is intentional, prefix it with an underscore: `_owner`
    |
    = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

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

warning: field `owner` is never read
   --> crates/tui/src/view/tab/file_transfer.rs:257:5
    |
256 | pub(super) struct DisplayResult {
    |                   ------------- field in this struct
257 |     owner: Owner,
    |     ^^^^^

warning: `sodashitsu-tui` (lib test) generated 14 warnings (run `cargo fix --lib -p sodashitsu-tui --tests` to apply 1 suggestion)
    Finished `release` profile [optimized] target(s) in 56.02s
     Running unittests src/lib.rs (target/release/build/sodashitsu-tui/a5c47deeab1c1069/out/sodashitsu_tui-a5c47deeab1c1069)

running 1 test
test view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output ... FAILED

failures:

---- view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output stdout ----

thread 'view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output' (2668562) panicked at crates/tui/src/view/tab/machine/ownership_tests.rs:2405:13:
assertion failed: viewer.retained_file_result(other).is_none()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 349 filtered out; finished in 0.14s

error: test failed, to rerun pass `-p sodashitsu-tui --lib`

```

### t2-t3-same-fixed-display-owner-v20

```json
{
  "argv": [
    ".git/aidev-notification-fixtures/tui-file-transfer-primary/t2-t3-fixed-tests-v20/tui-tests",
    "view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output",
    "--exact"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 0.18,
  "log_sha256": "e534fd5d506e9857b94781a5257b81dbebd88ed0f991cbfa1671bb799b319ebb"
}
```

```text

running 1 test
test view::tab::machine::ownership_tests::file_input_reply_redraws_result_without_more_terminal_output ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 349 filtered out; finished in 0.18s


```

## 起動確認（正式スモーク v1）

コミット8149356fの別worktreeから通常配布pair v9を固定し、正式 `./scripts/aidev smoke` の新しい入口を実行。診断用フラグを解除し、通常両入口・local/SSH256MiB・権限・8192bytes・非対応SSH・EOF後最終commitと全11状態ケースが同じ実行で通過。ソース1865、実行依存476、binary SHA/modeと両HEADを前後監査し一致、一時configを全bytes/mode復元。SSH対向は隔離Paramiko、クライアントは実OpenSSH。正式容量の3.504秒/19.600秒はこの単回fixture値であり一般性能保証ではない。

```json
{
  "head": "8149356f3bccd972aa2420e579c23ac6ea821a33",
  "worktree": "/tmp/sodashitsu-tui-files-smoke-8149356f",
  "commands": [
    "cd /tmp/sodashitsu-tui-files-smoke-8149356f && ./scripts/smoke --tui-file-transfer"
  ],
  "source_inputs": 1865,
  "source_manifest_sha256": "5a5136096af7239135d7ee7bc5552dc803477057e128ea6aea965da92f7e5179",
  "runtime_inputs": 476,
  "runtime_manifest_sha256": "154dcec3eee1804cfd2de7ed0765e95692c8e15f418e06d24de66a79a9e1a07c",
  "binaries": {
    "soda": {
      "path": "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v9/soda",
      "sha256": "2db43f2678149d676c580b1536bd0c435ea907dfa78b4b8add361615544462e5",
      "bytes": 77477744,
      "mode": 493
    },
    "sodactl": {
      "path": "/workspaces/sodashiitsu-rust/.git/aidev-notification-fixtures/tui-file-transfer-primary/candidate-t3-normal-v9/sodactl",
      "sha256": "389735afe91c3aede5c7c6f8b0237feb9abaf3d9845ade0476ec5708bef09a96",
      "bytes": 12770936,
      "mode": 493
    }
  },
  "all_inputs_match_before_and_after": true,
  "smoke_exit": 0,
  "elapsed_seconds": 221.496,
  "config_restored": true,
  "config_restore_sha256": "8edb91cd510704600fae1a2e591e3e1a0f9d6f9094fbda4e4c777d9e90a10da9",
  "config_restore_mode": 420,
  "failure": null,
  "log_sha256": "9631ed5e794cff7a6f68ccdbba30a5926baf529fc9b7fb23062c5ba56bac5289"
}
```

```text
smoke: 20261203-native-tui-file-transfer
$ cd /tmp/sodashitsu-tui-files-smoke-8149356f && ./scripts/smoke --tui-file-transfer
ok ordinary entry, two saved files and same-run input
256 MiB transfer completed in 3.504 seconds
ok 256 MiB total boundary: two saved files matched size and streamed SHA-256
ok ordinary entry, two saved files and same-run input
ok unreadable regular file rejected before upload with DAC capabilities removed
ok 8192 byte input budget pasted only complete saved prefix
256 MiB transfer completed in 19.600 seconds
ok 256 MiB total boundary: two saved files matched size and streamed SHA-256
ok registered SSH entry saved both files on B and kept A input unchanged
ok unsupported SSH rejected transfer without saving and kept B input available
ok SSH final commit reply held after source EOF, then both paths and queued input arrived
ok private file transfer state: release
ok private file transfer state: cut
ok private file transfer state: cancel
ok private file transfer state: deadline
ok private file transfer state: ack
ok private file transfer state: switch
ok private file transfer state: ack_switch
ok private file transfer state: ack_switch_lost
ok private file transfer state: source_cancel
ok private file transfer state: restart
ok private file transfer state: lease
smoke: pass (exit 0)

```

### 最終受入照合（test工程、最終review前）

- AC1: pass — 通常両入口、local/登録SSH、空/日本語/空白/引用符/同名、保存bytes/order、非対応SSH無代替保存。
- AC2: pass — whole quoted prefix一回、bracketed8192境界、Enterなし、入力順と同run/PID、cutの既知先頭/不明/後続未送信。
- AC3: pass — 8/9、通常/権限/FIFO/dir/relative拒否、local/SSH256MiB/+1、T1有限source blockとSSHmax4、子回収。
- AC4: pass — cancel/deadline/ACK結果、同owner保留入力、SIGSTOP中の実recheck後取消、TTY復元とsource wait。
- AC5: pass — switch/ACK switch/lost、run/lease/transport失効、別client継続、旧path/queue非混入、再送なし。
- AC6: 実行部分pass — 関連input/X11/questions/graph/Web2件、旧normal実失敗と保存済み同正例再通過、正式別worktree smoke。独立最終レビューは次の工程で実施する。
- AC-I1〜AC-I5: pass — normal editor/confirm/resize/keys、paste/mouse/同read/分割/尾バイト隔離、ACK確認後の同run通常入力、結果ownerガード。

集計の主検証はRust350件＋明示した実経路35シナリオ（通常入口7、状態11、通常入力8、X11画像4、質問1、グラフ2、Web2）=385。正式スモークと再試行の重複は加算しない。既存server FileReport終了コード1件も別途通過記録あり。負対照の意図的失敗や試験側の修正前失敗は履歴に残し、未解決の製品失敗としては数えない。

### 未検証の穴（今回の対象外）

非Linux、固定pane/tab/graph内窓からの送信、ディレクトリとダウンロード、新しいSSH登録は対象外。今回の関連回帰ではWaylandを再実行していない。実OpenSSHサーバーとの一般性能・全端末全OSを受入に拡張しない。旧初回移行や互換処理は追加していない。

## 最終受入

新しい独立Terra最終レビューはmust0/should0/nit0。AC6の最後の条件も充足し、全11ACを受入済みとする。T9.03.file-transferだけを台帳へ加算し、他OSや隣接機能は据え置く。test工程はcoding中に取得・固定した385検証と正式スモークの証拠を再利用し、全スイートを重複再実行していない。

## 台帳同期と着地前検査

固定基準2026-11-29-v2を維持しT9.03.file-transferだけを加算。82.32683982683983%→82.4625250371519%（+0.13568521031207ポイント）、139→140/225、完全45/67は維持。固定定義のnoteを更新した初回比較は次の通り拒否されたため、定義noteを元のbytesへ戻し、受入状況はstatus/evidence/progressNoteだけへ記録した。基準やvalidatorは変更していない。

```text
$ python3 scripts/migration-progress.py --check --previous .git/aidev-notification-fixtures/tui-file-transfer-primary/progress-before-file-transfer-v1.json
error: definition changed without a baseline version change
```

### t3-progress-check-v1

```json
{
  "argv": [
    "/usr/bin/python3",
    "scripts/migration-progress.py",
    "--check",
    "--previous",
    ".git/aidev-notification-fixtures/tui-file-transfer-primary/progress-before-file-transfer-v1.json"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 0.127,
  "log_sha256": "6e919cde3680d254d38c07a2672671c774c785ed195bf07e536fcf3505137473"
}
```

```text
OK: 受入重み 55.25/67 (82.5%）、完全受入 45/67 (67.2%)。行内訳: 完全 45、部分 20、未受入 2。段階: 受入済み 140/225 件（件数は参考値。重み率の分母は行数）

```

### t3-progress-comparison-v1

```json
{
  "argv": [
    "/usr/bin/python3",
    "scripts/migration-progress.py",
    "--json",
    "--previous",
    ".git/aidev-notification-fixtures/tui-file-transfer-primary/progress-before-file-transfer-v1.json"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 0.133,
  "log_sha256": "fcc28473acb3c0471ef8b843b8b86448b1695690c84c3c532876e59b177444fe"
}
```

```text
{
  "baseline": "2026-11-29-v2",
  "as_of": "2026-12-04T03:49:13Z",
  "accepted_weight": "510509/9240",
  "rows": 67,
  "complete_rows": 45,
  "partial_rows": 20,
  "unaccepted_rows": 2,
  "accepted_milestones": 140,
  "total_milestones": 225,
  "accepted_percent": 82.4625250371519,
  "complete_percent": 67.16417910447761,
  "comparison": {
    "kind": "progress",
    "previous_weight": "509669/9240",
    "previous_rows": 67,
    "current_weight": "510509/9240",
    "current_rows": 67
  }
}

```

### t3-strict-pre-deliver-v1

```json
{
  "argv": [
    "./scripts/aidev",
    "verify",
    "--strict"
  ],
  "cwd": "/workspaces/sodashiitsu-rust",
  "exit": 0,
  "elapsed_seconds": 0.494,
  "log_sha256": "3a6226d3695383a8c825de8544bb0f52917c0c56692fc138562e207b53c9e840"
}
```

```text
verify: 20261203-native-tui-file-transfer
  OK

```
