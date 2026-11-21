# 検証 · 標準履歴登録

## T1 · 登録要求と結果

相対PJを拒否する前は、次の入力境界の試験が失敗した。

```text
running 1 test
test agent_transfer::tests::install_uses_the_existing_export_manifest_and_receipt ... FAILED

failures:

---- agent_transfer::tests::install_uses_the_existing_export_manifest_and_receipt stdout ----

thread 'agent_transfer::tests::install_uses_the_existing_export_manifest_and_receipt' (1276308) panicked at crates/protocol/src/agent_transfer/tests.rs:339:9:
assertion failed: Install::parse(bad).is_err()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    agent_transfer::tests::install_uses_the_existing_export_manifest_and_receipt

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 69 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-protocol --lib`
```

修正後はprotocolライブラリー70件、frames 5件、native JSON 9件が成功。固定TypeScript版の両エンジンの引数列と、現在PJ・案内・会話IDの境界を観測した。
