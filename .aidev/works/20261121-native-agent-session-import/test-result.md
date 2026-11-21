# 検証 · エージェント会話の受取りとPJ保存

## T1 · 受取り要求

終了位置の加算上限を追加する前に、境界テストが拒否不足を検出した。

```text
running 1 test
test agent_transfer::tests::import_chunk_cannot_cross_the_end_of_its_resource ... FAILED

failures:

---- agent_transfer::tests::import_chunk_cannot_cross_the_end_of_its_resource stdout ----

thread 'agent_transfer::tests::import_chunk_cannot_cross_the_end_of_its_resource' (1104236) panicked at crates/protocol/src/agent_transfer/tests.rs:299:9:
assertion failed: matches!(ImportChunk::parse(value), Err(wire::Error::InputLimit))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    agent_transfer::tests::import_chunk_cannot_cross_the_end_of_its_resource

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 67 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-protocol --lib`
```

修正後のprotocolはライブラリー68件、frames 5件、native JSON 9件が成功。
