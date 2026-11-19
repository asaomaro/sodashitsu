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

## Bの現行プロジェクト

Bの対象3件と追加指示回帰15件が通過した。別Actor・別run・別claim、越境リンクと上限超過を拒否した。取得後に物理PJを置き換えると本文を捨て、同じ場所に元のPJを戻しても古い権限を採用しなかった。最終の物理照合だけを外すと、置換後にも本文を含む応答を返して失敗した。

```text
running 1 test
test runtime::tasks::hub_tests::operator_project_read_discards_buffered_text_and_retires_a_replaced_project ... FAILED

failures:

---- runtime::tasks::hub_tests::operator_project_read_discards_buffered_text_and_retires_a_replaced_project stdout ----

thread 'runtime::tasks::hub_tests::operator_project_read_discards_buffered_text_and_retires_a_replaced_project' (1831792) panicked at crates/server/src/runtime/tasks/hub_tests.rs:2183:23:
called `Result::unwrap_err()` on an `Ok` value: ProjectRead(Reply { query: Query { workspace_id: Id(726b4cc4-75fb-4e37-a44b-c399b4347bf0), request_id: Id(6735f690-a14b-4f5d-9854-a03d589e6d1e), run_id: PromptRunId([redacted]), read_id: Id(c92f494d-bba0-4962-bbcc-0562475a6b34), path: Path(RelativePath { bytes: 8, .. }) }, text_bytes: 16 })
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::tasks::hub_tests::operator_project_read_discards_buffered_text_and_retires_a_replaced_project

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 790 filtered out; finished in 0.02s

error: test failed, to rerun pass `-p sodashitsu-server --lib`
```
