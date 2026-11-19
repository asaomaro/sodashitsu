# 検証 — 接続先プロジェクトの検索

## 固定ルートの走査

Rustのファイル操作32件が通過した。通常検索と同じ名前・本文・大文字小文字の判定と、サブディレクトリ内の結果を確認した。物理ルートの置換を拒否し、訪問した子が一時的に失効したことを保持した。子の観測フラグだけを外すと元に戻ったルートで検索を続行でき、検証が失敗した。

```text
running 1 test

thread 'tokio-rt-worker' (2408655) panicked at crates/workspace-files/src/fs/search.rs:423:13:
assertion `left == right` failed
  left: Ok(())
 right: Err(Changed)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'fs::search::tests::scoped_search_remembers_a_child_name_mismatch_after_the_root_returns' (2408654) panicked at crates/workspace-files/src/fs/search.rs:428:10:
called `Result::unwrap()` on an `Err` value: Internal
test fs::search::tests::scoped_search_remembers_a_child_name_mismatch_after_the_root_returns ... FAILED

failures:

failures:
    fs::search::tests::scoped_search_remembers_a_child_name_mismatch_after_the_root_returns

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 31 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-workspace-files --lib`
```
