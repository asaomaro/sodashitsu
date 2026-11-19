# 検証 — 操作元の担当から接続先の本文を読む

## Bの専用通信

旧11件を含む専用通信の15件が通過した。読取りID、run、依頼、相対位置の共通相関、閉じた文書、64KiBのエスケープ本文とパスの限界を確認した。要求・応答のDebugで本文、引受と運用内部runを伏せる。

開発用出力が通常のrun UUIDを含む修正前は追加の回帰試験が失敗した。

```text
running 1 test
test machine_operator::project_read::tests::project_read_request_is_closed_and_redacts_the_claim ... FAILED

failures:

---- machine_operator::project_read::tests::project_read_request_is_closed_and_redacts_the_claim stdout ----

thread 'machine_operator::project_read::tests::project_read_request_is_closed_and_redacts_the_claim' (1792510) panicked at crates/tasks/src/machine_operator/project_read.rs:204:9:
assertion failed: !format!("{decoded:?}").contains(&request.query.run_id.to_string())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    machine_operator::project_read::tests::project_read_request_is_closed_and_redacts_the_claim

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 50 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-tasks --lib`
```
