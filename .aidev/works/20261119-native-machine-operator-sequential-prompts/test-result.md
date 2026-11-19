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
