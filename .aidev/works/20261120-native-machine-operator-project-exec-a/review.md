# 点検 — 担当ペインからの非対話コマンド

## タスク点検ログ

- T1の独立点検を受け、操作と実行IDを成功だけでなく、未送信・結果不明の拒否応答にも含める。型が違う拒否、操作・IDが違う拒否、バイト上限と双方それぞれの出力上限の超過を拒否する試験を追加した。再点検は指摘0件。関連Rustテストはペイン呼び出し9件、Bの文書4件、ローカル文書5件が通過し、サーバーのビルド確認も通過した。

- T2の独立点検では、保持ログイン・固定回線の失効とペインへの書き込みを同期すること、接続先の拒否も同じ公開条件で扱うこと、呼び出し側の解放後も物理回収まで枠を保持することの3件を指摘された。同期した公開と接続先の拒否の再検証を実装し、ログアウトによる実出力の抑止、物理切断による接続先の拒否の抑止、回収後の枠の再利用を実ペインで確認した。再点検は指摘0件。

- T3の独立点検を受け、Ctrl+Cでも元の期限を延長せず、開始の受付を受信していない場合は同じIDを照会してから停止する。両経路の回帰テストとヘルプの揃えを追加した。再点検は利用手順の軽微な指摘1件で、停止を送る条件を記載した。sodactlのRustテストは延べ76件が通過した。

### T2の負の対照

ペインへの書き込みをrunだけの確認に戻し、接続先の拒否を公開条件の外に戻した状態で対象のRustテストを再ビルドした。いずれも失敗し、復元したソースが元ファイルと一致することを `cmp` で確認した。

```text
running 2 tests

thread 'runtime::machines::scope::tests::machine_launch::operator_exec::actual_operator_exec_fences_submission_recovery_and_pane_publication' (1523874) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_exec.rs:224:5:
assertion failed: status.parse_reply(&body) ==
    Some(local::Reply::Rejected(Failure::OutcomeUnknown))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'runtime::machines::scope::tests::machine_launch::operator_exec::actual_operator_exec_withholds_b_refusal_after_physical_disconnect' (1523875) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch/operator_exec.rs:205:30:
B output reached A before the test could revoke the held login
test runtime::machines::scope::tests::machine_launch::operator_exec::actual_operator_exec_fences_submission_recovery_and_pane_publication ... FAILED
test runtime::machines::scope::tests::machine_launch::operator_exec::actual_operator_exec_withholds_b_refusal_after_physical_disconnect ... FAILED

failures:

failures:
    runtime::machines::scope::tests::machine_launch::operator_exec::actual_operator_exec_fences_submission_recovery_and_pane_publication
    runtime::machines::scope::tests::machine_launch::operator_exec::actual_operator_exec_withholds_b_refusal_after_physical_disconnect

test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 834 filtered out; finished in 2.08s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

### T3の負の対照

Ctrl+Cで元の期限を上書きし、開始の受付確認前に停止を発行する形に戻して対象を再ビルドした。両テストが失敗し、復元後のソースが元ファイルと一致することを `cmp` で確認した。

```text
running 5 tests
test project_exec::linux::tests::exit_codes_preserve_the_reason_and_observation_is_successful ... ok
test project_exec::linux::tests::command_inputs_and_controls_are_bounded ... ok
test project_exec::linux::tests::a_wrong_identity_after_local_write_cannot_prove_non_submission ... ok

thread 'project_exec::linux::tests::interrupt_during_start_waits_for_settlement_then_cancels_once' (1578726) panicked at crates/sodactl/src/project_exec/linux/tests.rs:104:5:
assertion `left == right` failed
  left: [Start, Cancel, Status, Status, Status, Status]
 right: [Start, Status, Status, Status, Status, Cancel]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test project_exec::linux::tests::interrupt_during_start_waits_for_settlement_then_cancels_once ... FAILED

thread 'project_exec::linux::tests::accepted_at_either_observation_deadline_is_reported_unknown' (1578723) panicked at crates/sodactl/src/project_exec/linux/tests.rs:150:13:
assertion `left == right` failed
  left: 35s
 right: 21s
test project_exec::linux::tests::accepted_at_either_observation_deadline_is_reported_unknown ... FAILED

failures:

failures:
    project_exec::linux::tests::accepted_at_either_observation_deadline_is_reported_unknown
    project_exec::linux::tests::interrupt_during_start_waits_for_settlement_then_cancels_once

test result: FAILED. 3 passed; 2 failed; 0 ignored; 0 measured; 25 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```
