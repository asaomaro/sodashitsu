# 試験結果 · Git worktreeのローカルグラフ構成

## 初回の固定版

固定候補 `535969ae` でGit worktree向けの6件は通過した。既存の確定改訂通知の試験が、固定版の全体実行で出力解放用の試験チャネルを失った。

```text
---- runtime::ws::graph::tests::revision_watch_tests::graph_revision_watch_ack_precedes_and_coalesces_confirmed_commits stdout ----

thread 'runtime::ws::graph::tests::revision_watch_tests::graph_revision_watch_ack_precedes_and_coalesces_confirmed_commits' (1254040) panicked at crates/server/src/runtime/ws/graph/tests/revision_watch_tests.rs:85:22:
called `Result::unwrap()` on an `Err` value: SendError { .. }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::ws::graph::tests::revision_watch_tests::graph_revision_watch_ack_precedes_and_coalesces_confirmed_commits

test result: FAILED. 55 passed; 1 failed; 0 ignored; 0 measured; 1263 filtered out; finished in 294.66s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
smoke: fail (exit 101)
```

固定版の同じ実行ファイルで失敗を再現した。出力停止のテスト用処理を別のワーカーで待つよう直し、同じ試験が修正候補で4回連続で通った。

```text
revision-watch-async-repeat.log:test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1318 filtered out; finished in 0.57s
revision-watch-async-repeat.log:test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1318 filtered out; finished in 0.56s
revision-watch-async-repeat.log:test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1318 filtered out; finished in 0.64s
revision-watch-async-fixture.log:test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1318 filtered out; finished in 0.57s
revision-watch-exact-retry.log:thread 'runtime::ws::graph::tests::revision_watch_tests::graph_revision_watch_ack_precedes_and_coalesces_confirmed_commits' (1257652) panicked at crates/server/src/runtime/ws/graph/tests/revision_watch_tests.rs:85:22:
revision-watch-exact-retry.log:called `Result::unwrap()` on an `Err` value: SendError { .. }
revision-watch-exact-retry.log:test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1318 filtered out; finished in 4.15s
```
