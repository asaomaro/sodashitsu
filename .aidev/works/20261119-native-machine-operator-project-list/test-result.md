# 検証 — 接続先ディレクトリ一覧

## 固定したルートの一覧

workspace-filesの28件が通過した。通常の一覧と同じ並び、種類、除外を使用し、見つからない子と別の物理ルートを区別した。途中の置換を記憶する判定を外すと、途中で差し替えた後に名前と実体を戻したルートから部分的な一覧を返した。

```text
running 1 test

thread 'tokio-rt-worker' (2277105) panicked at crates/workspace-files/src/fs/tests.rs:553:27:
called `Result::unwrap_err()` on an `Ok` value: ListReply { path: RelativePath { bytes: 0 }, entries: [Entry { name: Name { bytes: 1 }, kind: File }], limited: false, skipped: 1 }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'fs::tests::scoped_list_rejects_a_root_replacement_observed_during_enumeration' (2277104) panicked at crates/workspace-files/src/fs/tests.rs:558:6:
called `Result::unwrap()` on an `Err` value: Internal
test fs::tests::scoped_list_rejects_a_root_replacement_observed_during_enumeration ... FAILED

failures:

failures:
    fs::tests::scoped_list_rejects_a_root_replacement_observed_during_enumeration

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 27 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-workspace-files --lib`
```
