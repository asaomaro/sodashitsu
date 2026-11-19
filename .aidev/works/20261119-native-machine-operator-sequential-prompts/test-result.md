# 検証 — 同じ起動担当への連続追加指示

## Bの現在指示と履歴

前件の引渡し後、別の指示の物理照合中に前件だけを確定する。修正前は通常の競合の代わりに内部エラーを返した。

```text
$ cargo test --offline --locked -p sodashitsu-server --lib operator_prompt_keeps_sequential_receipts_and_rejects_new_names_at_capacity
Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 40.68s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/2fa9c261db0529c7/out/sodashitsu_server-2fa9c261db0529c7)

running 1 test
test runtime::tasks::hub_tests::operator_prompt_keeps_sequential_receipts_and_rejects_new_names_at_capacity ... FAILED

failures:

---- runtime::tasks::hub_tests::operator_prompt_keeps_sequential_receipts_and_rejects_new_names_at_capacity stdout ----

thread 'runtime::tasks::hub_tests::operator_prompt_keeps_sequential_receipts_and_rejects_new_names_at_capacity' (1594823) panicked at crates/server/src/runtime/tasks/hub_tests.rs:2146:13:
assertion `left == right` failed
  left: "internal"
 right: "task_conflict"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::tasks::hub_tests::operator_prompt_keeps_sequential_receipts_and_rejects_new_names_at_capacity

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 787 filtered out; finished in 0.02s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

修正後の対象15件が通過した。進行中一件、明示再要求、16件の確定、新規17件目の拒否、取り出した本文の一回性、切断後の全受付の照会を確認した。

## Aの連続指示と回収

一件目の後で監視を終了させると、次の待機報告の後も二件目の端末入力に進まず失敗した。

```text
running 1 test
test runtime::machines::scope::tests::machine_launch::actual_machine_launch_delivers_sequential_followups_on_new_waiting_reports ... FAILED

failures:

---- runtime::machines::scope::tests::machine_launch::actual_machine_launch_delivers_sequential_followups_on_new_waiting_reports stdout ----

thread 'runtime::machines::scope::tests::machine_launch::actual_machine_launch_delivers_sequential_followups_on_new_waiting_reports' (1603588) panicked at crates/server/src/runtime/machines/scope/tests/machine_launch.rs:1085:6:
called `Result::unwrap()` on an `Err` value: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::machines::scope::tests::machine_launch::actual_machine_launch_delivers_sequential_followups_on_new_waiting_reports

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 787 filtered out; finished in 16.36s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

容量待ちを2秒で諦める旧処理では、容量を解放した後も別々の作業先に属する二群の本文が回収されなかった。

```text
running 1 test
test runtime::operator_requests::machine::tests::followup_files_keep_two_cleanup_batches_owned_during_storage_saturation ... FAILED

failures:

---- runtime::operator_requests::machine::tests::followup_files_keep_two_cleanup_batches_owned_during_storage_saturation stdout ----

thread 'runtime::operator_requests::machine::tests::followup_files_keep_two_cleanup_batches_owned_during_storage_saturation' (1611458) panicked at crates/server/src/runtime/operator_requests/machine/tests.rs:392:6:
every original file should be recovered once the pool has capacity: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::operator_requests::machine::tests::followup_files_keep_two_cleanup_batches_owned_during_storage_saturation

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 788 filtered out; finished in 5.04s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

修正後はファイル周辺8件、マシン経路9件が通過した。二件の端末案内は異なる待機を確認して順に届き、元ログインの最終利用時刻を延長しなかった。二群の回収は共有I/O枠が2秒を超えて埋まっていても所有を継続し、空きが戻った後に元の6ファイルすべてを回収した。

## 実OpenSSHと両SDK

開発ビルドのA/Bと実OpenSSH、実PTY、実sodactlでRust・Node.jsの各実SDKから同じ担当に二件を送り、各202バイトの端末案内と128KiBの私用本文を確認した。古い待機で二件目に進まず、履歴の照会と重複拒否を確認し、両runを並行停止して4ファイルすべてを回収した。

```json
{"scope": "actual A wait hooks, native PTY and OpenSSH to B SDKs", "actual_additional_input": [{"sdk": "rust", "instructions": 2, "notice_bytes": 202, "snapshot_bytes": 131072}, {"sdk": "node", "instructions": 2, "notice_bytes": 202, "snapshot_bytes": 131072}], "duplicate_input_denied": true, "staged_file_removed_after_stop": true, "stopped_concurrently": true}
```
