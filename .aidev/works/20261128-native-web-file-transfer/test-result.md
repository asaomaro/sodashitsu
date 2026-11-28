# 検証記録

## T1: 型と共有保存

- `/home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-protocol --features json dropped_file`: exit 0、4 passed / 0 failed。
- `/home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-server --lib dropped_file`: exit 0、13 passed / 0 failed。Stop、StreamInput、実storage、HTTP、未収束時の結果と排他を含む。全server試験の実行ではない。
- `/home/asaomaro/.cargo/bin/cargo fmt -- --check`: exit 0。`git diff --check` も成功。
- 生ログ: `.git/aidev-notification-fixtures/t1-protocol.log`、`t1-server-fixed.log`、`t1-fmt.log`。T2から使うAPIの未使用警告はこの段階に残る。
- Rootは固定TSの転送順・成功prefix・一括引用と、既存Rustのstorage／Operation／所有境界を直読。T1の独立点検は第1回must 1件、第2回0件。Remote actorの実admitはT2の実bridge試験まで未検証。

### 回帰の負対照

既存HTTPの切断後の応答優先退行は旧候補で9 passed / 1 failed、修正後は現行の認可失効優先へ復帰。生ログは `t1-server.log`。

未収束の修正だけを反転してreleaseを再buildし、実保存のAfterPublish gateと短いworker/cleanup期限で次の失敗を確認した。gate解放とslot回収後に失敗させている。反転時と原本、復元後と固定候補のcmpはいずれもexit 0。生ログ `t1-unsettled-negative.log`:

```text
running 1 test
test runtime::http::dropped_file::tests::dropped_file_unsettled_worker_returns_unknown_but_keeps_slot ... FAILED

failures:

---- runtime::http::dropped_file::tests::dropped_file_unsettled_worker_returns_unknown_but_keeps_slot stdout ----

thread 'runtime::http::dropped_file::tests::dropped_file_unsettled_worker_returns_unknown_but_keeps_slot' (888158) panicked at crates/server/src/runtime/http/dropped_file/tests.rs:427:10:
result must not wait indefinitely for settlement: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::http::dropped_file::tests::dropped_file_unsettled_worker_returns_unknown_but_keeps_slot

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1379 filtered out; finished in 2.04s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```

修正後は同じ回帰が成功。期限内Unknown応答、worker保留中の次の受付429、worker解放後の次の受付201を実HTTPとstorageで確認した。保存枠の監督は呼出結果の寿命から独立する。
