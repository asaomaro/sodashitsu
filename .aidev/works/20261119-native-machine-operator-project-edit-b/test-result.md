# テスト結果 — 接続先Bの既存ファイル編集

## T1 共通の保存枠

通常ファイルサービス40件が通過した。他の所有者が共通の保存枠を持つ間に、通常の読み取りは元本文を返し、通常保存は待機状態を保った。枠を戻すと一回だけ書き換えて枠を回収した。受け付け側の枠の判定を外す負対照では、枠占有中に保存が完了して失敗した。

```text
   Compiling sodashitsu-tasks v0.1.0 (/workspaces/sodashiitsu-rust/crates/tasks)
   Compiling sodashitsu-server v0.1.0 (/workspaces/sodashiitsu-rust/crates/server)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 54.10s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-server/693ceeb5c4ef5d85/out/sodashitsu_server-693ceeb5c4ef5d85)

running 1 test
test runtime::files::tests::writes::shared_workspace_write_slot_preserves_queued_writes_and_allows_reads ... FAILED

failures:

---- runtime::files::tests::writes::shared_workspace_write_slot_preserves_queued_writes_and_allows_reads stdout ----

thread 'runtime::files::tests::writes::shared_workspace_write_slot_preserves_queued_writes_and_allows_reads' (2797064) panicked at crates/server/src/runtime/files/tests/writes.rs:54:5:
assertion `left == right` failed
  left: Saved
 right: Queued
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::files::tests::writes::shared_workspace_write_slot_preserves_queued_writes_and_allows_reads

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 796 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```
